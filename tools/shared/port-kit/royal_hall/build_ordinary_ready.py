"""Build the ordinary royal hall from the locked m89 conversion and T7 base."""
from pathlib import Path
import struct,sys,json,hashlib
sys.path.insert(0,"F:/GU/ice-fatalis")
import assemble_cabinet_preview as base
from frontier_quest import archive,members
here=Path(__file__).resolve().parent
out=here/'ordinary-ready'
candidate=Path('F:/GU/MHGU-1.4-Test/Windows-MHGURecomp/mods/17-ice-fatalis-ordinary/romfs/nativeNX')
locked=Path('F:/GU/ice-fatalis/assembly/ordinary-original-entry/unassigned-room-input/locked-m89-integrated')
common=candidate/'loc/arc/stage/map_com/m89.arc'
visual=locked/'m89-area0-visual-locked.arctpl'
locked_common=locked/'m89-map-com-area0-locked.arctpl'
def rows(data):
    return {(n,k):read() for n,k,_,_,read in members(data)}
original=rows(common.read_bytes())
hall=rows(locked_common.read_bytes())
s0=(r'stage\m89d\m89a00d\m89a00d-info',0x065375d5)
s1=(r'stage\m89d\m89a01d\m89a01d-info',0x065375d5)
info=(r'stage\m89d\m89d',0x6ff78212)
assert len(original[s0])==196 and len(hall[s0])==40 and original[s1]==hall[s1]
at=28+28*struct.unpack_from('<I',original[s0],24)[0]
assert struct.unpack_from('<I',original[s0],at)==(1,)
move=bytearray(original[s0][at+4:at+32])
assert struct.unpack_from('<BB',move,16)==(0,1)
# Preserve the native movement record and destination; place it at the
# original st399 -> st398 gate. GU sub_50005C uses center Y +/- height/2.
# Source base Y=-64 plus half of 1545 gives center Y=708.5.
struct.pack_into('<3f',move,4,7334.,708.5,15987.)
struct.pack_into('<2f',move,20,1333.,1545.)
hall[s0]=hall[s0][:28]+struct.pack('<I',1)+move+bytes(8)
assert len(hall[s0])==68
# Keep the second area's existing info and replace only the first cart
# position with the verified hall default on the original ground.
area_info=bytearray(hall[info])
assert len(area_info)==48 and struct.unpack_from('<3h',area_info,20)==(-769,-146,-507)
struct.pack_into('<3h',area_info,20,4884,0,15866)
hall[info]=bytes(area_info)
changes={k:v for k,v in hall.items() if original.get(k)!=v}
assert all(k==info or k[0].startswith('stage\\m89d\\m89a00d\\') for k in changes)
payload=archive(common,lambda n,k,read:(n,changes[n,k]) if (n,k) in changes else None)
post=rows(payload)
assert post==original|changes and post[s1]==original[s1]
out.mkdir(parents=True,exist_ok=True)
a=out/'arc/stage/m89d/a00.arc'
c=out/'loc/arc/stage/map_com/m89.arc'
for dest,data in [(a,visual.read_bytes()),(c,payload)]:
    dest.parent.mkdir(parents=True,exist_ok=True)
    dest.write_bytes(data)
assert rows(c.read_bytes())==post
assert rows(a.read_bytes())==rows(visual.read_bytes())
from frozen_stage import floor_height
import math
ground=next(v for (n,k),v in post.items() if n.endswith('m89a00d-a-g00'))
for x,z in [(4883.6,15866.4),(4884,15866),(5200,15866)]:
    assert all(floor_height(ground,x+dx,z+dz)==0. for dx,dz in [(0,0),(100,0),(-100,0),(0,100),(0,-100)])
# Reuse the locked language wrappers after checking their actual T7 base.
atlas=json.loads((locked/'locked-readback.json').read_text(encoding='utf-8'))['overview']['languages']
scope=locked.parent
locale_base=json.loads((scope/'ordinary-map72-m89-overview/static-overview-readback.json').read_text(encoding='utf-8'))['locale_drafts']
locale_files=[]
for lang,entry in atlas.items():
    src=scope/entry['unmounted']
    rel=Path(entry['native_overlay_path'])
    assert hashlib.sha256((candidate/rel).read_bytes()).hexdigest()==locale_base[lang]['installed_donor_sha256']
    data=src.read_bytes()
    assert hashlib.sha256(data).hexdigest()==entry['sha256']
    dest=out/rel
    dest.parent.mkdir(parents=True,exist_ok=True)
    dest.write_bytes(data)
    locale_files.append(dest)
report={'base_common_sha256':hashlib.sha256(common.read_bytes()).hexdigest(),
        'area1_unchanged':True,'native_move_center':[7334,708.5,15987], 'source_move_base':[7334,-64,15987],
        'native_move_radius_height':[1333,1545], 'destination':1,
        'hall_spawn':[4883.6001,0,15866.4004], 'hall_cart':[4884,0,15866],
        'shop_position_previous_template':[-800,-150.7661,200],
        'shop_position_recommended':[5200,0,15866], 'shop_yaw_toward_spawn':49165, 'shop_floor_samples':5, 'locale_wrappers':len(locale_files),
        'files':{str(p.relative_to(out)).replace('\\','/'):hashlib.sha256(p.read_bytes()).hexdigest() for p in (a,c)},
        'changed_members':[n for n,k in changes]}
(out/'readback.json').write_text(json.dumps(report,indent=2,ensure_ascii=False)+'\n',encoding='utf8')
print(json.dumps(report,indent=2))




