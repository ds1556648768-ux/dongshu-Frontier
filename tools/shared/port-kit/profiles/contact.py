from common import ROOT
import shutil


def attach(c, out, src, replace):
    # The isolated builder relocates the crate. Keep the same API and provider.
    lib = src/"lib.rs"
    text = lib.read_text(encoding="utf8")
    for name in ("contact_api", "contact"):
        shutil.copy2(ROOT/(name+".rs"),src/(name+".rs"))
        text = replace(text, '#[path="../../GU共享开发包/port-kit/'+name+'.rs"] ', "")
    lib.write_text(text,encoding="utf8")
