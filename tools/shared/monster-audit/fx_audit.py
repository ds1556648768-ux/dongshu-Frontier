"""Static comparison of independently recorded FZ calls, GU source and packaged effects."""
import csv
from collections import defaultdict
import hashlib
import json
from pathlib import Path
import re
import struct
import tomllib


def read_csv(path):
    with path.open(encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def rust(path):
    # Only for the named, straight-line source checks. No runtime reachability inference.
    text = re.sub(r"//[^\n]*|/\*.*?\*/", "", path.read_text("utf8"), flags=re.S)
    return re.sub(r"\s+", "", text)


def pel_refs(pel):
    if pel[:3] != b"PEL":
        raise ValueError("wrong particle bank")
    pos = 16
    names = []
    for _ in range(struct.unpack_from("<I", pel, 12)[0]):
        size = pel[pos]
        names.append(pel[pos+1:pos+1+size].decode())
        pos += size+162
    if not names or pos > len(pel):
        raise ValueError("invalid PEL")
    return names


def resource_layers(native, arc, members):
    """Check internal and loose PEL references without inferring program calls."""
    resources = {}
    for name, kind, _, _, unpack in members(arc.read_bytes()):
        if kind not in (0x5a525c16, 0x6d5ae854):
            continue
        if (name, kind) in resources:
            raise ValueError("duplicate particle resource "+name)
        resources[name,kind] = unpack
    banks = {name: pel_refs(unpack()) for (name,kind),unpack in resources.items()
             if kind == 0x5a525c16}
    for p in native.rglob("*.pel"):
        key = str(p.relative_to(native).with_suffix("")).replace("/", chr(92))
        if key in banks:
            raise ValueError("overlapping loose PEL "+key)
        banks[key] = pel_refs(p.read_bytes())
    loose = {str(p.relative_to(native).with_suffix("")).replace("/", chr(92))
             for p in native.rglob("*.efl")}
    unresolved = sorted({n for names in banks.values() for n in names
                         if (n,0x6d5ae854) not in resources and n not in loose})
    return dict(banks={name:len(rows) for name,rows in banks.items()},
                layers=sum(map(len,banks.values())), unresolved=unresolved)


def check_pack(folder, cfg, members):
    manifest = json.loads((folder/"candidate.json").read_text("utf8"))
    report = json.loads((folder/"readback.json").read_text("utf8"))
    def artifact(name):
        keys = [k for k in manifest if Path(k).name == name]
        if len(keys) != 1:
            raise ValueError(f"expected one {name} in candidate")
        path = folder/cfg["mod"]/keys[0]
        if sha(path) != manifest[keys[0]]:
            raise ValueError(f"stale package: {name}")
        return path
    nro = artifact(cfg["plugin"])
    if sha(nro) != report["plugin"]:
        raise ValueError("report and NRO disagree")
    arc = artifact(cfg["arc"])
    resources = {(n, k): unpack for n, k, _, _, unpack in members(arc.read_bytes())}
    pel = resources[cfg["pel"], 0x5a525c16]()
    names = pel_refs(pel)
    missing = [n for n in names if (n, 0x6d5ae854) not in resources]
    lmt = [unpack for (n, _), unpack in resources.items() if n == cfg["motion"]]
    if len(lmt) != 1:
        raise ValueError("missing or ambiguous LMT")
    return report, len(names), missing, lmt[0]()


def motion_rows(text):
    body = text.split("pub fn motion_effects")[1].split("pub const FX_")[0]
    rows = []
    for clip, part in re.findall(r"^(\d+) => &\[(.*?)^\],", body, re.M | re.S):
        for frame, joint, offset, flags, route in re.findall(
                r"MotionEffect\{frame:(\d+),joint:(\d+),offset:\[([^\]]+)\],flags:(\d+),route:FX_(\d+_\d+)\}", part):
            rows.append((int(clip), int(frame), int(joint), route, list(map(float, offset.split(","))), int(flags)))
    if not rows or len(rows) != body.count("MotionEffect{"):
        raise ValueError("unsupported motion event layout")
    return rows


def check_motion(cfg, base, bindings, evidence, variants, lmt, compare):
    reference = (base/cfg["reference"]).read_text("utf8")
    children = r"pub const CHILDREN_(\d+_\d+): .*?= &\[(.*?)\];"
    old = dict(re.findall(children, reference, re.S))
    new = dict(re.findall(children, bindings, re.S))
    for route in sorted(old.keys() | new.keys()):
        compare(route+".track_baseline", old.get(route), new.get(route))
    expected = motion_rows(reference)
    for change in cfg.get("retime", []):
        indices = [i for i,r in enumerate(expected) if r[0] == change["clip"] and r[3] == change["route"]]
        if not change["reason"] or [expected[i][1] for i in indices] != change["before"]:
            raise ValueError("retiming does not match source")
        for i, frame in zip(indices, change["after"], strict=True):
            clip, _, *rest = expected[i]
            expected[i] = (clip, frame, *rest)
    # Stable sort keeps the source order of events at the same sample.
    expected.sort(key=lambda r: r[:2])
    actual = motion_rows(bindings)
    csv_rows = read_csv(evidence/"motion-events.csv")
    compare("events.count", len(expected), len(actual))
    compare("motion_csv.count", len(actual), len(csv_rows))
    windows = {}
    for v in variants:
        for c, start, end in re.findall(r"(\d+)\s*\[(\d+)–(\d+)\]", v["片段和采样范围"]):
            windows.setdefault(int(c),set()).add((int(start),int(end)))
    def length(clip):
        off = struct.unpack_from("<I", lmt, 8+4*clip)[0]
        return struct.unpack_from("<I", lmt, off+8)[0] if off else 0
    for c, spans in windows.items():
        for start, end in spans:
            if not 0 <= start <= end < length(c):
                compare(f"clip[{c}].range", [0,length(c)-1], [start,end])
    active = 0
    for i, row in enumerate(actual):
        if i < len(expected):
            compare(f"event[{i}]", expected[i], row)
        c, frame, joint, fx = row[:4]
        size = length(c)
        if i < len(csv_rows):
            r = csv_rows[i]
            compare(f"csv[{i}]", [c,frame,joint,fx,size],
                    [int(r["片段"]),int(r["采样"]),int(r["关节"]),r["路线"],int(r["长度"])])
        if any(lo <= frame <= hi for lo,hi in windows.get(c,())):
            active += 1
        elif size or c in windows:
            compare(f"event[{i}].outside", "inside active window", [c,frame,fx])
    return dict(total=len(actual), in_window=active, empty_lmt=sorted({r[0] for r in actual if not length(r[0])}))


def check_fx(base, config, members, override=None):
    cfg = tomllib.loads(config.read_text("utf8"))
    folder = base/(override or cfg["package"])
    report, count, missing, lmt = check_pack(folder, cfg, members)
    diffs, pending = [], []
    def compare(field, want, got):
        if want != got:
            diffs.append(dict(field=field, expected=want, actual=got))
    compare("PEL.missing_EFL", [], missing)
    compare("PEL.layers", report["layers"], count)
    evidence = folder/"FX-review"
    variants = read_csv(evidence/"variants.csv")
    parents = read_csv(evidence/"children.csv")
    rows = {r["父路线"]: r for r in parents}
    if not variants or not parents or len(rows) != len(parents):
        raise ValueError("empty FX evidence or duplicate parent")
    if any(not r["父路线"] or not r["子路线"] for r in parents):
        raise ValueError("blank parent/child route")
    compare("variants", report["variants"], len(variants))
    compare("variant identities", len(variants), len({
        (v["动作或转阶段"], v["阶段"], v["朝向下界"]) for v in variants}))
    active = {key for key, row in rows.items() if row["片段"]}
    compare("reported drivers", sorted(active), sorted(report["child_drivers"]))
    for key in sorted(active):
        compare(key+".driver", "已调用时钟", rows[key]["静态状态"])
    source = json.loads((base/cfg["actions"]).read_text("utf8"))
    original = {(k, str(v["phase"]), str(v["bearing_ge"])): v
                for k, entries in source["actions"].items() for v in entries}
    for phase, steps in source["phase_entries"].items():
        original["phase"+phase,phase,"0"] = {"motion_steps": [[c] for c in steps]}
    observed = {(v["动作或转阶段"],v["阶段"],v["朝向下界"]): v for v in variants}
    compare("missing variants", [], sorted(original.keys()-observed.keys()))
    compare("unexpected variants", [], sorted(observed.keys()-original.keys()))
    for identity in original.keys() & observed.keys():
        expected = [step[0] for step in original[identity]["motion_steps"]]
        got = list(map(int, re.findall(r"(\d+)\s*\[", observed[identity]["片段和采样范围"])))
        compare("clips "+str(identity), expected, got)
    same = (base/cfg["built"]).is_file() and sha(base/cfg["built"]) == report["plugin"]
    reader = None
    reach = None
    drift = []
    extracted = {}
    if same and cfg.get("reader"):
        if cfg["reader"] != "shell_markers":
            raise ValueError("unsupported FX reader")
        from fx_shells import Reader
        reader = Reader(base,cfg,lmt)
        from delivery import selector, windows
        span_count = windows(reader, original, cfg, compare)
        if "phase_distance_rolls" in source and "programs" in source:
            paths, unknown = selector(source, reader.routes, compare)
            reach = dict(clips=span_count, missing_macros=unknown, discrepancies={})
            if unknown:
                pending.append(f"选招宏缺少脚本 {unknown}，未查到路径的组合保持未定")
        else:
            pending.append("缺少权重表或宏脚本，未分类选招路径")
        for identity in original:
            steps, names = reader.collect(identity)
            extracted[identity] = names
            compare("GU steps "+str(identity), [s[0] for s in original[identity]["motion_steps"]],
                    [s[0] for s in steps])
            if identity not in observed:
                continue
            old = observed[identity]
            history = set(old["独立程序效果（依赖实际触发）"].split(" / "))-{""}
            if names != history:
                drift.append(dict(identity=identity, report=sorted(history), source=sorted(names)))
            windows = " → ".join(f"{c} [{s}–{e}]" for c,s,e in steps)
            compare("windows "+str(identity), old["片段和采样范围"], windows)
            old["片段和采样范围"] = windows
        compare("FX-review.stale_program_calls", [], drift)
        unresolved = sorted(reader.available-set().union(*extracted.values()))
        if unresolved:
            pending.append("程序引用尚未归属到动作 "+", ".join(unresolved))
        for parent, row in rows.items():
            declared = sorted(int(c) for c in row["片段"].split(",") if c)
            generated = sorted(c for c, names in reader.clip_calls.items() if parent in names)
            if generated or parent in reader.available:
                compare(parent+".reported_program_clips", generated, declared)
                if generated:
                    active.add(parent)
    attacks = read_csv(base/cfg["attacks"]) if "attacks" in cfg else []
    rules = {r["parent"]: r for r in cfg["event"]}
    if not rules or len(rules) != len(cfg["event"]):
        raise ValueError("missing or duplicate event baseline")
    coverage = {}
    for key, rule in rules.items():
        if "constructor" in rule:
            pos, neg = set(), set()
            phases = defaultdict(set)
            for row in attacks:
                if row["kind"] != rule["constructor"] or row["r2"] != str(rule["row"]):
                    continue
                if row["trace issue"] or not row["Vita call site"]:
                    raise ValueError("incomplete launch trace "+str(row))
                clip = int(row["clip"])
                if row["r3"] == str(rule.get("skip_subtype")):
                    neg.add(clip)
                else:
                    pos.add(clip)
                    phases[clip].update(row["phases"].split())
            if not pos:
                raise ValueError("missing constructor rows for "+key)
            flag = rule.get("conditional")
            gated = {step[0] for action in original.values() if flag and action.get(flag)
                     for step in action["motion_steps"] if str(step[0]) == flag.rsplit("_",1)[-1]}
            pos.update(gated)
        else:
            pos, neg = set(rule["clips"]), set(rule.get("exclude", []))
        if not rule["source"].strip() or not pos or pos & neg:
            raise ValueError(f"invalid source conditions for {key}")
        rec = rows.get(key, {})
        actual = sorted(int(x) for x in rec.get("片段", "").split(",") if x)
        if reader:
            actual = sorted(c for c,names in reader.clip_calls.items() if key in names)
        compare(key+".clips", sorted(pos), actual)
        compare(key+".children", sorted({t["route"] for t in rule["tracks"]}),
                sorted(rec.get("子路线", "").split(" / ")))
        bad, positive, negative = [], 0, 0
        expected_clips = set()
        for identity, action in original.items():
            clips = {step[0] for step in action["motion_steps"]}
            if "constructor" in rule:
                enabled = {c for c in clips & pos if (action.get(flag, False) if c in gated
                           else identity[1] in phases[c])}
            else:
                enabled = {c for c in clips & pos if str(c) not in cfg.get("gates", {})
                           or action[cfg["gates"][str(c)]]}
            expected_clips.update(enabled)
            expected = bool(enabled)
            if expected:
                positive += 1
            elif clips & (pos | neg):
                negative += 1
            got = observed.get(identity, {}).get("独立程序效果（依赖实际触发）", "")
            present = key in extracted.get(identity,set()) if reader else key in got.split(" / ")
            if expected != present:
                bad.append(identity)
        compare(key+".source_coverage", sorted(pos), sorted(expected_clips))
        compare(key+".variants", [], bad)
        if reach is not None:
            for action, phase, bearing in bad:
                label = f"{action}@{phase}/{bearing}"
                item = reach["discrepancies"].setdefault(label, dict(
                    macros=sorted(paths.get((action,phase), ())), routes=[]))
                item["routes"].append(key)
        if neg and not any(neg.intersection(step[0] for step in a["motion_steps"]) for a in original.values()):
            raise ValueError(f"missing negative example for {key}")
        coverage[key] = dict(source=rule["source"], positive=positive, negative=negative, mismatches=len(bad))
    # Historical CSVs can disprove coverage. Never attribute today's Rust code to an older binary.
    if reader is None:
        pending.append("历史报告仅用于回溯，未从对应版本源码重建程序调用")
    motion = None
    if not same:
        pending.append("候选与当前构建不同，未借用工作区源码证明历史版本")
    else:
        bindings = (base/cfg["bindings"]).read_text("utf8")
        motion = check_motion(cfg, base, bindings, evidence, variants, lmt, compare)
        groups = dict(re.findall(r"pub const CHILDREN_(\d+_\d+): .*?= &\[(.*?)\];", bindings, re.S))
        compare("binding.parent_inventory", sorted(groups), sorted(rows))
        routes = dict(re.findall(r"pub const FX_(\d+_\d+):usize=(\d+);", bindings))
        life = list(map(int, re.findall(r"\d+", bindings.split("ROUTE_LIFE:")[1].split("= &[")[1].split("]")[0])))
        data = bytes(map(int, bindings.split("pub static EFFECTS:")[1].split("&[")[1].split("]")[0].split(",")))
        for key, body in groups.items():
            tracks = re.findall(r"route: FX_(\d+_\d+), delay: (\d+), interval: (\d+), life: (\d+), offset: \[([^\]]+)\]", body)
            compare(key+".parsed_tracks", body.count("ChildEmitter {"), len(tracks))
            compare(key+".child_catalog", sorted({t[0] for t in tracks}), sorted(rows.get(key,{}).get("子路线","").split(" / ")))
            if key in active:
                compare(key+".dispatch", True, f"FX_{key} => CHILDREN_{key}," in bindings)
            if key in rules:
                rule = rules[key]
                compare(key+".clock", rule["tracks"], [
                    dict(route=r,delay=int(d),interval=int(i),life=int(l),offset=list(map(float,o.split(","))))
                    for r,d,i,l,o in tracks])
                if key in routes:
                    compare(key+".parent_life", rule["life"], life[int(routes[key])])
        if reader:
            compare("missing program bindings", [], sorted(reader.available-routes.keys()))
            for alias, idx in reader.named.items():
                first, size = struct.unpack_from("<HH",data,4*idx)
                if not size or first+size > count:
                    compare(alias+".range",[0,count],[first,first+size])
        for route, idx in routes.items():
            a, n = struct.unpack_from("<HH", data, 4*int(idx))
            if n == 0 or a+n > count:
                compare(route+".range", [0,count], [a,a+n])
        for route in set(rules) | {t["route"] for r in rules.values() for t in r["tracks"]}:
            if route not in routes or route not in cfg["layers"]:
                compare(route+".binding", True, False)
                continue
            first, length = struct.unpack_from("<HH", data, int(routes[route])*4)
            compare(route+".layers", cfg["layers"][route], [first,length])
            compare(route+".PEL_range", True, length > 0 and first+length <= count)
        # Compare complete launch tables, including duplicate emissions and guarded arms.
        for section in cfg.get("sections", []):
            def region(path):
                text = rust(base/path)
                start = text.index(section["start"])
                return text[start:text.index(section["stop"], start)]
            compare(section["current"]+" launch table", region(section["reference"]), region(section["current"]))
        for path, snippets in cfg["calls"].items():
            text = rust(base/path)
            for fragment in snippets:
                compare(path+" "+fragment, True, re.sub(r"\s+", "", fragment) in text)
        for path, checks in cfg.get("counts", {}).items():
            text = rust(base/path)
            for call, expected in checks.items():
                compare(path+" "+call, expected, text.count(re.sub(r"\s+", "", call)))
    unverified = set(rows)-set(rules)
    if active-set(rules):
        pending.append("已调用但未独立核对原版条件 "+", ".join(sorted(active-set(rules))))
    if unverified-active:
        pending.append("未见调用，未证明不可达 "+", ".join(sorted(set(rows)-active-set(rules))))
    pending.extend(cfg.get("pending", []))
    program = [dict(action=k,phase=int(p),bearing=int(b),routes=sorted(names))
               for (k,p,b),names in extracted.items()]
    return dict(selector=reach, program_variants=program, package=str(folder), plugin=report["plugin"], current_build=same,
                events=coverage, motion=motion, inventory=reader.inventory if reader else None,
                stale_variants=len(drift), differences=diffs, pending=pending,
                parents=len(rows), variants=len(variants), layers=count)
