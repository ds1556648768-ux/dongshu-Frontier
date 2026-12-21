"""Build GU workshop data mods without changing the game or its saves."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import tempfile
from collections import defaultdict
from pathlib import Path
from stat import FILE_ATTRIBUTE_REPARSE_POINT

from gu_client_catalog import Catalog, REM, arcent, unpack

VERSION = 1
PAYLOAD = Path("romfs/nativeNX")
NATIVE_DATA_SUFFIXES = frozenset("""
    arc asd acrd bin col dcd deco efl ext gmd itm lmt mdl mod mrl nbn nsd nsm
    ogg pac pel qdl qpl rem sfx skd skt snd snp srt sup tex wav wcd wpd
""".split())
PROTECTED = frozenset({"mods", "save", "saves", "savedata", "backup", "backups",
                       "romfs", "nativeNX".casefold(), "exefs", "engine_modules"})
UNSAFE = frozenset({".exe", ".dll", ".sys", ".bat", ".cmd", ".msi", ".ps1", ".py",
                    ".nsp", ".xci", ".nca", ".elf", ".ini", ".lnk", ".zip", ".rar"})


def _hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def _reparse(path):
    return path.is_symlink() or bool(getattr(path.lstat(), "st_file_attributes", 0)
                                    & FILE_ATTRIBUTE_REPARSE_POINT)


def _native_payload(rel, source=None):
    p = Path(rel)
    s = p.suffix.casefold()
    if p.parts[0].casefold() in PROTECTED or s in UNSAFE:
        return False
    if s == ".hts":
        if source is None or not rel.casefold().startswith("player/hit/"):
            return False
        # GU native hit-shape directory (8-byte entries, 48-byte shapes).
        b = source.read_bytes()
        if len(b) < 16 or b[:8] != b"HTS\0\x15\x10\x13\x20":
            return False
        groups = struct.unpack_from("<I", b, 8)[0]
        at = 16 + groups * 8
        if not 1 <= groups or at > len(b):
            return False
        for i in range(groups):
            count, offset = struct.unpack_from("<II", b, 16 + 8 * i)
            if offset != at:
                return False
            at += 48 * count
            if at > len(b):
                return False
        return at == len(b)
    return s[1:] in NATIVE_DATA_SUFFIXES or bool(re.fullmatch(r"\.w\d+[dm]", s)) or (
        s == ".json" and len(p.parts) >= 3 and p.parts[0].casefold() == "table")


def _inside(path, root):
    return path.resolve().is_relative_to(root.resolve())


def _members(root):
    """Refuse links/reparse points, including Windows directory junctions."""
    if not root.is_dir():
        return
    if _reparse(root):
        raise ValueError(f"不能从符号链接或连接点导出：{root.name}")
    for here, ds, fs in os.walk(root, followlinks=False):
        folder = Path(here)
        ds.sort(key=str.casefold)
        fs.sort(key=str.casefold)
        for name in (*ds, *fs):
            node = folder / name
            if _reparse(node) or not _inside(node, root):
                raise ValueError(f"模组包含链接或越界资源：{node.relative_to(root)}")
        for name in fs:
            node = folder / name
            if not node.is_file():
                raise ValueError(f"模组资源不是普通文件：{node.relative_to(root)}")
            yield node.relative_to(root).as_posix(), node


def _inventory(client):
    """Do not infer which of two same-path resources wins in the game."""
    mods = client / "mods"
    paths = defaultdict(list)
    if not mods.is_dir():
        return {}
    if _reparse(mods):
        raise ValueError("已安装模组目录是连接点，无法作为全量导出来源")
    for mod in sorted(mods.iterdir(), key=lambda x: x.name.casefold()):
        if not mod.is_dir():
            continue
        if _reparse(mod):
            raise ValueError(f"模组目录是连接点：{mod.name}")
        romfs = mod / "romfs"
        if not romfs.is_dir():
            if list(mod.iterdir()):
                raise ValueError(f"{mod.name} 没有支持的 romfs 模组结构")
            continue
        if _reparse(romfs):
            raise ValueError(f"模组 romfs 是连接点：{mod.name}")
        for rel, src in _members(mod / PAYLOAD):
            paths[rel.casefold()].append((mod.name, rel, src))
        other_roots = [entry.name for entry in romfs.iterdir()
                       if entry.name.casefold() != "nativenx"]
        if other_roots or (mod / "exefs").exists():
            raise ValueError(f"{mod.name} 含不支持的 romfs 外层或 exefs 资源，无法完整合包")
    from gu_workshop_staging import eligible_owned_pairs
    for key,selected in eligible_owned_pairs(client,paths).items():paths[key]=[selected]
    return paths


def _select(edits, selection):
    if selection is None:
        raise ValueError("增量导出需明确勾选草稿字段；不默认选择全部")
    result = defaultdict(dict)
    for key, field in selection:
        if key not in edits or field not in edits[key]:
            raise ValueError(f"选中的草稿已不存在：{key}／{field}")
        result[key][field] = edits[key][field]
    if not result:
        raise ValueError("没有勾选要导出的草稿")
    return dict(result)


def _make_payload(dest, source, digest):
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, dest)
    if _hash(dest) != digest:
        raise ValueError("导出复制校验失败，请重新扫描后重试")


def _game_path(catalog, out):
    reserved = any(p.name.casefold() in PROTECTED for p in (out, *out.parents))
    launcher_parent = (catalog.client.parent
                       if catalog.client.name.casefold() == "windows-mhgurecomp"
                       else catalog.client)
    return reserved or out.is_relative_to(launcher_parent)


def _reward_material_dependencies(catalog, staged):
    """Find custom item registrations referenced by complete emitted quest ARCs."""
    by_registration = {}
    for _, (rel, source, _, _) in staged.items():
        if not re.fullmatch(r"loc/arc/quest/q\d+\.arc", rel, re.I):
            continue
        for key, value in arcent(source.read_bytes()).items():
            if key[1] != REM:
                continue
            b = unpack(value)
            if len(b) != 184 or b[:8] != struct.pack("<fI", 1., 1):
                continue
            count = b[9]
            if not 1 <= count <= 39 or struct.unpack_from("<I", b, 24+4*count)[0] != 0xff000000:
                continue
            for i in range(count):
                ident, qty, _ = struct.unpack_from("<HBB", b, 24+4*i)
                item = catalog.rows.get(f"item:{ident}") if ident and qty else None
                manifest = item.data.get("manifest") if item is not None else None
                if manifest:
                    row = by_registration.setdefault(manifest, {"items": set(), "quests": set()})
                    row["items"].add(ident)
                    row["quests"].add(rel)
    return by_registration


def export_mod(catalog, edits, out, *, mode, selection=None):
    """Export a new nativeNX data-mod folder. Never install or replace existing files.

    Full = installed native data overlays (byte differences vs data/romfs) + all drafts.
    Increment = checked fields only, on exactly the source file read by the workshop.
    Plugin code is NOT copied; any required runtime is listed separately.
    """
    if mode not in {"full", "incremental"}:
        raise ValueError("未知导出模式")
    if mode == "full" and selection is not None:
        raise ValueError("全量导出不使用增量勾选")
    out = Path(out).expanduser().resolve()
    if not out.parent.is_dir() or out.exists() or _game_path(catalog, out):
        raise ValueError("请选择客户端及存档以外、尚不存在的导出目录")
    base = catalog.client / "data" / PAYLOAD
    if not base.is_dir() or any(_reparse(p) for p in (base, base.parent, base.parent.parent)):
        raise ValueError("找不到可用的原版 data/romfs/nativeNX 基线")
    selected = edits if mode == "full" else _select(edits, selection)
    actual = {k: {field: val for field, val in fields.items() if
                  field not in catalog.details(k).data or
                  catalog.details(k).data[field] != val}
              for k, fields in selected.items()}
    actual = {key: fields for key, fields in actual.items() if fields}
    if mode == "incremental" and not actual:
        raise ValueError("勾选的字段没有实际修改")
    inventory = _inventory(catalog.client)
    collisions = {k: v for k, v in inventory.items() if len(v) > 1}
    if mode == "full" and collisions:
        summary = "\n".join(f"{k}：{'、'.join(s[0] for s in files)}"
                             for k, files in sorted(collisions.items()))
        raise ValueError("多个模组含相同资源，先消除冲突再全量导出：\n" + summary)
    if mode == "full":
        duplicates = [issue for issue in catalog.issues if any(
            phrase in issue for phrase in ("重复定义", "重复的任务注册", "多个模组供应"))]
        if duplicates:
            raise ValueError("客户端有重复内容编号或路径，不能全量合包：\n" +
                             "\n".join(duplicates))
    report = {"format": VERSION, "mode": mode, "not_installed": True,
              "basis": "client:data/romfs/nativeNX",
              "basis_scope": "使用客户端分离的原版目录；不将原版文件树整包或假定第三方改写是原版。",
              "edits": actual, "files": {}, "runtime_not_packaged": {},
              "required_item_registrations": {}, "missing_runtime_dependencies": [],
              "must_replace_existing_paths": {}, "same_bytes_as_pristine": [],
              "single_payload_only": True}
    with tempfile.TemporaryDirectory(prefix=".gu-export-", dir=out.parent) as td:
        work = Path(td)
        stage, draft = work / "payload", work / "draft"
        report_draft = catalog.export(actual, draft) if actual else {"files": {}}
        staged = {}
        checks = {}
        if mode == "full":
            for entries in inventory.values():
                mod, rel, source = entries[0]
                digest = _hash(source)
                checks[source] = digest
                if rel.casefold().startswith("plugins/") and source.suffix.casefold() == ".nro":
                    report["runtime_not_packaged"][rel] = {"sha256": digest, "provider": mod}
                elif not _native_payload(rel, source):
                    raise ValueError(f"不能安全地纳入全量数据包的文件：{mod}/{rel}")
                else:
                    staged[rel.casefold()] = (rel, source, mod, digest)
        for rel, entry in report_draft["files"].items():
            collision = collisions.get(rel.casefold())
            if collision:
                raise ValueError("修改文件存在多个模组来源，未猜测加载顺序：" + rel)
            if not _native_payload(rel, draft / PAYLOAD / rel):
                raise ValueError("不支持导出该资源：" + rel)
            staged[rel.casefold()] = (rel, draft / PAYLOAD / rel, entry["base"],
                                     entry["output_sha256"])
            source = catalog.files[rel]
            checks[source] = entry["base_sha256"]
            if mode == "incremental" and inventory.get(rel.casefold()):
                # Side-by-side duplicate paths are not load-order-independent.
                provider, _, installed = inventory[rel.casefold()][0]
                if installed.resolve() != source.resolve():
                    raise ValueError("模组来源已改变，请重新扫描：" + rel)
                report["must_replace_existing_paths"][rel] = {
                    "provider": provider, "required_sha256": entry["base_sha256"]}
        if mode == "incremental":
            affected = {entry[2] for entry in staged.values() if entry[2] != "原版"}
            custom_registration = any(rel.casefold().startswith("table/") and
                                      rel.casefold().endswith(".json")
                                      for rel, *_ in staged.values())
            registered = _reward_material_dependencies(catalog, staged)
            for manifest, refs in sorted(registered.items()):
                slot = staged.get(manifest.casefold())
                found = inventory.get(manifest.casefold(), [])
                if len(found) != 1 or catalog.files[manifest].resolve() != found[0][2].resolve():
                    raise ValueError("任务报酬的自定义道具注册来源已改变或重复：" + manifest)
                provider, _, origin = found[0]
                digest = _hash(origin)
                checks[origin] = digest
                report["required_item_registrations"][manifest] = {
                    "provider": provider, "included": slot is not None,
                    "sha256": slot[3] if slot is not None else digest,
                    "items": sorted(refs["items"]), "quests": sorted(refs["quests"]),
                }
                affected.add(provider)
            needs_sdk = custom_registration or bool(registered)
            has_sdk = False
            for entries in inventory.values():
                for mod, rel, source in entries:
                    if rel.casefold().startswith("plugins/") and source.suffix.casefold() == ".nro" and (
                        mod in affected or (needs_sdk and source.name.lower() == "mhgu-sdk.nro")
                    ):
                        if len(entries) != 1:
                            raise ValueError("所需运行时存在重复来源：" + rel)
                        digest = _hash(source)
                        checks[source] = digest
                        report["runtime_not_packaged"][rel] = {"sha256": digest, "provider": mod}
                        has_sdk |= source.name.casefold() == "mhgu-sdk.nro"
            if needs_sdk and not has_sdk:
                report["missing_runtime_dependencies"].append("plugins/mhgu-sdk.nro")
        for _, (rel, source, provider, digest) in sorted(staged.items()):
            reference = base / rel
            if reference.is_file() and (not _inside(reference, base) or _reparse(reference)):
                raise ValueError("原版目录中有链接资源：" + rel)
            clean_hash = _hash(reference) if reference.is_file() else None
            if clean_hash is not None:
                checks[reference] = clean_hash
            if mode == "full" and digest == clean_hash:
                report["same_bytes_as_pristine"].append(rel)
                continue
            _make_payload(stage / PAYLOAD / rel, source, digest)
            report["files"][rel] = {"sha256": digest, "pristine_sha256": clean_hash,
                                    "provider": provider}
        if not report["files"]:
            raise ValueError("相对于原版没有可导出的数据文件")
        for path, old in checks.items():
            if not path.is_file() or _hash(path) != old:
                raise ValueError("导出期间原始文件发生变化，请重新扫描：" + path.name)
        if mode == "full":
            now = _inventory(catalog.client)
            if dict(now) != dict(inventory):
                raise ValueError("导出期间已安装模组列表改变，请重新扫描")
        if mode == "full" and report["runtime_not_packaged"]:
            report["install_scope"] = "整包合并的数据层；仅与所列独立运行时插件搭配，不能与含相同数据路径的原模组同时加载。"
        elif mode == "incremental" and report["must_replace_existing_paths"]:
            report["install_scope"] = "含既有模组内的资源；这些文件只能合并至对应底包，不能与同路径原模组并列安装。"
        else:
            report["install_scope"] = "导出的数据覆盖路径；不要和同路径模组并列安装。"
        if report["required_item_registrations"]:
            report["install_scope"] += " 任务报酬引用自定义道具；请按报告保留登记提供包及运行时。"
        if report["missing_runtime_dependencies"]:
            report["install_scope"] += " 缺少所列运行时，未达到可测试条件。"
        manifest = (
            "GU 工坊导出说明\n\n"
            f"{report['install_scope']}\n"
            "未安装或修改当前客户端、存档。导出文件及依赖校验见 gu-mod-export.json。\n"
        )
        (stage / "README-导出.txt").write_text(manifest, encoding="utf-8")
        (stage / "gu-mod-export.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        if out.exists():
            raise FileExistsError(str(out))
        stage.rename(out)
    return report


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("mode", choices=("full", "incremental"))
    ap.add_argument("--client", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--edits", type=Path)
    ap.add_argument("--select", type=Path, help="JSON pairs [catalogue key, field], incremental only")
    args = ap.parse_args()
    edits = json.loads(args.edits.read_text(encoding="utf-8-sig")) if args.edits else {}
    chosen = json.loads(args.select.read_text(encoding="utf-8-sig")) if args.select else None
    report = export_mod(Catalog(args.client), edits, args.out, mode=args.mode, selection=chosen)
    print(json.dumps({"mode": report["mode"], "files": len(report["files"]),
                      "external_runtime_plugins": len(report["runtime_not_packaged"]),
                      "out": str(args.out)}, ensure_ascii=False))


if __name__ == "__main__":
    main()



