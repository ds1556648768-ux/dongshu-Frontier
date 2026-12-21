"""Isolate the current FHL1 crystal consumer from the historic compatibility copy."""
from pathlib import Path
from shutil import copy2,copytree
import sys
root=Path(__file__).resolve().parent
source=Path(sys.argv[1]).resolve()
dest=root/'clock-host'/'plugin'
for part in ['src','.cargo','link']:
    copytree(source/part,dest/part,dirs_exist_ok=True)
for f in ['Cargo.toml','Cargo.lock','build.rs','armv7a-none-eabi.json']:
    copy2(source/f,dest/f)
def replace(path,old,new):
    s=path.read_text(encoding='utf-8-sig')
    if s.count(old)!=1:raise ValueError(f'check consumer seam {path}: {old}')
    path.write_text(s.replace(old,new),encoding='utf8')
lib=dest/'src/lib.rs'
replace(lib,'../../../frontier-hunter-runtime/api.rs','../../../api.rs')
replace(lib,'../../release/em114_15.bindings.rs',(source.parent/'release/em114_15.bindings.rs').as_posix())
replace(lib,'../../release/routes.rs',(source.parent/'release/routes.rs').as_posix())
owner=dest/'src/mi_status.rs'
replace(owner,'if let Some((id, _)) = current { crystal::update(id, &CRYSTAL); }',
    'if let Some((id, _)) = current { bind_step(id); }')
with owner.open('a',encoding='utf8') as out:
    out.write('\n'+(root/'crystal_clock.rs').read_text(encoding='utf8'))
# Align priority only when the owner confirms both native outcomes are eligible.
replace(dest/'src/crystal.rs','(true, true) if matches!(o.tie_action, ESCAPE | TIMEOUT) => o.tie_action,',
    '(true, true) if o.tie_action == ESCAPE => ESCAPE,')
