"""Offline GU monster table checks. No source-game extraction, subprocess or model calls."""
from __future__ import annotations

from zipfile import BadZipFile
import argparse
import csv
import json
import math
import os
from pathlib import Path
import re
import struct
import sys
import tomllib
import zlib
from collections import defaultdict
from contextlib import nullcontext
from itertools import zip_longest

HOME = Path(__file__).resolve().parent
ROOT = HOME.parents[1]


def load(path):
    with path.open("rb") as f:
        return tomllib.load(f)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def tables(path, names, members):
    """Use the team's ARC reader, loading just the configured members."""
    wanted = {v.replace("/", "\\"): k for k, v in names.items()}
    require(len(wanted) == len(names), "duplicate member path in layout")
    found = {}
    for name, _, _, _, unpack in members(path.read_bytes()):
        key = wanted.get(name.replace("/", "\\"))
        if key is None:
            continue
        require(key not in found, f"duplicate member {name}")
        data = unpack()
        require(len(data) >= 16 and data[:4] == key.encode("ascii") + b"\0",
                f"{name}: invalid {key} header")
        found[key] = data
    missing = set(names) - found.keys()
    require(not missing, f"{path}: missing {sorted(missing)}")
    return found


def fixed(data, stride):
    n, = struct.unpack_from("<I", data, 8)
    # Team body_data appends an uncounted pair of END joints and 40 zeros.
    end = 16 + n * stride
    if data[:4] == b"BDD\0" and len(data) > end:
        require(data[end:] == b"\xff" * 4 + bytes(40), "invalid BDD end marker")
        data = data[:end]
    require(len(data) == 16 + n * stride, f"{data[:3]!r}: invalid count or size")
    return [data[i:i+stride] for i in range(16, len(data), stride)]


def volumes(data):
    n, = struct.unpack_from("<I", data, 8)
    end = 16 + 8*n
    require(end <= len(data), "HTS index truncated")
    groups = []
    for i in range(n):
        count, pos = struct.unpack_from("<II", data, 16 + 8*i)
        require(not count or end <= pos <= len(data) - 48*count, f"HTS[{i}] out of bounds")
        groups.append([data[j:j+48] for j in range(pos, pos + count*48, 48)])
    return groups


def shape(raw, body):
    if body:
        joint, _, kind, zone, part, flags, gate, _, radius, *xyz = struct.unpack("<8H7f", raw)
        tags = (zone, part)
    else:
        joint, _, kind, _, gate, flags, radius, *xyz = struct.unpack("<6H9f", raw)
        tags = ()
    require(radius >= 0 and all(math.isfinite(x) for x in [radius, *xyz]),
            f"invalid geometry at joint {joint}")
    return (joint, gate, flags, *tags)


def hit(raw):
    delay, active, power = struct.unpack_from("<3H", raw)
    return dict(delay=delay, active=active, window=delay+active, power=power,
                reaction=raw[6], status_amount=raw[24], group=raw[25],
                flags=[raw[8], raw[9], raw[11]])


def delivery_config(p, path):
    cfg = {}
    if "fx_profile" in p:
        fx = load(path.parent/p["fx_profile"])
        cfg.update({k: fx[k] for k in ("package", "mod", "plugin", "built", "src", "arc") if k in fx})
    cfg.update(p["delivery"])
    return cfg


def check(profile, root, layouts, members, installed=None):
    p = load(profile)
    base = root / p["project"]
    arc = base / p["arc"]
    names = {k: v.format(tag=p["tag"]) for k, v in layouts[p["layout"]].items()}
    names.update(p.get("members", {}))
    data = tables(arc, names, members)
    rows = [hit(b) for b in fixed(data["HDE"], 32)]
    body = [shape(b, True) for b in fixed(data["BDD"], 44)]
    groups = [[shape(b, False) for b in g] for g in volumes(data["HTS"])]
    counts = {"HDE": len(rows), "BDD": len(body), "HTS": len(groups)}
    diffs, coverage = [], {}
    result = dict(profile=profile.name, name=p["name"], arc=str(arc), scope=p["scope"],
                  counts=counts, compared=coverage, differences=diffs,
                  pending=p.get("pending", []), installed="not_checked")

    def compare(key, expected, actual):
        if expected != actual:
            diffs.append(dict(field=key, expected=expected, actual=actual))

    def at(i):
        require(0 <= i < len(rows), f"invalid HDE index {i}")
        return rows[i]

    for field, expected in p.get("counts", {}).items():
        compare("count."+field, expected, counts[field])
    for i, r in enumerate(rows):
        group = r["group"]
        require(group < len(groups), f"HDE[{i}] refers to missing HTS[{group}]")
        if not groups[group]:
            diffs.append(dict(field=f"HDE[{i}].group", actual=group, problem="empty HTS"))
    if "essence" in p:
        e = p["essence"]
        pos = e["offset"] + e["field"]
        stride = e["stride"]
        require(pos >= 0 and stride > 0 and e["values"], "invalid DTT profile")
        compare("DTT.essence", e["values"],
                list(data["DTT"][pos:pos+stride*len(e["values"]):stride]))

    bindings = {}
    if "bindings" in p:
        text = (base / p["bindings"]).read_text(encoding="utf-8-sig")
        pattern = r"pub const ATTACK_(\w+):\s*\(u16,\s*u32\)\s*=\s*\((\d+),\s*\d+\);\s*// source row (\d+)"
        for name, i, source in re.findall(pattern, text):
            i = int(i)
            require(i not in bindings, f"duplicate binding index {i}")
            bindings[i] = (name, int(source))
        compare("bindings.indices", list(range(len(rows))), sorted(bindings))
        coverage["bindings"] = len(bindings)
        if p.get("windows"):
            match = re.search(r"ATTACK_WINDOW_FRAMES:\s*&\[u32\]\s*=\s*&\[([^\]]*)\]", text)
            require(match, "missing ATTACK_WINDOW_FRAMES")
            windows = [int(v) for v in match[1].split(",") if v.strip()]
            compare("windows.count", len(rows), len(windows))
            for i, (w, r) in enumerate(zip(windows, rows)):
                compare(f"HDE[{i}].window", w, r["window"])
            coverage["windows"] = min(len(rows), len(windows))

    if "collision" in p:
        selected = defaultdict(list)
        with (base / p["collision"]).open(encoding="utf-8-sig", newline="") as f:
            for line in csv.DictReader(f):
                if line["usage"] != "selected" or not line["GU joint"]:
                    continue
                i = int(line["GU HDE"]) if line["GU HDE"] else None
                fields = ["GU joint", "GU break gate", "GU flags"]
                if i is None:
                    fields.extend(["hitzone", "stagger part"])
                else:
                    at(i)
                    if bindings:
                        compare(f"binding[{i}]", (line["attack"], int(line["source attack row"])),
                                bindings.get(i))
                selected[i].append(tuple(int(line[k], 0) for k in fields))
        expected_body = selected.pop(None, [])
        compare("BDD.count.csv", len(expected_body), len(body))
        for i, (a, b) in enumerate(zip(expected_body, body)):
            compare(f"BDD[{i}].joint_gate_flags_zone_part", a, b)
        compare("collision.indices", list(range(len(rows))), sorted(selected))
        for i, shapes in selected.items():
            compare(f"HDE[{i}].joint_gate_flags", shapes, groups[at(i)["group"]])
        coverage["collision_rows"] = len(selected)

    for ref in p.get("reports", []):
        report = json.loads((base / ref["path"]).read_bytes())
        records = report[ref["rows"]]
        require(records and ref["fields"], "empty report or field mapping")
        seen = set()
        for item in records:
            i = item[ref["index"]]
            require(i not in seen, f"duplicate report index {i}")
            seen.add(i)
            r = at(i)
            for field, source in ref["fields"].items():
                compare(f"HDE[{i}].{field}", item[source], r[field])
            if bindings and "binding" in item:
                compare(f"report.binding[{i}]", (item["binding"], item["source_row"]), bindings.get(i))
        if ref.get("complete"):
            compare("report.indices", list(range(len(rows))), sorted(seen))
        coverage[ref["path"]] = len(seen)

    for sample in p.get("samples", []):
        i = sample["index"]
        for field, value in sample["expect"].items():
            compare(f"{sample['label']} HDE[{i}].{field}", value, at(i)[field])
    if "delivery" in p:
        cfg = delivery_config(p, profile)
        folder = base/cfg["package"]/cfg["mod"]
        candidates = list(folder.rglob(cfg["arc"]))
        require(len(candidates) == 1, "delivery ARC missing or ambiguous")
        other = data if candidates[0] == arc else tables(candidates[0], names, members)
        changed = [k for k in data if data[k] != other[k]]
        compare("delivery.combat_tables", [], changed)
        if "DTT" in changed:
            result["base_hp_comparison"] = [struct.unpack_from("<i", x["DTT"], 56)[0] for x in (data, other)]
        if "HDE" in changed:
            result["delivery_rows"] = [
                dict(index=i, baseline=hit(a) if a else None, candidate=hit(b) if b else None)
                for i, (a, b) in enumerate(zip_longest(fixed(data["HDE"], 32),
                                                       fixed(other["HDE"], 32))) if a != b]
    if installed:
        other = tables(installed, names, members)
        changed = [k for k in data if data[k] != other[k]]
        result["installed"] = {"arc": str(installed), "changed_tables": changed}
        compare("installed.tables", [], changed)
        if "HDE" in changed:
            result["installed"]["changed_rows"] = [
                i for i, (a, b) in enumerate(zip_longest(fixed(data["HDE"], 32),
                                                       fixed(other["HDE"], 32))) if a != b]
    result["status"] = "DIFF" if diffs else "MATCH_CHECKED_FIELDS"
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("profiles", type=Path, nargs="*")
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--layouts", type=Path, default=HOME / "layouts.toml")
    parser.add_argument("--tools", type=Path)
    parser.add_argument("--installed-arc", type=Path)
    parser.add_argument("--json", action="store_true", help="write full report to stdout")
    parser.add_argument("--fx-only", action="store_true", help="require FX evidence; skip combat tables")
    parser.add_argument("--fx-package", type=Path, help="alternate release folder relative to project (FX only)")
    parser.add_argument("--mods-root", type=Path, help="compare installed mods and locate declared providers")
    parser.add_argument("--export-zip", type=Path, help="compare one exported archive with its candidate")
    parser.add_argument("--services", action="store_true", help="audit the independent FHR/HCM release")
    parser.add_argument("--service-package", type=Path, help="override service release directory")
    parser.add_argument("--frontier-sdk", action="store_true", help="audit dongshu-Frontier SDK, runtime, skills and weapon interfaces")
    parser.add_argument("--runtime-log",type=Path,help="one Forge session with DS140 callback receipts")
    parser.add_argument("--require-tick",action="append",default=[],help="package ID requiring registration followed by a live tick")
    args = parser.parse_args()
    if (args.runtime_log or args.require_tick) and not args.frontier_sdk:parser.error("use --frontier-sdk for runtime receipts")
    if args.require_tick and not args.runtime_log:parser.error("--require-tick requires --runtime-log")
    if args.frontier_sdk:
        if args.service_package:parser.error("--frontier-sdk uses the runtime pinned in sdk.json")
        args.services=True
    if not args.profiles and not args.services:
        parser.error("provide profiles or --services")
    if args.service_package and not args.services:
        parser.error("--service-package requires --services")
    if args.services and (args.fx_only or args.export_zip or args.installed_arc):
        parser.error("service audit supports --mods-root, not FX or single ARC/ZIP flags")
    if args.fx_only and (args.mods_root or args.export_zip):
        parser.error("delivery options require the full audit")
    if args.export_zip and len(args.profiles) != 1:
        parser.error("--export-zip requires one profile")
    if args.fx_package and (not args.fx_only or len(args.profiles) != 1):
        parser.error("--fx-package requires --fx-only and one profile")
    if args.fx_only and args.installed_arc:
        parser.error("--installed-arc applies to combat tables only")
    if args.installed_arc and len(args.profiles) != 1:
        parser.error("--installed-arc requires exactly one profile")
    root = args.root.resolve()
    sys.path.insert(0, str(args.tools or root / "mhgu-mods/tools"))
    from frontier_quest import members
    layouts = load(args.layouts)
    workshop = Path(os.environ.get("GU_WORKSHOP", root.parent / "MHF cn" / "equipment_workshop"))
    activity = nullcontext()
    if (workshop / "tool_activity.py").is_file():
        sys.path.insert(0, str(workshop))
        from tool_activity import job
        activity = job("monster-audit", "GU 怪物静态核对", len(args.profiles),
                       caller=os.environ.get("WORKSHOP_CALLER", "local"))
    results = []
    with activity as progress:
        for index, path in enumerate(args.profiles, 1):
            try:
                profile = load(path)
                if args.fx_only:
                    result = dict(profile=path.name, scope="FX", counts={}, compared={}, differences=[],
                                  pending=[], installed="not_checked", status="MATCH_CHECKED_FIELDS")
                else:
                    installed = args.installed_arc
                    if args.mods_root and not installed:
                        if not args.mods_root.is_dir():
                            raise ValueError("missing mods root")
                        tag = profile["tag"]
                        matches = list(args.mods_root.glob(f"*/romfs/nativeNX/arc/enemy/{tag}.arc"))
                        if len(matches) == 1:
                            installed = matches[0]
                    result = check(path, root, layouts, members, installed)
                    if args.mods_root and not installed:
                        result["installed"] = dict(candidates=[str(p) for p in matches])
                        result["pending"].append("装机 ARC 缺失或不唯一，未推断挂载选择")
                        if not result["differences"]:
                            result["status"] = "DELIVERY_INCOMPLETE"
                if "fx_profile" in profile:
                    from fx_audit import check_fx
                    fx = check_fx(root/profile["project"], path.parent/profile["fx_profile"],
                                  members, args.fx_package)
                    result["fx"] = fx
                    result["differences"].extend(fx["differences"])
                    result["pending"].extend(fx["pending"])
                    if result["differences"]:
                        result["status"] = "DIFF"
                    elif fx["pending"]:
                        result["status"] = "FX_INCOMPLETE"
                else:
                    result["fx"] = "NOT_CHECKED"
                    if args.fx_only:
                        result["pending"].append("缺少独立特效基准")
                        result["status"] = "FX_INCOMPLETE"
                if "delivery" in profile and "fx_profile" not in profile:
                    from delivery import component_checks
                    cfg = delivery_config(profile, path)
                    folder = root/profile["project"]/(args.fx_package or cfg["package"])
                    def check_component(field, expected, actual):
                        if expected != actual:
                            result["differences"].append(dict(field=field, expected=expected, actual=actual))
                    if args.fx_only:
                        cfg.pop("motions",None)
                    result["assets"] = component_checks(folder,cfg,members,
                                                       check_component,result["pending"])
                    result["fx"] = "RESOURCE_ONLY"
                    if result["differences"]:
                        result["status"] = "DIFF"
                    else:
                        result["status"] = "FX_INCOMPLETE"
                    if not args.fx_only:
                        result["pending"].append("仅核对特效资源，原版触发与实际播放待验")
                if not args.fx_only and "delivery" in profile:
                    from delivery import package
                    def compare(field, expected, actual):
                        if expected != actual:
                            result["differences"].append(dict(field=field, expected=expected, actual=actual))
                    cfg = delivery_config(profile, path)
                    if isinstance(result["fx"], dict):
                        compare("delivery.fx.package", str(root/profile["project"]/cfg["package"]), result["fx"]["package"])
                    result["delivery"] = package(root, root/profile["project"], cfg, members,
                                                 compare, result["pending"], args.mods_root, args.export_zip)
                    if result["differences"]:
                        result["status"] = "DIFF"
                    elif result["delivery"].get("incomplete"):
                        result["status"] = "DELIVERY_INCOMPLETE"
                elif not args.fx_only:
                    result["delivery"] = "NOT_CHECKED"
                    if args.mods_root or args.export_zip:
                        result["pending"].append("缺少 delivery 配置，未核对完整包与服务")
                        if result["status"] != "DIFF":
                            result["status"] = "DELIVERY_INCOMPLETE"
            except (OSError, ValueError, SyntaxError, BadZipFile, IndexError, KeyError, TypeError, struct.error, zlib.error, RuntimeError) as exc:
                result = dict(profile=str(path), status="ERROR", error=str(exc))
            results.append(result)
            if progress:
                progress.update(done=index)
    if args.services:
        from services import verify
        try:
            if args.frontier_sdk:
                import runpy
                sdk=runpy.run_path(str(root/"dongshu-Frontier-SDK/manage.py"))
                item=sdk["check"](args.mods_root,log=args.runtime_log)
                for key in args.require_tick:
                    if item['runtime_evidence']['callbacks'].get(key)!='TICK_OBSERVED':
                        item['differences'].append('unobserved callback '+key)
                        item['status']='DIFF'
                results.append(item)
            else:
                results.append(verify(args.service_package or root/"frontier-monster-runtime/dist/1.4.2",args.mods_root))
        except (OSError, ValueError, KeyError, TypeError, BadZipFile, struct.error) as exc:
            results.append(dict(profile="shared-services",status="ERROR",error=str(exc)))
    if args.json:
        print(json.dumps(results, ensure_ascii=False, indent=2))
    else:
        for item in results:
            if "consumers" in item:
                if args.runtime_log and "runtime_evidence" in item:print(item["runtime_evidence"])
                print(item["profile"],item["status"],"候选",len(item["consumers"]),
                      "装机",item["installed"],"差异",item["differences"],"待核",item["pending"])
                continue
            print(item["profile"], item["status"], item.get("counts", item.get("error")))
            if "error" in item:
                continue
            print(item["scope"], "对照", item["compared"], "装机", item["installed"])
            fx = item["fx"]
            if isinstance(fx, dict):
                print("FX", fx["package"], "组合", fx["variants"], "父路线", fx["parents"], "当前构建", fx["current_build"])
                if fx["inventory"] is not None:
                    print("源码条件片段", len(fx["inventory"]), "与旧清单不同的组合", fx["stale_variants"])
                if fx.get("selector"):
                    gaps = fx["selector"]["discrepancies"]
                    print("差异组合", len(gaps), "权重路径可达候选", [k for k,v in gaps.items() if v["macros"]][:12])
                for route, info in fx["events"].items():
                    print(route, "正例", info["positive"], "反例", info["negative"], "差异", info["mismatches"])
            else:
                print("FX", fx)
            if "assets" in item:
                assets = item["assets"]
                print("PEL", len(assets["banks"]), "层", assets["layers"], "未解析引用",
                      len(assets["unresolved"]), "动作采样数", assets.get("motion_lengths", {}))
            if "base_hp_comparison" in item:
                print("基准与交付基础 HP", item["base_hp_comparison"])
            if "delivery_rows" in item:
                print("交付 HDE 差异行", [v["index"] for v in item["delivery_rows"]][:20])
            if "delivery" in item:
                delivery = item["delivery"]
                if isinstance(delivery,dict):
                    print("清单",delivery["manifest_files"],"装机",delivery.get("installed"),
                          "血量",delivery.get("quest_hp",delivery.get("health")),
                          "依赖",delivery["providers"],"地图变化",delivery.get("map_changes",{}))
                else:
                    print("交付",delivery)
            print("差异", len(item["differences"]), "待核", item["pending"])
            for diff in item["differences"][:8]:
                print(str(diff)[:260])
    statuses = {r["status"] for r in results}
    return 2 if "ERROR" in statuses else 1 if "DIFF" in statuses else 3 if statuses & {"FX_INCOMPLETE", "DELIVERY_INCOMPLETE"} else 0


if __name__ == "__main__":
    raise SystemExit(main())
