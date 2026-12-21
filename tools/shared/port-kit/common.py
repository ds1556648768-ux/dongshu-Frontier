import json, os, sys, struct
from pathlib import Path
ROOT = Path(__file__).resolve().parent
GU = ROOT.parents[1]
NATIVE = Path(os.environ['MHGU_ROMFS'])/'nativeNX'
MODS = NATIVE.parents[2]/'mods'
sys.path[:0] = [str(ROOT.parent), str(GU/'mhgu-mods/tools'), str(GU.parent/'MHF cn/equipment_workshop')]
import tool_activity

def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))

def save(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding='utf8')
    check(read(path)==data, str(path))

def check(ok, message):
    if not ok:
        raise ValueError(message)

def run(build):
    profile = Path(sys.argv[1])
    out = ROOT/'out'/profile.stem
    out.mkdir(parents=True,exist_ok=True)
    with tool_activity.job(Path(sys.argv[0]).name, profile.stem, total=1):
        build(read(profile),out)
        tool_activity.progress(1)
