from common import *
from frontier_quest import members,EXT,LINK
from slay import get
import subprocess,tempfile

def build(c,out):
    root=GU/c['input']
    enc=read(root/c['encounter'])
    source=read(root/c['source'])
    evidence=read(root/c['material_evidence'])
    nx=out/'private/romfs/nativeNX'
    q=enc['quest']
    tag='em%03d_%02d'%(enc['species']%256,enc['species']//256)
    rel=f'loc/arc/quest/q{q}.arc'
    ext=get(nx/rel,EXT)
    check(ext[16]==1 and struct.unpack_from('<I',ext,12)[0]==q and
          struct.unpack_from('<H',ext,100)[0]==enc['species'],'slay identity')
    inventory={}
    for file in MODS.glob('*/romfs/nativeNX/table/item/**/*.json'):
        data=read(file)
        for item in data if isinstance(data,list) else data.get('items',[]):
            inventory.setdefault(item['id'],[]).append(file.relative_to(MODS).as_posix())
    active=[]
    for p in MODS.glob('*/romfs/nativeNX/'+rel):
        check(get(p,EXT)==ext and get(p,LINK)==get(nx/rel,LINK),'installed quest differs')
        active.append(p.relative_to(MODS).as_posix())
    check(len(active)<=1,'multiple providers')
    plan=evidence['native_carve_integration_preflight']
    rank=ext[48]
    check(rank==plan['gu_bank'] and plan['source_rank']==evidence['carves']['selector'],'rank')
    mapped={}
    for key,record in evidence['source_records'].items():
        proposal=record['standard_gu_proposal']
        check(proposal==20000+int(key) and 20000<=proposal<40000,'source item range')
        found=inventory.get(proposal,[])
        check(len(found)<=1,'ambiguous material provider')
        mapped[key]=dict(proposed=proposal,providers=found,registered=proposal if found else None)
    pools={}
    for name,spec in [('body','corpse'),('tail','severed_tail')]:
        if spec not in evidence['carves']: continue
        geom=plan[name]
        pool=evidence['carves'][spec]
        check(pool['source_table']==geom['source_bank'],'pool source')
        rows=[]
        for r in pool['rows']:
            item=mapped[str(r['source_item_id'])]
            rows.append(dict(source=r['source_item_id'],item=item['registered'],weight=r['weight'],quantity=r['quantity']))
        check(sum(r['weight'] for r in rows)==100 and all(0<r['weight']<=100 and 0<r['quantity']<=99 for r in rows),'weights')
        pools[name]=dict(source=pool['source_table'],count=geom['carve_count'],radius=geom['radius'],rows=rows)
    check('body' in pools,'body required')
    pending=sorted({r['source'] for p in pools.values() for r in p['rows'] if r['item'] is None})
    report=dict(bank=rank,items=mapped,pools=pools,missing_carves=pending,active=active,
                reward_tables=[r['table'] for r in source['reward_rows']],confirmed=c.get('confirmed_slay_table'),
                attached=False,tail_dependencies=plan.get('tail',{}).get('missing_live_dependencies',[]))
    if not pending:
        with tempfile.TemporaryDirectory(dir=out) as tmp:
            d=Path(tmp)
            entries={k:dict(count=p['count'],items=[{i:r[i] for i in ('item','quantity','weight')} for r in p['rows']]) for k,p in pools.items()}
            save(d/'gathering.json',entries)
            save(d/'materials.json',dict(items=[dict(id=i) for i in sorted({r['item'] for p in pools.values() for r in p['rows']})]))
            subprocess.run([GU/'toolchain/build-stage/release/gu-port-kit.exe','carve',d,tag,str(rank),
                str(plan['body']['native_body_joint']),str(pools['body']['radius']),str(pools.get('tail',{}).get('radius',0))],check=True)
            raw=(d/'bank.arc').read_bytes()
            psb,=[u() for n,k,_,_,u in members(raw) if k==0x33a84e14 and n.endswith(f'hagi_s{rank}_{tag}')]
            for name,pool in pools.items():
                offset=26+4*psb[5 if name=='body' else 8]
                for i,r in enumerate(pool['rows']):
                    check(struct.unpack_from('<BBH',psb,offset+i*4)==(r['weight'],r['quantity'],r['item']),name)
            (out/'bank-only.arc').write_bytes(raw)
            report['bank_fragment']='bank-only.arc'
    save(out/'materials.json',report)
    print('bank',rank,'missing carve IDs',pending,'providers',active)
if __name__=='__main__':
    run(build)
