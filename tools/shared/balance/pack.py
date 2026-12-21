from build import ROOT,OUT,config,projects,sys,struct,tool_activity,json,shutil
import hashlib
sys.path[:0]=[str(ROOT/'mhgu-mods/tools'),str(OUT.parent/'monster-audit')]
from frontier_quest import EXT,archive,members
from gu_client_catalog import Catalog,queststats
from audit import fixed,hit
from gu_monster_mount import disable_mount,mount_end
client=ROOT/'MHGU-1.4-Test/Windows-MHGURecomp'
mods=client/'mods'
bindings={
11900132:('17-ice-fatalis-ordinary','gu_duremudira',130,130,118),
11023626:('gu_elzelion_normal_r31_private','gu_elzelion_normal_r31',80,120,90),
11021988:('odibatorasu-overlord','odibatorasu_overlord',58,118,90),
11055531:('16-mi-ru','mi_ru',80,125,118),
11023605:('15-unknown-23605','unknown_23605',80,125,118)}
def only(seq):
    x,=seq
    return x
def member(p,kind):
    return only(f() for n,k,_,_,f in members(p.read_bytes()) if k==kind)
def save(p,b):
    p.parent.mkdir(exist_ok=True,parents=True)
    p.write_bytes(b)
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def generate(cat,q):
    name,t,h,a,_=next(x for x in config['targets'] if x[-1]==q)
    mod,nro,hp,atk,defn=bindings[q]
    orig=mods/mod
    dest=OUT/'integration'/mod
    nx=orig/'romfs/nativeNX'
    row=cat.rows[f'quest:{q}'].data
    tag=row['boss1.tag']
    ext=nx/f'loc/quest/questData/questData_{q}.ext'
    arc=nx/f'loc/arc/quest/q{q}.arc'
    enemy=nx/f'arc/enemy/{tag}.arc'
    plugin=only(orig.rglob(nro+'.nro'))
    old=ext.read_bytes()
    assert member(arc,EXT)==old and struct.unpack_from('<I',old,12)[0]==q
    raw=member(enemy,queststats.DTT_TYPE)
    base=struct.unpack_from('<I',raw,56)[0]
    assert base==queststats.item_base(cat,tag)
    rates=cat.quest_nan
    mount_end(raw)
    mount=not raw[42] and tag not in config['mount_unverified']
    if cat.quest_mount_cache[tag][2]:raise ValueError(tag+' 散装 DTT 需要先合并')
    defn=queststats.linked_rank(rates,config['tiers'][t-1],mount,old[107])
    exact=[i for i,r in enumerate(rates) if queststats.initial_hp(base,r[0])==h]
    if exact:hp=min(exact,key=lambda i:abs(i-old[105]))
    newbase=round(h/rates[hp][0])
    assert queststats.initial_hp(newbase,rates[hp][0])==h
    assert abs(rates[atk][1]-(11.2 if q==11021988 else a))<.00001
    assert abs(rates[defn][2]-config['tiers'][t-1][4])<.00001
    new=old[:105]+bytes((hp,atk,defn))+old[108:]
    def out(p):return dest/p.relative_to(orig)
    save(out(ext),new)
    save(out(arc),archive(arc,lambda n,k,f:(n,new) if k==EXT else None))
    assert member(out(arc),EXT)==out(ext).read_bytes()==new
    inputs=[arc,ext,plugin]
    cooked=raw[:56]+struct.pack('<I',newbase)+raw[60:]
    if not mount:cooked=disable_mount(cooked)
    if cooked!=raw:
        save(out(enemy),archive(enemy,lambda n,k,f:(n,cooked) if k==queststats.DTT_TYPE else None))
        assert member(out(enemy),queststats.DTT_TYPE)==cooked
        inputs.append(enemy)
    data=(OUT/f'{q}.nro').read_bytes()
    assert data[16:20]==b'NRO0'
    save(out(plugin),data)
    assert out(plugin).read_bytes()==data
    powers=[hit(x)['power'] for x in fixed(member(enemy,0x70bb64ba),32)]
    result=dict(name=name,tier=t,quest=q,base=[base,newbase],ranks=[list(old[105:108]),list(new[105:108])],hp=h,attack=round(rates[atk][1],3),target=a,received=round(rates[defn][2],3),HDE_rows=len(powers),max_raw_power=max(powers),before_after={p.relative_to(orig).as_posix():[digest(p),digest(out(p))] for p in inputs})
    result['linked']={label:[round(rates[i][col],5) for i in (old[107],defn)] for label,col in (*queststats.THRESHOLDS,('一般异常',7))}
    result['mount_in_selection']=mount
    result['mount_disabled']=bool(cooked[42])
    result['mount_section_removed']=bool(cooked[42] and not raw[42])
    print(name,h,newbase,hp,atk,defn,len(powers),max(powers),flush=True)
    return result
with tool_activity.job('gu_balance_pack','任务和候选插件静态回读',caller='Codex'):
    cat=Catalog(client)
    results=[generate(cat,q) for q in projects]
    (OUT/'readback.json').write_text(json.dumps(results,ensure_ascii=False,indent=2),'utf-8')

