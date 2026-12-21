"""Read GU workspace, release manifests and installed files without changing them."""
import hashlib
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODS = ROOT / "MHGU-1.4-Test/Windows-MHGURecomp/mods"


def digest(path):
    if not path.is_file():
        return None
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def compare(local, installed, label):
    expected = digest(local)
    actual = digest(installed)
    if not expected:
        result = "缺构建文件"
    elif not actual:
        result = "缺装机文件"
    elif expected == actual:
        result = "一致"
    else:
        result = "不同"
    print(f"{label}  {result}  构建 {(expected or '-')[:12]}  装机 {(actual or '-')[:12]}")


def latest_manifest(project):
    versions = []
    for path in (project / "dist").glob("*/manifest.json"):
        tag = path.parent.name
        if match := re.fullmatch(r"[RrVv]([0-9]+)(?:[-_].+)?", tag):
            versions.append((int(match[1]), path))
    if not versions:
        print(project.name, "没有数字版本清单")
        return
    _, manifest = max(versions)
    print("最高编号候选增量", manifest.relative_to(ROOT))
    rows = json.loads(manifest.read_text(encoding="utf-8-sig"))
    if not isinstance(rows, list):
        print("清单格式已变，请读原件")
        return
    matched = 0
    for row in rows:
        if not isinstance(row, dict) or not row.get("path") or "after" not in row:
            print("未识别的清单条目")
            continue
        path = (MODS / row["path"]).resolve()
        if not path.is_relative_to(MODS.resolve()):
            print("路径超出 mods，跳过", row["path"])
            continue
        if digest(path) == row["after"]:
            matched += 1
        else:
            print("与此增量不同", row["path"])
    print(f"现装符合此候选增量 {matched}/{len(rows)}，此前版本的其他文件另查")


def main():
    import argparse
    import gu_flow
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--deliver", nargs="+", metavar="PROJECT")
    mode.add_argument("--project", nargs="+", metavar="PROJECT")
    mode.add_argument("--inventory", action="store_true", help="仅在需要时另查装机文件")
    parser.add_argument("--activity", default="", help="单个工程本轮实际改动和下一步")
    parser.add_argument("--goal", default="", help="本轮用户目标，优先于日志")
    parser.add_argument("--tick", action="store_true", help="定时自查，比较最近一次记录和源码变动")
    parser.add_argument("--build-chain", action="store_true", help="核对行为工具调用和正式构建消费证据")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    if not args.inventory:
        raise SystemExit(gu_flow.run(args.deliver or args.project, delivery=bool(args.deliver),
                                    as_json=args.json, goal=args.goal, activity=args.activity, tick=args.tick,
                                    build_chain=args.build_chain))
    print("独立文件对比，差异不代表开发偏离。")
    print("共享根目录", ROOT)
    if not MODS.is_dir():
        raise SystemExit("此处无法读取 GU 装机，请确认本地任务连接及工作目录")
    print("SDK SHA-256", digest(MODS / "0-mhgu-sdk/romfs/nativeNX/plugins/mhgu-sdk.nro"))
    project = ROOT / "sunbreak-hh"
    latest_manifest(project)
    for source, name, mod in [
        ("plugins/sunbreak-hh", "sunbreak_hh", "sunbreak-hh"),
        ("shared/plugins/sunbreak-ls", "sunbreak_ls", "sunbreak-ls"),
        ("shared/plugins/gu-scroll-manager-r3", "gu_scroll_manager", "sunbreak-ls"),
        ("shared/content", "dongshu_wiredash", "wiredash"),
    ]:
        file = name + ".nro"
        compare(project / source / file, MODS / ("9-dongshu-" + mod) / "romfs/nativeNX/plugins" / file, file)
    monster = ROOT / "unknown-23605"
    tag = "15-unknown-23605"
    compare(monster / "dist" / tag / "romfs/nativeNX/plugins/unknown_23605.nro", MODS / tag / "romfs/nativeNX/plugins/unknown_23605.nro", "黑雌火交付包 NRO")
    compare(monster / "dist" / tag / "romfs/nativeNX/arc/enemy/em112_00.arc", MODS / tag / "romfs/nativeNX/arc/enemy/em112_00.arc", "黑雌火交付包 ARC")
    for project in sorted(ROOT.iterdir()):
        if project.is_dir() and (project / "当前进度.md").is_file():
            print("续接", project.name + "/当前进度.md")
    print("以上只比较磁盘文件。源码改动、在做事项与手测结论读对应项目记录。")


if __name__ == "__main__":
    main()
