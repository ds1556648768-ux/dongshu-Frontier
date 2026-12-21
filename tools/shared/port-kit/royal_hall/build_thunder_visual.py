from pathlib import Path
import sys,struct
sys.path.insert(0,"F:/GU/ice-fatalis")
import assemble_cabinet_preview as base
from frontier_quest import archive, members
here=Path(__file__).resolve().parent
installed=base.MODS/'17-ice-fatalis-ordinary/romfs/nativeNX'
template=installed/'arc/stage/m89d/a00.arc'
source=Path("F:/GU/thunder-ice-fatalis/build/stage-visual/st414-visual-fragment.arc")
rows=base.rows(source)
assert [k for n,k,v in rows]==[0x241f5deb]*28+[0x2749c8a8,0x58a15856]
oldstem=r'stage\m94d\m94a00d\m94a00d'
newstem=r'stage\m89d\m89a00d\m89a00d'
assert all(n.startswith(oldstem) for n,k,v in rows)
converted=[]
for n,k,v in rows:
    if k==0x2749c8a8:
        assert v[:4]==b'MRL\0'
        count=struct.unpack_from('<I',v,12)[0]
        start=struct.unpack_from('<I',v,20)[0]
        assert count==28
        v=bytearray(v)
        for i in range(count):
            offset=start+i*76+12
            field=bytes(v[offset:offset+64])
            name=field.split(b'\0',1)[0].decode('ascii')
            assert name==rows[i][0]
            new=(newstem+name[len(oldstem):]).encode('ascii')
            assert len(new)<64
            v[offset:offset+64]=new.ljust(64,b'\0')
        v=bytes(v)
    converted.append((newstem+n[len(oldstem):],k,v))
root_sdl=(r'stage\m89d\m89a00d\sdl\m89a00d-f',0x4c0db839)
main=(newstem,0x2749c8a8)
original=base.rows(template)
assert any((n,k)==main for n,k,v in original)
keep={(n,k):v for n,k,v in original if (n,k)==root_sdl or n.startswith('sound\\')}
assert root_sdl in keep
def patch(n,k,read):
    if (n,k)==main: return converted
    if (n,k) not in keep: return []
    return None
payload=archive(template,patch)
actual=[(n,k,read()) for n,k,_,_,read in members(payload)]
assert {(n,k):v for n,k,v in actual}==keep|{(n,k):v for n,k,v in converted}
out=here/'thunder-visual';out.mkdir(exist_ok=True)
(out/'m89-area0-st414-visual-unbound.arctpl').write_bytes(payload)
print('st414 visual',len(actual),'members',base.sha(out/'m89-area0-st414-visual-unbound.arctpl'))

