import argparse
import os
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parent
gu = root.parents[1]
sys.path.insert(0, str(gu.parent / "MHF cn" / "equipment_workshop"))
import tool_activity

parser = argparse.ArgumentParser(description="Convert physical Frontier rooms to unassigned GU archives")
parser.add_argument("rooms", type=int, nargs="+")
args = parser.parse_args()
exe = gu / "toolchain/build-stage/release/gu-stage-port.exe"
baseline = gu / "elzelion/extreme-R32/stage-staging/integration-current/source-room-assets"
failed = []
with tool_activity.job("stage.py", "GU stage conversion", total=len(args.rooms),
                       caller=os.environ.get("WORKSHOP_CALLER", "Codex")):
    for i, room in enumerate(args.rooms):
        cmd = [exe, str(room)]
        if room == 129:
            cmd.append(baseline)
        if subprocess.run(cmd).returncode:
            failed.append(room)
            if room == 129:
                break
        tool_activity.progress(i + 1)
    if failed:
        raise SystemExit(f"Failed rooms: {failed}")
