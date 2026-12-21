"""Convert the verified st414 native ground/wall and default SIS to m89 names."""
from pathlib import Path
import sys,struct
sys.path.insert(0,"F:/GU/ice-fatalis")
import assemble_cabinet_preview as base
from frontier_quest import archive,members
here=Path(__file__).resolve().parent
src=Path("F:/GU/thunder-ice-fatalis/build/stage-entry-r36/native/slot-1-st414")
template=Path("F:/GU/ice-fatalis/assembly/ordinary-original-entry/unassigned-room-input/ordinary-st399-m89a00.common.unbound.arc")
ground=(src/'ground.sbc').read_bytes()
wall=(src/'wall.sbc').read_bytes()
sis=(src/'descriptor-default-only.sis').read_bytes()
assert ground[:4]==wall[:4]==b'SBC\xff' and sis[:8]==b'SIS\0\x06\0\0\0' and len(sis)==40
rows=base.rows(template)
changes={}
for n,k,v in rows:
    if k==0x065375d5: changes[n,k]=sis
    elif n.endswith('-g00'): changes[n,k]=ground
    elif n.endswith('-w00'): changes[n,k]=wall
assert len(changes)==3
def patch(n,k,read):
    return (n,changes[n,k]) if (n,k) in changes else []
data=archive(template,patch)
actual={(n,k):read() for n,k,_,_,read in members(data)}
assert actual==changes
out=here/'thunder-collision';out.mkdir(exist_ok=True)
(out/'m89-area0-st414-ground-wall-default.unbound.arctpl').write_bytes(data)
print('verified',len(actual),'records; shell and camera not supplied')
