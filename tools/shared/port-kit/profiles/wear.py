from common import *
import math,shutil,re

def attach(c,out,src,replace):
    check(c['owner']=='single_primary' and c['mechanism']=='two_side_product','adapter scope')
    data=Path(c['emd']).read_bytes()
    u=lambda i:struct.unpack_from('<I',data,i)[0]
    start=u(u(12)+192*c['species']+176)
    check(start>0,'no coefficient rows')
    def row(i):
        v=list(struct.unpack_from('<4f',data,start+40*i+16))
        check(all(math.isfinite(x) and x>=0 for x in v),'invalid coefficient')
        return v
    parts=[];elements=[]
    for a,b,d,e in c['rows']:
        parts.append(row(a)+row(b))
        elements.append(row(d)+row(e)[:2])
    ranks=set()
    for q in c['source_quests']:
        for form in ('d0','n0','d1','n1','d2','n2'):
            raw=(Path(c['quest_dir'])/f'{q}{form}.bin').read_bytes()
            head=struct.unpack_from('<I',raw)[0]
            check(struct.unpack_from('<H',raw,head+46)[0]==q and raw[head+52]==c['species'] and not raw[head+152]&128,'unresolved quest override')
            ranks.add(raw[72])
    check(len(ranks)==1,'separate rank profiles required')
    rank=ranks.pop()
    key,col=c['modifiers'][str(rank)]
    mult=row(key)[col]
    save(out/'wear.json',dict(species=c['species'],root=start,rank=rank,parts=parts,elements=elements,multiplier=mult))
    (src/'wear_table.rs').write_text(f'const PART:[[f32;8];2]={parts};\nconst ELEMENT:[[f32;6];2]={elements};\nconst MULT:f32={mult};\n')
    for name in ['contact_api','contact_ledger','primary','wear']:
        shutil.copy2(ROOT/(name+'.rs'),src/(name+'.rs'))
    p=src/'lib.rs'
    s=p.read_text()
    for m in ['contact_api','contact_ledger']:
        s=replace(s,'#[path="../../../../GU共享开发包/port-kit/'+m+'.rs"] mod '+m+';', 'mod '+m+';')
    s=replace(s,'mod contact_consumer;', 'mod contact_consumer;mod primary;mod wear;')
    s=replace(s,' contact_consumer::on_spawn(ctx);',' if scope(ctx).is_some(){primary::spawn(ctx);}')
    s=replace(s,' contact_consumer::retire(actor);',' contact_consumer::retire(actor);primary::destroy(actor);')
    p.write_text(s)
    p=src/'extreme_intro.rs'
    p.write_text(replace(p.read_text(),'// Deliberately no ordinary wear coefficients or HP stand-ins.\n        false','crate::wear::apply(c,&mut self.wear)'))
