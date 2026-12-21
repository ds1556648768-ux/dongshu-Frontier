"""HD mode 2 direct XYZ target. Resolve only the verified first matching row."""
from common import *
import math
sys.path.insert(0,str(GU/'elzelion'))
from read_extreme_macro_calls import resolve,SOURCE,PIN
import hashlib

def build(c,out):
    doc=read(GU/c['input'])
    species,stage=doc['species'],c['stage']
    route,=[r for r in doc['macro_routes'] if r['macro']==c['macro']]
    raw=bytes.fromhex(route['source_steps'][0]['raw'])+b'\xff\x02'
    check(len(raw)==route['encoded_length']==10 and raw[:2]==b'\x06\x02' and raw[2] in (1,7)
          and raw[4]==5 and raw[7]==0 and 132<=species<=176,'unverified control or action')
    blob=SOURCE.read_bytes()
    check(hashlib.sha256(blob).hexdigest()==PIN,'HD revision')
    view=resolve(blob)
    def word(a):return struct.unpack('<I',view(a,4))[0]
    case=word(0x1086e23c+4*(species-132))
    check(view(case,6)[::5]==b'\xb8\xc3','dynamic descriptor')
    desc=word(case+1)
    macros=word(desc+72)
    check(0<=route['macro']<len(doc['macro_routes']) and macros+4*(route['macro']+1)<=desc,'macro range')
    action=word(macros+4*route['macro'])
    check(view(action,len(raw))==raw,'HD/Vita instruction mismatch')
    directory=word(0x118c5764+40*species)
    table=word(directory+4) if raw[2]==1 else 0x118c0898
    key,count,base=struct.unpack('<HHI',view(table,8))
    check(key==10000+stage or (key==stage and key<10000 and
          struct.unpack('<H',view(0x11869168+40*key,2))[0] not in (1,3)),
          'first row unresolved, no inferred fallback')
    check(raw[3]<count,'point index')
    addr=base+12*raw[3]
    xyz=list(struct.unpack('<3f',view(addr,12)))
    check(all(map(math.isfinite,xyz)),'nonfinite position')
    save(out/'resolved.json',dict(species=species,stage=stage,macro=c['macro'],descriptor=hex(desc),
        instruction=hex(action),table=hex(table),point_address=hex(addr),xyz=xyz,
        control=list(raw[:4]),action=list(raw[5:7]),registered=False))
    (out/'point.rs').write_text(f"""// Source coordinates. Caller owns projection and the native action request.
pub fn dispatch(stage:u16,mut request:impl FnMut([f32;3],u8,u8)->bool)->bool{{
    stage=={stage} && request({xyz},{raw[5]},{raw[6]})
}}
""",encoding='utf8')
    print(species,stage,xyz,raw[5],raw[6])
if __name__=='__main__':run(build)