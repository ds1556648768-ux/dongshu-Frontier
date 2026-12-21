from common import *
from frontier_quest import members,archive
import subprocess,hashlib,math

def assemble(root,c,out,m,areas,descriptor,tex,evidence):
    tag=f'm{m:02}d'
    parent=Path('arc/stage')/tag/(tag+'.arc')
    source=root/'native-files'/parent
    def entries(path):
        items=[(n,k,u()) for n,k,_,_,u in members(path.read_bytes())]
        check(len({(n,k) for n,k,_ in items})==len(items),f'duplicate member {path}')
        return items
    def append(src,dest,extras):
        before=entries(src)
        last=before[-1][:2]
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(archive(src,lambda n,k,u: [before[-1],*extras] if (n,k)==last else None))
        check(entries(dest)==before+extras,'member readback '+str(dest))
        return len(before)+len(extras)
    for path,key in [(source,'native_engine_parent_item_bank_sha256'),(root/c['common_sis'],'area_input_common_sis_sbc_sha256')]:
        if key in evidence:
            check(hashlib.sha256(path.read_bytes()).hexdigest()==evidence[key],key)
    parts=entries(root/c['common_sis'])
    sis=0x065375d5
    sbc=0x51fc779f
    check(all(k in (sis,sbc) for n,k,b in parts),'unexpected common part')
    counts=[]
    for a in areas:
        i=a['area']
        prefix=f'stage\\{tag}\\m{m:02}a{i:02}d\\'
        group=[k for n,k,b in parts if n.startswith(prefix) and b]
        check(group.count(sis)==1 and group.count(sbc)>0,'area coverage')
        counts.append(group.count(sbc))
    check(sum(counts)+len(areas)==len(parts),'foreign stage parts')
    nx=out/'nativeNX'
    common=append(source,nx/parent,parts)
    loc=Path(f'loc/arc/stage/map_com/m{m:02}.arc')
    english=out/f'preview/eng/arc/stage/map_com/m{m:02}_eng.arc'
    info=(f'stage\\{tag}\\{tag}',0x6ff78212,descriptor)
    overview=append(english,nx/loc,[info])
    assets={(n,k):b for n,k,b in entries(nx/loc)}
    gui=assets[(f'eng\\GUI\\01_quest\\map\\m{m:02}\\map{m:02}dn',0x22948394)]
    name=f'HD_map_{m:02}dn_BM_NOMIP'
    check(name.encode() in gui and assets[('eng\\GUI\\99_texture\\map\\'+name,0x241f5deb)]==tex,'canonical map GUI')
    check(struct.unpack_from('<II',descriptor)==(0x3f8ccccd,len(areas)) and len(descriptor)==8+20*len(areas),'rAreaInfo')
    return dict(common=parent.as_posix(),common_members=common,sis=len(areas),sbc_by_area=counts,
                overview=loc.as_posix(),overview_members=overview,area_info=info[0],
                confirmed_tails=sorted(c.get('confirmed_area_tail',{})),registered=False)

def build(c,out):
    root=GU/c['input']
    evidence=read(root/'static-readback.json')
    src=evidence['source_overview']
    atlas=root/c['atlas']
    check(hashlib.sha256(atlas.read_bytes()).hexdigest()==src['png_sha256'],'atlas')
    width,height=src['whole_px']
    check(struct.unpack_from('>II',atlas.read_bytes(),16)==(width,height),'dimensions')
    areas=evidence['areas']
    m=c['map']
    carrier=16 if len(areas)<=2 else 2
    check(0<len(areas)<=13 and 28<=m<=99,'SDK limits')
    # GU 1.4 ELF32, off_1774CF0[carrier], native overview scale and doubled offset.
    elf=(GU/c['elf']).read_bytes()
    def at(addr):
        ph=struct.unpack_from('<I',elf,28)[0]
        for i in range(struct.unpack_from('<H',elf,44)[0]):
            kind,off,va,_,size=struct.unpack_from('<5I',elf,ph+i*32)
            if kind==1 and va<=addr<va+size:
                return off+addr-va
        raise ValueError(hex(addr))
    row=struct.unpack_from('<I',elf,at(0x1774cf0+4*carrier))[0]
    sx,sy,ox,oy=struct.unpack_from('<4f',elf,at(row+52))
    span=c['verified_world_span'][str(carrier)]
    slope=[256*sx/span[0],256*sy/span[1]]
    center=[128+2*ox,128+2*oy]
    units=c['units_per_px']
    half=[width/2,height/2]
    step=[1/(s*units) for s in slope]
    check(all(half[i]/step[i]<=min(center[i],256-center[i]) for i in range(2)),'atlas would clip')
    tiles={}
    for tile in src['layout'].values():
        for a in tile['areas']:
            check(a not in tiles,'duplicate area')
            tiles[a]=[tile['atlas_offset_x'],tile.get('atlas_offset_y',0)]
    rows=src['raw_quest_projection_rows'][0]['raw_area_map_rows']
    check(all(r['raw_area_map_rows']==rows for r in src['raw_quest_projection_rows']),'separate layouts required')
    coeff=[]
    raw=bytearray(struct.pack('<II',0x3f8ccccd,len(areas)))
    by_stage={}
    for i,area in enumerate(areas):
        check(i==area['area'] and i in tiles,'source area order')
        by_stage[area['source_st']]=i
        off=[rows[i][j]+(tiles[i][j]-half[j])*units for j in range(2)]
        check(all(v==round(v) for v in off),'non-integral HUD offset')
        intercept=[center[j]+slope[j]*off[j] for j in range(2)]
        coeff.append(dict(area=i,stage=area['source_st'],offset=off,intercept=intercept))
        # Preview only. Never import another quest's cart, scale or flags.
        tail=c.get('confirmed_area_tail',{}).get(str(i))
        payload=bytes.fromhex(tail) if tail else bytes(12)
        check(len(payload)==12,'rAreaInfo tail')
        raw+=struct.pack('<ii',*map(int,off))+payload
    witnesses=[]
    for a,x,z,u,v in c['landmarks']:
        world=[x,z]
        local=[(world[j]+rows[a][j])/units for j in range(2)]
        check(all(abs(i-k)<=0.00051 for i,k in zip(local,[u,v])),'source calibration')
        dest=[world[j]*slope[j]+coeff[a]['intercept'][j] for j in range(2)]
        check(all(abs((dest[j]-center[j])*step[j]+half[j]-tiles[a][j]-local[j])<1e-5 for j in range(2)),'inverse')
        witnesses.append(dict(area=a,local=local,overview=dest))
    (out/'projection.input').write_bytes(raw)
    subprocess.run([GU/'toolchain/build-stage/release/gu-port-kit.exe','map',out,atlas,*map(str,step+center)],check=True)
    check((out/'projection-only.area').read_bytes()==raw,'area offsets')
    tex=(out/'overview.tex').read_bytes()
    check(tex[:4]==b'TEX\0' and len(tex)==24+256*256*4,'overview texture')
    old=c['gui_template']
    swaps=[(f'map_{old:02}',f'map_{m:02}'),(f'map{old:02}',f'map{m:02}'),(f'\\m{old:02}\\',f'\\m{m:02}\\')]
    paths=[]
    for lang in c['languages']:
        p,=MODS.glob(f'*/romfs/nativeNX/{lang}/arc/stage/map_com/m{old:02}_{lang}.arc')
        target=Path(lang)/f'arc/stage/map_com/m{m:02}_{lang}.arc'
        def patch(n,k,u):
            data=u()
            if n.endswith(f'HD_map_{old:02}dn_BM_NOMIP') and k==0x241f5deb:
                data=tex
            elif n.endswith(f'map{old:02}dn') and k==0x22948394:
                for a,b in swaps:
                    data=data.replace(a.encode(),b.encode())
            else:
                return None
            for a,b in swaps:
                n=n.replace(a,b)
            return n,data
        dest=out/'preview'/target
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(archive(p,patch))
        back=list(members(dest.read_bytes()))
        t,=[u() for n,k,_,_,u in back if n.endswith(f'HD_map_{m:02}dn_BM_NOMIP') and k==0x241f5deb]
        gui,=[u() for n,k,_,_,u in back if n.endswith(f'\\m{m:02}\\map{m:02}dn') and k==0x22948394]
        check(t==tex and f'map_{m:02}'.encode() in gui,'GUI texture link')
        paths.append(target.as_posix())
    starts={}
    for h in evidence['original_task_headers']:
        starts[h['source_quest']]=dict(required_map=m,player_start_area=by_stage[h['hunter_start_st']],
            gate_evidence=[dict(stage=g,flag=f,raw=b) for b in h['conditional_gate_rows']
                           for g,f in [struct.unpack_from('<HH',bytes.fromhex(b))]])
    for entry in evidence['native_start_area_contract']['manifest_fragments_preview_only']:
        v=starts[entry['original'].split()[0]]
        check(all(v[k]==entry[k] for k in ('required_map','player_start_area')),'start mismatch')
    bundle=assemble(root,c,out,m,areas,raw,tex,evidence) if c.get('common_sis') else None
    save(out/'projection.json',dict(bundle=bundle,carrier=carrier,span=span,slope=slope,center=center,areas=coeff,
        starts=starts,points=witnesses,paths=paths,registered=False,cart_verified=False))
    print(carrier,center,slope,witnesses,paths)

if __name__=='__main__':
    run(build)
