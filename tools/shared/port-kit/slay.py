from common import *
from frontier_quest import (ArenaQuest, EXT, LINK, MESSAGE, SUPPLY, BOSS_SET, Payout,
    archive, build_arena_quests, emit, members, reward_table, quest_messages)
from frontier_package import stage_overlay
from quest_requester import apply_requester, LANGUAGES
from hashlib import sha256

REM = 0x5b3c302d

def get(path, kind, suffix=""):
    data, = [u() for n,k,_,_,u in members(path.read_bytes()) if k==kind and n.endswith(suffix)]
    return data

def pair(c,out):
    """Slay-two template. Keep separate layouts and never alias a conditional lane to main."""
    source=read(GU/c['source'])
    donor=NATIVE/f"loc/arc/quest/q{c['template']:07}.arc"
    base=get(donor,EXT)
    original=get(donor,LINK)
    check(base[16]==base[31]==1 and struct.unpack_from('<H',base,34)[0]==2 and
          base[32:34]==base[100:102]==base[113:115] and not any(base[126:165]),'Slay2 template')
    def ref(link,i):
        return link[12+20*i:28+20*i].split(b'\0')[0].decode()
    old_sets=[ref(original,i) for i in range(2)]
    check(len(set(old_sets))==2 and not any(base[40:46]),'independent sets, no inherited subquest')
    old=str(c['template']).zfill(7)
    tag=source['target_tag']
    species=int(tag[2:5])+256*int(tag[6:])
    check(tag==f'em{species%256:03}_{species//256:02}' and 0<species<4096,'target tag')
    keys=c['instances']
    check(len(keys)==len(set(keys))==2 and all(len(x)==1 and x.isascii() and x.isalnum() for x in keys),'instance keys')
    for layout,d in source['source_day_night'].items():
        actors=d['actors']
        main,sub_a,sub_b=d['objectives']
        check(len(actors)==2 and main==[0x201,actors[0][0],2] and all(a[0]==main[1] for a in actors)
              and sub_a==[0x201,main[1],1] and sub_b[:2]==[0x8004,main[1]],'unsupported objective combination')
        raw=d['source_bytes']
        fields=raw['fields']
        check(fields['id']==int(d['quest']) and raw['general']['size_range']==0,'source variant')
        # Absent target allocations are serialized only as source-space intermediate files.
        target=c.get('layouts',{}).get(layout)
        q=target['quest'] if target else fields['id']
        m=target['map'] if target else d['map']
        ranks=target['ranks'] if target else [0,0,0]
        dest=out/layout
        new=f'{q:07}'
        nx=dest/'unregistered'
        path=nx/f'loc/arc/quest/q{new}.arc'
        bosses=[]
        for key,actor in zip(keys,actors):
            _,_,stage,yaw,*pos=actor
            area=target['areas'][str(stage)] if target else stage
            name=f'b_m{m:02}{tag}{key}'
            check(len(name)<16,'QDL name overflow')
            bosses.append(dict(key=key,set=name,source_stage=stage,area=area,spawn=pos,
                heading=((yaw+32768)%65536-32768)*360/65536))
        minutes,fraction=divmod(fields['time_frames'],1800)
        check(not fraction and 0<minutes<=255,'time')
        pools={p['table']:p['items'] for p in raw['rewards']}
        check(len(raw['rewards'])==len(pools)==3,'three reward lanes')
        items=c.get('confirmed_items',{})
        registered=set()
        if items:
            for provider in [NATIVE,*MODS.glob('*/romfs/nativeNX')]:
                for file in (provider/'table/item').rglob('*.json'):
                    doc=read(file)
                    registered.update(r['id'] for r in (doc if isinstance(doc,list) else doc.get('items',[])))
        empty=reward_table([],set())
        rem={}
        lanes=[]
        for i,(table,condition) in enumerate(zip(c['tables'],d['objectives'],strict=True)):
            rows=pools[table]
            check(sum(w for w,_,n in rows)==100 and len(rows)<=39,'reward lane')
            missing=sorted({item for _,item,_ in rows if str(item) not in items})
            name=f'rem_{7+i}{q%100000:05}'
            # Retain original item IDs only in the source file, never in native rolls.
            rem[name]=empty if missing else reward_table([dict(item=items[str(item)],quantity=n,weight=w)
                for w,item,n in rows],registered)
            lanes.append(dict(table=table,condition=condition,rows=rows,unmapped=missing,rem=name))
        check(len(rem)==3 and len(set(c['tables']))==3,'independent tables')
        names=list(rem)
        def patch(n,k,u):
            data=bytearray(u())
            leaf=n.split('\\')[-1]
            n=n.replace(old,new)
            if k==EXT:
                data[20]=m
                data[22]=minutes
                struct.pack_into('<I',data,12,q)
                struct.pack_into('<HH',data,32,species,2)
                for at in (100,113):
                    struct.pack_into('<H',data,at,species)
                    data[at+5:at+8]=bytes(ranks)
                    struct.pack_into('<HB',data,at+9,raw['general']['size'],0)
                data[214:216]=bytes(2)
                for at,value in [(49,fields['fee']),(57,fields['reward']),(77,raw['general']['rank_points'])]:
                    struct.pack_into('<I',data,at,value)
                for lang in LANGUAGES:
                    token=f'{old}_{lang}'.encode()
                    pos=data.index(token)
                    check(len(data[pos:pos+16])==16 and data[pos:pos+16].rstrip(b'\0')==token,'EXT locale slot')
                    data[pos:pos+16]=f'{new}_{lang}'.encode().ljust(16,b'\0')
            elif k==BOSS_SET and leaf in old_sets:
                b=bosses[old_sets.index(leaf)]
                check(len(data)==32 and struct.unpack_from('<I',data,4)[0]==1,'boss format')
                struct.pack_into('<If3f',data,12,b['area'],b['heading'],*b['spawn'])
                return n[:-len(leaf)]+b['set'],data
            elif k==LINK:
                for slot,value in [(0,bosses[0]['set']),(1,bosses[1]['set']),(8,names[0]),
                                   (13,ref(original,13).replace(old,new)),
                                   *((i,'rem_000000') for i in range(9,13))]:
                    data[12+20*slot:28+20*slot]=value.encode().ljust(16,b'\0')
            elif k==REM:
                if leaf!=ref(original,8):return []
                return [('quest\\rem\\'+key,REM,v) for key,v in [*rem.items(),('rem_000000',empty)]]
            elif k==MESSAGE:
                lang=n.split('\\')[0]
                at,lines=quest_messages(data)
                lines[0]=d['name']
                lines[1]=source['requester'] if lang in ('chS','chT') else 'Dongshu'
                lines[2]=lines[4]=c['objective_text']
                lines[6]=c['sub_text']
                label=data[40:at-1].replace(old.encode(),new.encode())
                header=data[:40]+label+b'\0'
                struct.pack_into('<I',header,36,len(label))
                text='\0'.join(lines).encode()
                struct.pack_into('<I',header,32,len(text))
                data=header+text
            elif k!=SUPPLY:
                return None
            return n,data
        emit(nx,path.relative_to(nx),archive(donor,patch))
        link=get(path,LINK)
        ext=get(path,EXT)
        check(len(ext)==len(base) and all(f'{new}_{lang}'.encode() in ext for lang in LANGUAGES),'EXT links')
        check(ext[16]==ext[31]==1 and struct.unpack_from('<HH',ext,32)==(species,2) and
              all(struct.unpack_from('<H',ext,i)[0]==species for i in (100,113)) and
              ext[20]==m and ext[22]==minutes and struct.unpack_from('<I',ext,12)[0]==q,'Slay2 readback')
        for i,b in enumerate(bosses):
            check(ref(link,i)==b['set'] and get(path,BOSS_SET,b['set'])[12:]==
                  struct.pack('<If3f',b['area'],b['heading'],*b['spawn']),'independent spawn')
        check(ref(link,8)==names[0] and all(ref(link,i)=='rem_000000' for i in range(9,13))
              and get(path,REM,'rem_000000')==empty,'conditional lane leaked')
        languages=set()
        for n,k,_,_,u in members(path.read_bytes()):
            if k not in (MESSAGE,EXT,LINK,REM):continue
            data=u()
            suffix={MESSAGE:'.gmd',EXT:'.ext',LINK:'.qdl',REM:'.rem'}[k]
            rel=Path(*n.split('\\')).with_suffix(suffix)
            emit(nx,rel,data)
            check((nx/rel).read_bytes()==data,'loose readback')
            if k==MESSAGE:
                languages.add(n.split('\\')[0])
                f=quest_messages(data)[1]
                check((f[4],f[6])==(c['objective_text'],c['sub_text']),'objectives')
        check(languages==LANGUAGES and all(get(path,REM,k)==v for k,v in rem.items()),'GMD/REM')
        save(dest/'readback.json',dict(quest=q,layout=layout,source_files=d['files'],species=species,
            source_space=target is None,instances=bosses,lanes=lanes,registered=False,
            source_fields=fields,source_general=raw['general'],source_strength=d['strength'],source_form=d['form'],
            native_count=2,sub_rewards_require_host=True))
        # Include in the owning host. Only committed kills and the original damage verdict qualify.
        (dest/'encounter.rs').write_text('pub const SPECIES:u16='+str(species)+';\n'+
            'pub const DAMAGE_TARGET:u16='+str(sub_b[2])+';\n'+
            'pub const SETS:[&str;2]='+json.dumps([b['set'] for b in bosses])+';\n'+
            'pub const REM:[&str;3]='+json.dumps(names)+';\n'+
            'pub const READY:[bool;3]='+json.dumps([not v['unmapped'] for v in lanes])+';\n'+
            (ROOT/'slay_pair.rs').read_text(encoding='utf8'),encoding='utf8')
        print(layout,q,[b['set'] for b in bosses], 'Slay 2', [len(v['rows']) for v in lanes])

def mandatory(c,out):
    src=read(GU/c['mandatory_source'])
    q=src['source_quest']
    goals=src['goals']
    check(src['fields']['id']==q and src['native_completion_rule']['requires_all_three_objectives'] is True,'all required')
    check(len(goals)==3 and all(len(g)==3 and all(type(x)==int and 0<=x<=0xffffffff for x in g) for g in goals),'goal tuples')
    check(goals[0][0]==0x201 and goals[0][2]==1 and all(g[:2]==[0x8004,goals[0][1]] for g in goals[1:]),'single actor slay and two damage verdicts')
    raw=struct.pack('<4sII',b'OBJ1',q,len(goals))+b''.join(struct.pack('<3I',*g) for g in goals)
    path=out/'mandatory.obj1'
    path.write_bytes(raw)
    data=path.read_bytes()
    check(struct.unpack_from('<4sII',data)==(b'OBJ1',q,len(goals)) and [list(x) for x in struct.iter_unpack('<3I',data[12:])]==goals,'goal roundtrip')
    text=f'pub const SOURCE:u32={q};\npub const GOALS:[[u32;3];{len(goals)}]={goals};\n'
    (out/'mandatory.rs').write_text(text+(ROOT/'mandatory.rs').read_text(),encoding='utf8')
    check(all(0<g[2]<=32767 for g in goals[1:]),'signed positive threshold')
    save(out/'readback.json',dict(source=q,required=goals,damage_units=[x[2]*100 for x in goals[1:]],native_provider=False,quest_arc=False))
    print(q,goals)

def build(c,out):
    if 'mandatory_source' in c:return mandatory(c,out)
    if 'instances' in c:return pair(c,out)
    root = GU/c['input']
    e, src = read(root/c['encounter']), read(root/c['source'])
    q, species, icon, m = (e[k] for k in ('quest','species','icon','map'))
    check(e['objective']=='slay' and e['source_quest']==src['source_quest']
          and e['source_profile']==src['profile'], 'source identity')
    check(11000000<=q<=11999999 and 0<species<4096 and species%256!=0,'team ID range')
    tag = f'em{species%256:03}_{species//256:02}'
    enemy = f'arc/enemy/{tag}.arc'
    rel = f'loc/arc/quest/q{q:07}.arc'
    art = (GU/c['icon_file']).read_bytes()
    art_path = 'GUI/frontier/species/'+Path(c['icon_file']).name
    check(art[:4]==b'TEX\0','icon')
    owner=None
    registered = set()
    for nx in [NATIVE,*MODS.glob('*/romfs/nativeNX')]:
        own=nx!=NATIVE and nx.parents[1].name==c.get('existing_provider')
        if own:
            check((nx/enemy).read_bytes()==(root/(tag+'.arc')).read_bytes() and
                  (nx/'plugins'/Path(c['plugin']).name).read_bytes()==(root/c['plugin']).read_bytes(),
                  'existing provider identity changed')
            owner=nx
        else:
            check(not (nx/rel).exists() and not (nx/enemy).exists(), f'occupied {nx}')
        for p in (nx/'table/quest').rglob('*.json'):
            doc=read(p)
            for row in doc if isinstance(doc,list) else doc.get('quests',[]):
                ids=row.get('required_species',[])
                ids=[ids] if isinstance(ids,int) else ids
                if row.get('quest_id')==q or species in ids:
                    check(own and row.get('quest_id')==q and ids==[species] and row.get('icons')==[icon],f'occupied {p}')
                if icon in row.get('icons',[]):
                    check((nx/art_path).is_file() and (nx/art_path).read_bytes()==art, f'icon conflict {p}')
        for p in (nx/'table/item').rglob('*.json'):
            doc=read(p)
            registered.update(r['id'] for r in (doc if isinstance(doc,list) else doc.get('items',[])))
    nro=(root/c['plugin']).read_bytes()
    marker=c['receipt'].encode()
    check(nro[16:20]==b'NRO0' and nro.count(marker)==1 and
          struct.unpack_from('<I',nro,nro.index(marker)+c['quest_offset'])[0]==q,'rebuild plugin with configured quest')
    body=(root/(tag+'.arc')).read_bytes()
    check(sha256(body).hexdigest()==src['variant_body']['enemy_arc_sha256'],'variant body')
    materials={k:20000+int(k) for k in src['reward_source_names']}
    missing=[key for key,num in materials.items() if num not in registered]
    lane=c.get('confirmed_slay_table')
    rows=[]
    if lane is not None and not missing:
        pool,=[r for r in src['reward_rows'] if r['table']==lane]
        rows=[dict(weight=w,item=materials[str(i)],quantity=n) for w,i,n in pool['items']]
    reward=reward_table(rows,registered)
    fields=src['fields']
    minutes,rem=divmod(fields['time_frames'],1800)
    check(not rem and 0<minutes<=255,'timer')
    hp,atk,defense=c['ranks']
    template=c['template']
    task=ArenaQuest(template,q,None,hp,reward,objective='slay',stat_ranks=(atk,defense),
        payout=Payout(fields['fee'],fields['reward'],0,src['general']['rank_points'],0))
    donor=lambda num:NATIVE/f'loc/arc/quest/q{num:07}.arc'
    start=get(donor(c['camp']),EXT)
    supply=get(donor(c['supply']),SUPPLY)
    check(start[20:22]==bytes([m,0]) and len(supply)==168,'native camp/supplies')
    heading=((e['source_yaw']+32768)%65536-32768)*360/65536
    boss=f'b_m{m:02}{tag}'
    manifest=dict(quest_id=q,category='hub',star=c['star'],prowler=False,group=c['group'],
        unlock=dict(kind='mirror',quest_id=template),required_species=species,icons=[icon])
    def fill(nx):
        build_arena_quests(NATIVE,nx,[task],species,tag,m,tuple(e['spawn']),c['labels'],
                           fixed_size_percent=src['general']['size'])
        path=nx/rel
        link=get(path,LINK)
        slot=12+11*20
        old=link[slot:slot+16].split(b'\0')[0].decode()
        new=f'rem_6{q%100000:05}'
        check(old.startswith('rem_') and link.count(old.encode()+b'\0')==1,'unverified additional reward slot')
        def patch(name,kind,unpack):
            data=bytearray(unpack())
            if kind==EXT:
                data[21:23]=bytes((start[21],minutes))
            elif kind==LINK:
                data[slot:slot+16]=new.encode().ljust(16,b'\0')
            elif kind==REM and name.endswith(old):
                return name[:-len(old)]+new,reward_table([],set())
            elif kind==BOSS_SET and name.endswith(boss):
                struct.pack_into('<If',data,12,e['area'],heading)
            elif kind==SUPPLY:
                return name,supply
            else:
                return None
            if kind in (EXT,LINK):
                emit(nx,Path(*name.split('\\')).with_suffix('.ext' if kind==EXT else '.qdl'),data)
            return name,data
        path.write_bytes(archive(path,patch))
        apply_requester(nx,q)
        emit(nx,enemy,body)
        emit(nx,art_path,art)
        emit(nx,'plugins/'+Path(c['plugin']).name,nro)
        emit(nx,f'table/quest/q{q}.json',json.dumps([manifest]).encode())
        ext=get(path,EXT)
        check(ext[16]==ext[31]==1 and ext[20:23]==bytes([m,0,minutes]) and
              all(struct.unpack_from('<H',ext,i)[0]==species for i in (32,100)) and
              struct.unpack_from('<H',ext,34)[0]==1 and ext[105:108]==bytes(c['ranks']),'slay fields')
        check(get(path,BOSS_SET,boss)[12:32]==struct.pack('<If3f',e['area'],heading,*e['spawn']),'spawn')
        check(get(path,LINK)[12:28].rstrip(b'\0')==boss.encode() and
              get(path,REM,new)==reward_table([],set()),'links')
        locales=set()
        for name,k,_,_,u in members(path.read_bytes()):
            if k in (MESSAGE,EXT,LINK):
                extn={MESSAGE:'.gmd',EXT:'.ext',LINK:'.qdl'}[k]
                check((nx/Path(*name.split('\\')).with_suffix(extn)).read_bytes()==u(),name)
                if k==MESSAGE:
                    lang=name.split('\\')[0]
                    locales.add(lang)
                    if lang in ('chS','chT'):
                        check(quest_messages(u())[1][1]=='冻树',lang)
        check(locales==LANGUAGES,'locales')
        check(struct.unpack_from('<I',ext,49)[0]==fields['fee'] and
              struct.unpack_from('<I',ext,57)[0]==fields['reward'] and
              struct.unpack_from('<I',ext,77)[0]==src['general']['rank_points'],'payout')
        check(get(path,REM,f'rem_7{q%100000:05}')==reward,'main REM')
        if owner:
            check(ext==get(owner/rel,EXT) and get(path,LINK)==get(owner/rel,LINK) and
                  get(path,BOSS_SET,boss)==get(owner/rel,BOSS_SET,boss),'existing provider mismatch')
    stage_overlay(out/'private',fill)
    result=dict(quest=q,species=species,map=m,missing_ids=missing,item_candidates=materials,
                confirmed_lane=lane,material_rewards=bool(rows),carve_verified=False,installed_provider=owner.parents[1].name if owner else None,formal_allocation_confirmed=False)
    save(out/'readback.json',result)
    print(result)

if __name__=='__main__':
    run(build)
