"""Offline package and cross-table checks. No runtime or game invocation."""
import ast
from collections import defaultdict
import json
from pathlib import Path
import re
import struct
from zipfile import ZipFile

from fx_audit import sha
from fx_shells import clean, block


def selector(source, routes, compare):
    """Conservative graph. Follow both conditional exits, never infer live guard results."""
    rolls = source["phase_distance_rolls"]
    table = re.search(r"const\s+MACRO_SELECTOR\s*:[^=]+=\s*(\[[^;]+\])\s*;", routes)
    if not table or not rolls:
        raise ValueError("missing selector")
    compare("selector.tickets", rolls, json.loads(table[1]))
    reachable = defaultdict(set)
    missing = set()
    for phase, bands in enumerate(rolls, 1):
        todo = [(m, 0) for band in bands for m in set(band)]
        seen = set()
        while todo:
            m, i = todo.pop()
            if (m, i) in seen:
                continue
            seen.add((m, i))
            if str(m) not in source["programs"]:
                missing.add(m)
                continue
            rows = source["programs"][str(m)]["instructions"]
            if not 0 <= i < len(rows):
                raise ValueError(f"bad macro edge {m}/{i}")
            row = rows[i]
            kind = row["type"]
            if kind == "Branch":
                todo.extend((m, row[k]) for k in ("yes", "no"))
            elif kind == "Tail":
                todo.append((row["id"], 0))
            elif kind in ("Request", "SetTarget"):
                if kind == "Request":
                    reachable[(f"{row['group']}:{row['slot']}", str(phase))].add(m)
                todo.append((m, row["next"]))
            elif kind != "Return":
                raise ValueError(f"unsupported macro instruction {kind}")
    return reachable, sorted(missing)


def windows(reader, original, cfg, compare):
    spans = defaultdict(list)
    for identity in original:
        for clip, start, stop in reader.steps(identity)[1]:
            off = struct.unpack_from("<I", reader.lmt, 8 + 4 * clip)[0]
            length = struct.unpack_from("<I", reader.lmt, off + 8)[0]
            if not 0 <= start <= stop < length:
                compare(f"LMT.{identity}.{clip}", [0, length-1], [start, stop])
            spans[clip].append((start, stop))
    for key, stamps in cfg.get("scene_samples", {}).items():
        compare("scene.outside_window." + key, [], [
            t for t in stamps if not any(a <= t <= b for a, b in spans[int(key)])])
    expected = cfg.get("scene_samples", {}).get(str(reader.wave))
    if expected:
        body = block(reader.branches, "fn final_wave(")
        stamps = set(map(int, re.findall(r"crossed\((\d+)\.\)", body)))
        for head, values in re.findall(r"for\s+([^(]*?stamp|\(stamp,[^)]*\))\s+in\s+\[(.*?)\]", body, re.S):
            if head.strip() == "stamp" or re.fullmatch(r"\(stamp,\s*end\)", head):
                stamps.update(map(int, re.findall(r"\b(\d+)\.", values)))
            else:
                stamps.update(map(int, re.findall(r"\((\d+)\.,", values)))
        compare("scene.wave.samples", sorted(expected), sorted(stamps))
    return len(spans)


def one(paths, name):
    matches = [k for k in paths if Path(k).name == name]
    if len(matches) != 1:
        raise ValueError(f"need one {name}, found {len(matches)}")
    return matches[0]


def member(path, members, kind, suffix):
    rows = [unpack for n, k, _, _, unpack in members(path.read_bytes())
            if k == kind and n.endswith(suffix)]
    if len(rows) != 1:
        raise ValueError(f"{path.name}: ambiguous/missing {suffix}")
    return rows[0]()


def health(root, base, cfg, folder, manifest, members, compare, pending, mods):
    from frontier_quest import EXT
    rule = cfg["health"]
    quest = folder / one(manifest, rule["quest"])
    ext = member(quest, members, EXT, "")
    loose = [k for k in manifest if Path(k).name == "questData_" + quest.stem[1:] + ".ext"]
    for key in loose:
        compare("quest.ext_matches_archive", True, (folder/key).read_bytes() == ext)
    rank = ext[rule["hp_index_offset"]]
    arc = folder / one(manifest, cfg["arc"])
    dtt = member(arc, members, 1223207977, rule["tune"])
    base_hp = struct.unpack_from("<i", dtt, 56)[0]
    resident = root / rule["resident"]
    if not resident.is_file():
        pending.append("缺少指定 resident，未计算血量阈值")
        return dict(rank=rank, base_hp=base_hp)
    banks = [resident]
    if mods:
        banks.extend(mods.glob("*/romfs/nativeNX/loc/arc/resident.arc"))
        if (any(mods.glob("*/romfs/nativeNX/enemy/resident/em_nando_tbl.*"))
                or any(mods.glob("*/romfs/nativeNX/enemy/*/" + rule["tune"] + ".*"))):
            pending.append("存在独立表覆盖，须先用工坊核实有效表")
            return dict(rank=rank, base_hp=base_hp)
    rates = set()
    for bank in banks:
        nan = member(bank, members, 1661917115, "em_nando_tbl")
        if nan[:4] != b"NAN\0" or rank >= struct.unpack_from("<I", nan, 8)[0]:
            raise ValueError("invalid NAN table or quest rank")
        rates.add(struct.unpack_from("<f", nan, 16+32*rank)[0])
    if len(rates) != 1:
        pending.append("resident 倍率冲突，未判定有效血量")
        return dict(rank=rank, rates=sorted(rates))
    hp = int(struct.unpack("<f", struct.pack("<f", base_hp * rates.pop()))[0])
    if hp <= 0 or rule.get("source_hp",1) <= 0:
        raise ValueError("invalid HP")
    out = dict(rank=rank, base_hp=base_hp, hp=hp, thresholds=[])
    for gate in rule.get("gates", []):
        if gate["op"] not in ("<", "<="):
            raise ValueError("unsupported health operator")
        code = clean(base / cfg["src"] / gate["file"])
        hits = re.findall(r"\bctx\.health\(\)\.0\s*(<=|<)\s*([\d_]+)\b", code)
        if len(hits) != 1:
            pending.append(gate["file"]+" 未唯一解析固定门槛，需核查动态公式")
            continue
        op, limit = hits[0]
        # Greatest integer HP satisfying the original rational comparison.
        expected = (hp*gate["value"] - int(gate["op"] == "<")) // rule["source_hp"]
        actual = int(limit) - int(op == "<")
        compare("hp."+gate["file"]+".max_eligible", expected, actual)
        out["thresholds"].append(dict(file=gate["file"], op=op, limit=int(limit),
                                      max_eligible=actual, expected_max=expected))
    return out


def component_checks(folder, cfg, members, compare, pending):
    from fx_audit import resource_layers
    native = folder/cfg["mod"]/cfg.get("native","romfs/nativeNX")
    arc = native/"arc/enemy"/cfg["arc"]
    resources = resource_layers(native, arc, members)
    if not resources["banks"]:
        pending.append("未找到 PEL，需核对共享库或来源")
    compare("fx.unresolved_local", [], resources["unresolved"])
    if "layers" in cfg:
        compare("fx.layers", cfg["layers"], resources["layers"])
    if cfg.get("motions"):
        banks = [u for n,_,_,_,u in members(arc.read_bytes()) if n.endswith(chr(92)+"fz_pose")]
        if len(banks) != 1:
            raise ValueError("expected one motion bank")
        b = banks[0]()
        if b[:4] != b"LMT"+bytes(1):
            raise ValueError("invalid LMT")
        count = struct.unpack_from("<H",b,6)[0]
        available = {}
        for clip in cfg["motions"]:
            off = struct.unpack_from("<I",b,8+clip*4)[0] if 0 <= clip < count else 0
            available[str(clip)] = struct.unpack_from("<I",b,off+8)[0] if off else 0
        resources["motion_lengths"] = available
        compare("motion.missing", [], [k for k,v in available.items() if not v])
    return resources


def quest_checks(native, cfg, members, compare):
    from frontier_quest import EXT
    quests = {}
    for number in cfg["quests"]:
        stem = f"questData_{number}"
        data = member(native/f"loc/arc/quest/q{number}.arc", members, EXT, stem)
        loose = native/f"loc/quest/questData/{stem}.ext"
        compare(stem+".loose", True, loose.is_file() and loose.read_bytes()==data)
        if len(data)<108:
            raise ValueError("truncated EXT "+stem)
        identity = re.fullmatch(r"em([0-9]+)_([0-9]+)\.arc",cfg["arc"])
        if identity:
            compare(stem+".first_species",list(map(int,identity.groups())),list(data[100:102]))
        quests[str(number)] = list(data[105:108])
    return quests


def package(root, base, cfg, members, compare, pending, mods, export):
    before = len(pending)
    folder = base / cfg["package"]
    mod = folder / cfg["mod"]
    report = json.loads((folder/cfg.get("manifest","candidate.json")).read_text("utf-8-sig"))
    manifest = report[cfg["hash_key"]] if "hash_key" in cfg else report
    prefix = cfg.get("manifest_prefix","")
    side = {k:v for k,v in manifest.items() if not k.startswith(prefix)}
    if prefix:
        all_files = {p.relative_to(folder).as_posix() for p in (folder/"mods").rglob("*") if p.is_file()}
        compare("package.paired_unlisted",[],sorted(all_files-set(manifest)))
    if side:
        compare("package.companion", [], sorted(k for k,v in side.items()
                if not (folder/k).is_file() or sha(folder/k)!=v))
    manifest = {k[len(prefix):]:v for k,v in manifest.items() if k.startswith(prefix)}
    if not manifest:
        raise ValueError("empty candidate")
    listed = {Path(k).as_posix(): v for k,v in manifest.items()}
    files = {f.relative_to(mod).as_posix(): f for f in mod.rglob("*") if f.is_file()}
    compare("package.unlisted", [], sorted(files.keys()-listed.keys()-{"gu-mod.json"}))
    compare("package.missing_or_changed", [], sorted(
        k for k,v in listed.items() if k not in files or sha(files[k]) != v))
    plugin = files[one(files, cfg["plugin"])]
    data = plugin.read_bytes()
    if "built" in cfg:
        compare("package.built", sha(base/cfg["built"]), sha(plugin))
    if "nro_key" in cfg:
        compare("package.nro_manifest", report[cfg["nro_key"]], sha(plugin))
    payload = cfg.get("native") == "."
    if payload:
        files = {"romfs/nativeNX/"+k:f for k,f in files.items()}
    meta = (folder if payload else mod)/"gu-mod.json"
    if payload and meta.is_file():
        files["gu-mod.json"] = meta
    info = json.loads(meta.read_text("utf-8-sig")) if meta.is_file() else {}
    if "version" in report:
        compare("package.version",report["version"],info.get("version"))
    compare("package.version_present", True, bool(info.get("version")))
    deps = set(cfg.get("requires", []))
    for name, service in cfg.get("services", {}).items():
        if service.encode()+b"\0" in data:
            deps.add(name)
    declared = info.get("requires", [])
    if not isinstance(declared, list) or not all(isinstance(x, str) for x in declared):
        raise ValueError("invalid gu-mod.requires")
    compare("package.undeclared", [], sorted(deps-set(declared)))
    out = dict(files=len(files), version=info.get("version"), providers={})
    out["manifest_files"] = len(manifest) + len(side)
    if "quests" in cfg:
        out["quests"] = quest_checks(mod/cfg.get("native","romfs/nativeNX"),cfg,members,compare)
    if side:
        out["companion_files"] = len(side)
    if mods:
        if not mods.is_dir():
            raise ValueError("missing mods root")
        live = mods/cfg.get("installed_mod",mod.name)
        if payload:
            owners = list(mods.glob("*/romfs/nativeNX/plugins/"+cfg["plugin"]))
            if len(owners)>1:
                compare("installed.owners",1,len(owners))
            if len(owners)==1:
                live = owners[0].parents[3]
        observed = {p.relative_to(live).as_posix():p for p in live.rglob("*") if p.is_file()}
        if not observed:
            out["installed"] = "NOT_FOUND"
            pending.append("未发现候选安装目录，单独核对共享依赖")
        elif "contact_provider" in report:
            key = next((k for k in observed if Path(k).name==cfg["plugin"]),None)
            if key and sha(observed[key]) in report["contact_provider"].get("client_must_replace_not_co_load",[]):
                out["replace_only"] = key
                pending.append("已有旧供方，只能替换，不能并装")
        for key, markers in cfg.get("provider_markers",{}).items():
            hits = []
            for plugin_path in mods.glob("*/romfs/nativeNX/plugins/*.nro"):
                binary = plugin_path.read_bytes()
                if all(marker.encode() in binary for marker in markers):
                    hits.append(plugin_path.relative_to(mods).as_posix())
            out["providers"][key] = hits
            candidate = cfg.get("provider_candidate")
            if candidate:
                nro = root/candidate
                out["paired_provider_candidate"] = str(candidate)
                if nro.is_file():
                    binary = nro.read_bytes()
                    compare("provider.candidate."+key,True,all(m.encode() in binary for m in markers))
                else:
                    pending.append("未找到配套候选供方")
            if len(hits) != 1:
                pending.append(f"{key} 找到 {len(hits)} 个符合标记的现装提供者，注册待核")
        out["required_assets"] = {}
        for key, expected in report.get("required_map_provider",{}).items():
            matches = list(mods.glob("*/romfs/nativeNX/"+key))
            out["required_assets"][key] = {p.relative_to(mods).as_posix():sha(p) for p in matches}
            compare("map."+key,[expected],list(out["required_assets"][key].values()))
            if key in cfg.get("map_reference",{}) and len(matches)==1:
                prior = root/cfg["map_reference"][key]
                if not prior.is_file() or sha(prior)!=expected:
                    pending.append("地图对照文件缺失或不匹配，未归因")
                elif sha(matches[0])!=expected:
                    def data(path):
                        return {(n,k):u() for n,k,_,_,u in members(path.read_bytes())}
                    ref, active = data(prior), data(matches[0])
                    out.setdefault("map_changes",{})[key] = sorted(n for n,k in ref.keys()|active.keys()
                                                                  if ref.get((n,k))!=active.get((n,k)))
        for key,expected in side.items():
            path = Path(key)
            if "romfs" not in path.parts:
                continue
            rel = Path(*path.parts[path.parts.index("romfs"):]).as_posix()
            found = list(mods.glob("*/"+rel))
            compare("companion."+rel,[expected],[sha(p) for p in found])
            out.setdefault("companion_locations",{})[rel] = [p.relative_to(mods).as_posix() for p in found]
        out["installed_differences"] = sorted(k for k,f in files.items()
                                              if k not in observed or sha(observed[k]) != sha(f)) if observed else []
        if observed:
            out["installed"] = "DIFFERENT" if out["installed_differences"] else "MATCH_LISTED"
        compare("installed.missing_or_changed", [], out["installed_differences"])
        extras = sorted(k for k in observed.keys()-files.keys() if k.startswith("romfs/"))
        compare("installed.extra_romfs", [], extras)
        if extras:
            out["installed"] = "DIFFERENT"
        for name in sorted(deps.union(declared)):
            providers = [p for p in mods.glob("*/romfs/nativeNX/plugins/*.nro") if p.name == name]
            out["providers"][name] = [p.relative_to(mods).as_posix() for p in providers]
            compare("provider.count."+name, 1, len(providers))
            if len(providers) == 1 and name in cfg.get("services", {}):
                compare("provider.marker."+name, True,
                        cfg["services"][name].encode()+b"\0" in providers[0].read_bytes())
        out["runtime"] = "NOT_CHECKED"
        collisions = {}
        peers = [p for p in mods.iterdir() if p.is_dir() and p != live]
        for key in files:
            if key.startswith("romfs/"):
                others = [p.name for p in peers if (p/key).is_file()]
                if others:
                    collisions[key] = others
        if collisions:
            out["overlays"] = collisions
            pending.append("存在同路径资源，需核对实际挂载顺序及内容")
    else:
        out["installed"] = "NOT_CHECKED"
    if export:
        import hashlib
        with ZipFile(export) as z:
            entries = [e for e in z.infolist() if not e.is_dir()]
            compare("export.duplicates", len(entries), len({e.filename.casefold() for e in entries}))
            by_name = {e.filename: e for e in entries}
            prefix = one(by_name, cfg["plugin"])
            key = one(files,cfg["plugin"])
            if side:
                compare("export.companion", [], sorted(k for k,v in side.items()
                        if not any(name.endswith(k) and hashlib.sha256(z.read(name)).hexdigest()==v
                                   for name in by_name)))
            if not prefix.endswith(key):
                raise ValueError("unexpected export plugin location")
            prefix = prefix[:-len(key)]
            compare("export.extra_romfs", [], sorted(k for k in by_name
                    if k.startswith(prefix+"romfs/") and k[len(prefix):] not in files))
            drift = []
            for k,f in files.items():
                if prefix+k not in by_name or hashlib.sha256(z.read(prefix+k)).hexdigest() != sha(f):
                    drift.append(k)
            compare("export.missing_or_changed", [], sorted(drift))
            out["export_changes"] = len(drift)
    if "build_map" in cfg:
        spec = cfg["build_map"]
        tree = ast.parse((root/spec["file"]).read_text("utf-8-sig"))
        bindings = [node.value for node in tree.body if isinstance(node, ast.Assign)
                    and any(isinstance(t,ast.Name) and t.id==spec["variable"] for t in node.targets)]
        if len(bindings) != 1:
            pending.append("未识别构建入口映射")
        else:
            path = ast.literal_eval(bindings[0]).get(spec["key"])
            expected = (base/cfg["src"]).parent.relative_to(root).as_posix()
            compare("build.source", expected, path)
    if "tune" in cfg:
        out["quest_hp"] = {}
        for number in cfg["quests"]:
            rule = dict(tune=cfg["tune"],quest=f"q{number}.arc",hp_index_offset=105,
                        resident=cfg["resident"])
            out["quest_hp"][str(number)] = health(root,base,dict(health=rule,arc=cfg['arc']),mod,listed,members,
                                                  compare,pending,mods)
    if "health" in cfg:
        out["health"] = health(root, base, cfg, mod, listed, members, compare, pending, mods)
    out["incomplete"] = len(pending) > before
    return out
