"""Export tracked source to a NEW workspace, never into a live installation."""
import argparse
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MAP = {
    "sdk": "GU/dongshu-Frontier-SDK",
    "runtime/monster": "GU/frontier-monster-runtime",
    "runtime/hunter": "GU/frontier-hunter-runtime",
    "runtime/skills": "GU/frontier-skills",
    "runtime/combat-events": "GU/frontier-combat-events",
    "tools/shared": "GU/GU共享开发包",
    "tools/workshop": "GU/equipment_workshop",
    "docs": "GU/GU共享开发包",
}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New parent folder for GU and MHF cn")
    args = parser.parse_args()
    out = args.output.resolve()
    if out.exists() or out.is_relative_to(ROOT):
        parser.error("Choose a new directory outside the clone")
    names = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT).decode("utf-8").split("\0")
    jobs = {out / name: ROOT / name for name in ("LICENSE", "THIRD_PARTY_NOTICES.md")}
    for path in filter(None,names):
        for prefix, target in MAP.items():
            if not path.startswith(prefix + "/"):
                continue
            source = ROOT / path
            dest = out / target / path[len(prefix)+1:]
            if dest in jobs or not source.is_file() or source.is_symlink():
                parser.error("Invalid or conflicting source: " + path)
            jobs[dest] = source
    for name in ("tool_activity.py","tool_activity_windows.py"):
        jobs[out / "MHF cn/equipment_workshop" / name] = ROOT / "tools/workshop" / name
    out.mkdir(parents=True,exist_ok=False)
    for dest, source in jobs.items():
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source,dest)
    print(f"Exported {len(jobs)} source files to {out}. External dependencies are separate.")

if __name__ == "__main__":
    main()
