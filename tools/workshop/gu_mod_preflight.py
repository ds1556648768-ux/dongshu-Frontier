"""Preflight complete GU data packages; does not install or merge ARC files."""
from __future__ import annotations

import argparse
from collections import defaultdict
import json
from pathlib import Path
import struct
import zlib

from gu_client_catalog import Catalog, arcent, h, unpack
from gu_mod_export import PAYLOAD, _hash, _members, _reparse


def _incoming(root):
    direct = root / PAYLOAD
    mods = root / "mods"
    found = []
    if _reparse(root):
        raise ValueError("不允许检查符号链接包目录")
    if direct.is_dir():
        if _reparse(direct.parent):
            raise ValueError("romfs 是链接目录：" + root.name)
        if mods.is_dir():
            raise ValueError("发现两种包结构，无法确定导出根：" + root.name)
        return [(root.name, direct)]
    if mods.is_dir():
        if _reparse(mods):
            raise ValueError("mods 是链接目录：" + root.name)
        for m in sorted(mods.iterdir(), key=lambda p: p.name.casefold()):
            if m.is_dir() and (m / PAYLOAD).is_dir():
                if _reparse(m) or _reparse(m / PAYLOAD.parent):
                    raise ValueError("不允许检查链接模组：" + m.name)
                found.append((root.name + "/mods/" + m.name, m / PAYLOAD))
    if not found:
        raise ValueError("缺少已导出的 romfs/nativeNX 或 mods 文件夹：" + root.name)
    return found


def _member_deltas(common, candidate):
    if list(common) != list(candidate):
        return None
    return {key for key in common if h(unpack(common[key])) != h(unpack(candidate[key]))}


def preflight_packages(catalog, packages):
    """Flag competing physical files even if their content IDs or ARC changes differ."""
    roots = [Path(path).expanduser().resolve() for path in packages]
    if len(roots) < 2 or len(roots) != len(set(roots)):
        raise ValueError("需要选中至少两个不同的导出目录")
    inventory = defaultdict(list)
    for pkg_idx, root in enumerate(roots):
        for name, folder in _incoming(root):
            for rel, path in _members(folder):
                inventory[rel.casefold()].append((pkg_idx, name, rel, path))
    base = catalog.client / "data" / PAYLOAD
    result = []
    for relkey, entries in sorted(inventory.items()):
        if len(entries) < 2:
            continue
        row = {
            "path": entries[0][2],
            "kind": "same-native-path",
            "reason": "同一路径不能并列加载；不要依赖模组顺序或编号检查替代此检查。",
            "packages": [{"index": i+1, "name": name, "sha256": _hash(p)}
                         for i, name, _, p in entries],
        }
        if entries[0][3].suffix.lower() == ".arc":
            row["kind"] = "same-arc-path"
            source = catalog.files.get(row["path"], base / row["path"])
            if source.is_file():
                try:
                    base_bytes = source.read_bytes()
                    common = arcent(base_bytes)
                    delta = [_member_deltas(common, arcent(p.read_bytes()))
                             for _, _, _, p in entries]
                    if None in delta:
                        row["kind"] = "arc-member-order-or-set-changed"
                    else:
                        repeated = defaultdict(int)
                        for changed in delta:
                            for k in changed:
                                repeated[k] += 1
                        # An empty delta can still overwrite every changed member of another package.
                        row["kind"] = ("same-arc-member" if any(n > 1 for n in repeated.values())
                                       else "same-arc-path-disjoint-members")
                        row["overlapping_members"] = [
                            {"path": k[0], "type": f"{k[1]:08x}"} for k, n in sorted(repeated.items())
                            if n > 1
                        ]
                        for package, changed in zip(row["packages"], delta):
                            package["different_members_vs_checked_base"] = [
                                {"path": k[0], "type": f"{k[1]:08x}"} for k in sorted(changed)
                            ]
                    row["checked_base_sha256"] = h(base_bytes)
                except (OSError, ValueError, RuntimeError, struct.error, zlib.error):
                    # Physical path collision is independently proven; do not assert member equivalence.
                    row["member_analysis_unavailable"] = True
        result.append(row)
    return {"safe_to_coinstall_by_path": not result,
            "physical_path_conflicts": result,
            "scope": "仅检查多个候选包间的确切资源路径冲突；不替代引擎或编号验收。未安装、未合包。"}


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--client", required=True)
    ap.add_argument("packages", nargs="+")
    args = ap.parse_args()
    report = preflight_packages(Catalog(args.client), args.packages)
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if report["safe_to_coinstall_by_path"] else 2


if __name__ == "__main__":
    raise SystemExit(main())


