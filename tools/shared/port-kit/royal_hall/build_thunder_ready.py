"""Build thunder hall from the complete ordinary-ready two-area map."""
from pathlib import Path
import sys,struct,shutil
here=Path(__file__).resolve().parent
sys.path.insert(0,"F:/GU/ice-fatalis")
import assemble_cabinet_preview as base
from frontier_quest import archive,members
from frozen_stage import floor_height
out=here/'thunder-ready'
ordinary=here/'ordinary-ready'
common=ordinary/'loc/arc/stage/map_com/m89.arc'
visual=here/'thunder-visual/m89-area0-st414-visual-unbound.arctpl'
native=Path("F:/GU/thunder-ice-fatalis/build/stage-entry-r36/native/slot-1-st414")
r40=Path("F:/GU/thunder-ice-fatalis/build/stage-integration-r40/template/mZZ.common-data.arctpl")
def rows(data):
    return {(n,k):read() for n,k,_,_,read in members(data)}
old=rows(common.read_bytes())
s0=(r'stage\m89d\m89a00d\m89a00d-info',0x065375d5)
s1=(r'stage\m89d\m89a01d\m89a01d-info',0x065375d5)
info=(r'stage\m89d\m89d',0x6ff78212)
floor=(r'stage\m89d\m89a00d\collision\m89a00d-a-g00',0x51fc779f)
wall=(r'stage\m89d\m89a00d\collision\m89a00d-a-w00',0x51fc779f)
sis=old[s0]
assert struct.unpack_from('<I',sis,24)[0]==0
assert struct.unpack_from('<I',sis,28)[0]==1
assert struct.unpack_from('<BB',sis,48)==(0,1)
assert struct.unpack_from('<3h',old[info],20)==(4884,0,15866)
physical=next(v for (n,k),v in rows(r40.read_bytes()).items()
              if n.endswith('mZZa01d-a-w00') and k==0x51fc779f)
assert physical==(native/'wall.sbc').read_bytes()
assert old[floor[0]+'-shell',floor[1]]==(native/'ground.sbc').read_bytes()
assert floor_height(old[floor],5200,15866)==0
assert floor_height(old[floor],4884,15866)==0
assert floor_height(old[floor],7334,15987)==0
assert struct.unpack_from('<3f',old[s1],40)==(7442.,0.,16006.)
changes={wall:physical}
payload=archive(common,lambda n,k,read:(n,changes[n,k]) if (n,k) in changes else None)
assert rows(payload)==old|changes
dest=out/'map_com/m89.arc'
dest.parent.mkdir(parents=True,exist_ok=True)
dest.write_bytes(payload)
shutil.copyfile(visual,out/'a00.arc')
assert rows(dest.read_bytes())==old|changes
print('Thunder m89 verified:',len(old),'members; native physical wall, shared shell/camera, SIS and info unchanged')
