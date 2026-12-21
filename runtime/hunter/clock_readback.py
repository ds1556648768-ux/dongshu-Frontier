from pathlib import Path
import hashlib,struct
root=Path(__file__).resolve().parent
for name in ('frontier_hunter_runtime','mi_ru'):
    p=root/'dist/clock'/(name+'.nro')
    data=p.read_bytes()
    assert data[16:20]==b'NRO0' and struct.unpack_from('<I',data,24)[0]==len(data)
    for service in ['Hunter','HunterClock','HunterState','Life']+(['Crystal'] if name=='mi_ru' else ['Crystal','CrystalBinding']):
        assert ('dongshu::Frontier'+service+'V1\0').encode() in data,service
    print(name,len(data),hashlib.sha256(data).hexdigest())
b=(root.parent/'reference/mhgu/main.elf').read_bytes()
signature=bytes.fromhex('f00093e1100a01eec11ab8ee')
i=b.find(signature)
assert i>0 and b.count(signature)==1
base=i-0x179218
assert b[base+0x2a49c0:base+0x2a49c8].hex()=='f04f2de904d04de2'
assert b[base+0x29bdac:base+0x29bdb8].hex()=='001590e50400a0e131ff2fe1'
assert b[base+0x53aa94:base+0x53aaa4].hex()=='072a90ed0d3a9fed0000a0e3401a02ee'
ins=struct.unpack_from('<I',b,base+0x2a4a48)[0]
assert ins>>24==0xeb and 0x2a4a50+4*(ins&0xffffff)==0x53aa84
print('hunter status, actor delta, defense and call site verified')
assert b[base+0x3015e0:base+0x3015e8].hex()=='f0412de908d04de2'
import re
sites=re.findall(r'0x2d[0-9a-f]{4}',(root/'api.rs').read_text().split('pub fn use_site(')[1])
for pc in map(lambda v:int(v,16), sites):
    assert struct.unpack_from('<I',b,base+pc-4)[0]&0xfffffff0==0xe12fff30,hex(pc)
assert len(sites)==len(set(sites))>0
tables=[m.start() for m in re.finditer(re.escape(struct.pack('<I',0x2a49c0)),b)]
assert tables and all(struct.unpack_from('<I',b,a-1280+864)[0]==0x3015e0 and
                      struct.unpack_from('<I',b,a-16)[0] in (0x2a451c,0x1128788) for a in tables)
assert sum(struct.unpack_from('<I',b,a-16)[0]==0x2a451c for a in tables)==16
print('hunter vtables',len(tables),'inventory call sites',len(sites))
v=(root.parent/'reference/mhfz/eboot.bin.elf').read_bytes()
def read(va,size):
    for j in range(struct.unpack_from('<H',v,44)[0]):
        k,o,start,_,n=struct.unpack_from('<5I',v,struct.unpack_from('<I',v,28)[0]+32*j)
        if k==1 and start<=va and va+size<=start+n:
            return v[o+va-start:o+va-start+size]
    raise ValueError(hex(va))
assert read(0x81825b42,14).hex()=='42f6ab10adf83460301adfe810f0'
keys=[0x29ab+i for i,off in enumerate(struct.unpack('<15H',read(0x81825b50,30))) if 0x81825b50+2*off==0x81826bfc]
assert len(keys)==1 and read(0x81826bfc,4).hex()=='a8f8ceaf'
assert read(0x8181e32a,12).hex()=='b8f99e1c11b1481ea8f89e0c'
assert read(0x81dfd04c,6).hex()=='481ea4f8ce0f' and read(0x81dfd00a,4).hex()=='42f63df1'
d=Path('F:/MHF cn/text_inspection/client_decoded/mhfdat.bin').read_bytes()
word=lambda i:struct.unpack_from('<I',d,i)[0]
pos=word(word(0x100)+4*keys[0])
print('source cure',keys[0],d[pos:d.index(bytes(1),pos)].decode('cp932'))

assert read(0x8172b836,8).hex()=='506908b101200de0'
assert read(0x8180838a,2).hex()=='0f22'
assert read(0x8180776e,4).hex()=='b0f99e0c'
assert read(0x81807ae6,6).hex()=='90f9a30c4428'
assert read(0x81807af8,2).hex()=='2922'
assert read(0x818081b0,6).hex()=='b1f99e1c0029'
import json
ref=json.loads((root.parent/'thunder-ice-fatalis/reference/r10/status23-source-full.json').read_bytes())
times=[ref['first_request'][0],ref['last_request'][0],ref['full_lifetime']]
assert times==[150,1798,1800] and ref['total_native_1HP_requests']==(times[1]-times[0])//8+1
print('source schedule',times,'GU 60Hz units',[2*t for t in times],'requests',ref['total_native_1HP_requests'])
