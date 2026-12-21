"""Build consumer headers and optional modules, never install or load game code."""
from pathlib import Path
import json,sys,re,shutil
from zipfile import ZipFile,ZIP_DEFLATED

home=Path(__file__).resolve().parent
root=home.parent
sys.path.insert(0,str(root/'GU共享开发包/monster-audit'))
from services import verify,binary,sha,FHR,SDK

def require(condition,detail):
    if not condition:raise ValueError(detail)

def registrations(home, root, runtime, manifest):
    profiles=json.loads((home/'monsters.json').read_text('utf8'))
    verified={}
    for profile in profiles:
        src=root/profile['root']/'src'
        mode=profile['service']
        name=profile.get('package')
        lib=(src/'lib.rs').read_text('utf8')
        require('Registration::new(ds_sdk::monster::'+mode+')' in lib, str(src)+' service declaration')
        require('dongshu-Frontier-SDK/src/mod.rs' in lib,str(src)+' SDK path')
        for filename in profile['entries']:
            code=(src/filename).read_text('utf8')
            require(code.count('crate::DS_PORT.register(')==1,str(src/filename)+' registration')
            require(not re.search(r'(?:monster::register|\bregister_port)\s*\(',code),str(src/filename)+' direct backend')
            require('on_destroy' in code,str(src/filename)+' retirement')
            if profile['passive']:
                bound=re.findall(r'\bon_hunter_hit\s*[:=]\s*Some\(\s*(?:crate::)?(\w+)\s*\)',code)
                def observes(callback):
                    body=re.search(r'\bfn\s+'+re.escape(callback)+r'\s*\([^{}]*\)\s*\{([^{}]*)\}',lib)
                    return body and 'DS_PORT.observe(' in body[1]
                require(bound and all(map(observes,bound)) and 'DS_PORT.retire_observer(' in code,
                        str(src/filename)+' observer lifecycle')
        if not name:continue
        item=manifest['content'][name]
        require(item.get('passive')==profile['passive'],name+' FHR route')
        require('frontier_combat_runtime.nro' in item['requires'],name+' FRT dependency')
        nro=runtime/'consumers'/name/'romfs/nativeNX/plugins'/item['plugin']
        require(name not in verified and item['changed']==['plugins/'+item['plugin']],name+' plugin replacement')
        tags=set(re.findall(rb'dongshu::MonsterRegistrationV1/(HUNTER|CONTACT|CUSTOM)',binary(nro)))
        require(tags=={mode.encode()},name+' ARM registration')
        require(('frontier_contact_runtime.nro' if mode=='CONTACT' else FHR) in item['requires'],name+' service dependency')
        verified[name]=mode
    require(set(verified)==set(manifest['content']),'missing registered package')
    return verified

def combat_inputs(root,home,runtime,manifest):
    # Follow Cargo's resolved dependencies, not a manually maintained per-monster checklist.
    base=root/'frontier-monster-runtime'
    sys.path.insert(0,str(base))
    import variants
    catalog=variants.load()
    def proof_for(name):
        v=catalog[name]
        evidence=manifest['variants'][name]
        require(evidence==variants.readback(v),name+' wrong variant receipt')
        return variants.folder(v)/evidence['dep']
    profiles=json.loads((home/'monsters.json').read_text('utf8'))
    paths={v['package']:root/v['root'] for v in profiles if v.get('package')}
    uses={}
    def verify_session(name,files):
        code='\n'.join(p.read_text('utf8') for p in files if p.is_relative_to(root)
             and not p.is_relative_to(home) and not p.is_relative_to(root/'mhgu-mods')
             and not {'target','dependency-snapshot'}.intersection(p.parts))
        require('ds_sdk::lifecycle::subscribe(' in code,name+' missing subscription')
        aliases={'ds_sdk::lifecycle',*re.findall(r'\buse\s+(?:crate::)?ds_sdk::lifecycle\s+as\s+(\w+)\s*;',code)}
        for operation in ('frame','destroy'):
            require(any(re.search(r'\b'+path+r'::'+operation+r'\s*\(',code) for path in aliases),
                    name+' missing lifecycle '+operation)
    modules={p.stem for p in (home/'src').glob('*.rs') if p.stem not in {'lib','mod','receipt'}}
    for name,item in manifest['content'].items():
        plugin=item['plugin']
        nro=runtime/'consumers'/name/'romfs/nativeNX/plugins'/plugin
        require(sha(nro)==sha(variants.folder(catalog[name])/plugin),name+' stale consumer')
        dep=proof_for(name)
        files={Path(path).resolve() for path in dep.read_text('utf8').splitlines()[0].split() if path.endswith('.rs')}
        own={p for p in files if p.is_relative_to(root) and not p.is_relative_to(root/'mhgu-mods')
             and not p.is_relative_to(home) and 'dependency-snapshot' not in p.parts and 'target' not in p.parts}
        verify_session(name,own)
        require(paths[name]/'src/lib.rs' in own,name+' wrong host depfile')
        require(b'DS140 life '+name.encode()+b' actor=' in binary(nro),name+' missing lifecycle trace')
        names=set()
        for path in own:
            code=path.read_text('utf8')
            require(not re.search(r'\b\w+\.\s*(?:spawn_world_attack(?:_with_pitch)?|cancel_world_attack|sustain_world_attack(?:_swept)?)\s*\(|\bparticle::(?:observe_release|stop_unit|pose_world_unit)\s*\(',code),str(path)+' bypasses FRT1')
            names.update(re.findall(r'\bds_sdk::(\w+)',code))
        require(names and names<=modules,name+' unresolved SDK module '+str(names-modules))
        for m in names:
            require((home/'src'/(m+'.rs')).resolve() in files,name+' missing compiler input '+m)
        uses[name]=sorted(names)
    from services import HCM,SUPPORT
    provider=runtime/'shared/mods'/SUPPORT/'romfs/nativeNX/plugins'/HCM
    require(sha(provider)==sha(base/HCM) and b'frontier-contact-runtime|1.1.0|' in binary(provider),'HCM origin provider')
    provider=runtime/'shared/mods'/SUPPORT/'romfs/nativeNX/plugins/frontier_combat_runtime.nro'
    require(sha(provider)==sha(base/provider.name),'stale combat service')
    require(all({'runtime','lifecycle'}<=set(refs) for refs in uses.values()),'missing runtime or lifecycle')
    for host in profiles:
        if not host.get('sample'):continue
        name=host['sample']
        dep=proof_for(name)
        files={Path(x).resolve() for x in dep.read_text('utf8').splitlines()[0].split() if x.endswith('.rs')}
        main=root/host['root']/'src/lib.rs'
        require(main in files and home/'src/lifecycle.rs' in files,name+' wrong host')
        require('lifecycle::subscribe(' in main.read_text('utf8') and
                'lifecycle::frame(' in main.read_text('utf8'),name+' detached lifecycle')
        verify_session(name,files)
        code=main.read_text('utf8')
        refs=sorted(set(re.findall(r'\bds_sdk::(\w+)',code)))
        require({'lifecycle','runtime'}<=set(refs) and 'DS140 life '+name in code,name+' missing observer')
        uses[name]=refs

    return uses

def runtime_evidence(runtime,manifest,log):
    # Build-time strings are only an instrumentation check. Never satisfy the live gate with them.
    rows={}
    for name,item in manifest['content'].items():
        data=binary(runtime/'consumers'/name/'romfs/nativeNX/plugins'/item['plugin'])
        for event in ('register','tick'):
            require(('DS140 '+event+' '+name).encode() in data,name+' missing '+event+' trace')
        rows[name]='UNOBSERVED'
    events={}
    lives={}
    map_routes={}
    map_mismatches=[]
    if log:
        with log.open('r',encoding='utf8',errors='replace') as source:
            for line in source:
                m=re.search(r'\bDS140 (register|tick) ([a-zA-Z0-9_-]+)(?: actor=([1-9][0-9]*))?',line)
                if m and m[2] in rows:
                    if m[1]=='register':rows[m[2]]='REGISTERED'
                    elif m[3] and rows[m[2]] in ('REGISTERED','TICK_OBSERVED'):rows[m[2]]='TICK_OBSERVED'
                    else:rows[m[2]]='INCOMPLETE_LOG'
                event=re.search(r'\bDS140 (phase_tx|phase_rx|contact|takeover|no_checkpoint|carry|deck_arrival) actor=[1-9][0-9]*',line)
                life=re.search(r'\bDS140 life ([\w-]+) actor=(\d+) generation=(\d+) flags=(\d+) controller=(\d+) local=(\d+)',line)
                if life and int(life[2]) and int(life[3]):
                    counters=lives.setdefault(life[1],{})
                    for bit,key in [(1,'spawn'),(8,'area'),(16,'death'),(32,'destroy'),(64,'control'),(512,'initial')]:
                        if int(life[4])&bit:counters[key]=counters.get(key,0)+1
                route=re.search(r'\bDS142 map quest=(\d+) m89d area=(\d+) original=(\d+) selected=(\d+)',line)
                if route:
                    q,area,original,selected=map(int,route.groups())
                    expected=19 if (q,area,original)==(11023649,0,0) else original
                    label=f'{q}/a{area:02}/{original}->{selected}'
                    map_routes[label]=map_routes.get(label,0)+1
                    if selected!=expected:map_mismatches.append(label)
                if event:events[event[1]]=events.get(event[1],0)+1
    return dict(callbacks=rows,map_routes=map_routes,map_mismatches=map_mismatches,lifecycle=lives,event_counts=events,log=str(log) if log else None)

def check(mods=None,*,building=False,log=None):
    cfg=json.loads((home/'sdk.json').read_text('utf8'))
    runtime=root/cfg['runtime']
    report=verify(runtime,mods)
    report['profile']='dongshu-Frontier SDK'
    diff=report['differences']
    for dst,src in cfg['sources'].items():
        require(sha(home/dst)==sha(root/src),'ABI source drift '+src)
    skills=root/cfg['skills']
    plugin='frontier_skills.nro'
    path='romfs/nativeNX/plugins/'+plugin
    b=binary(skills/path)
    require(sha(skills/path)==cfg['skill_sha256'] and b'dongshu::FrontierSkillsV1' in b and b'dongshu::FrontierHunterV1' in b,'FSK1/FHR1 candidate')
    manifest=json.loads((runtime/'release.json').read_text('utf8'))
    report['variant_manifest']=sha(root/'frontier-monster-runtime/variants.json')
    report['registrations']=registrations(home,root,runtime,manifest)
    frozen=home/'dist'/cfg['version']/'release.json'
    inputs={p.name:sha(p) for p in (home/'src').glob('*.rs')}
    report['sdk_sources']=inputs
    combat=root/'frontier-monster-runtime/combat'
    report['combat_sources']={p.name:sha(p) for p in combat.iterdir() if p.suffix in {'.rs','.toml','.lock'}}
    report['combat_sources']['../map_bgm.rs']=sha(combat.parent/'map_bgm.rs')
    require(cfg.get('consumer_release',cfg['version'])==manifest.get('consumer_release',manifest['release']),'consumer release mismatch')
    if building or not frozen.exists():
        report['combat_source_references']=combat_inputs(root,home,runtime,manifest)
    else:
        saved=json.loads(frozen.read_text('utf8'))
        require(saved['variant_manifest']==report['variant_manifest'],'changed variant catalog')
        require(saved['combat_sources']==report['combat_sources'],'FRT1 source changed since packaging')
        require(saved['sdk_sources']==inputs,'SDK source changed since packaging')
        require(saved['runtime_manifest']==sha(runtime/'release.json'),'runtime manifest changed since packaging')
        for name,digest in saved['archives'].items():
            require(sha(frozen.parent/name)==digest,'changed release '+name)
        report['combat_source_references']=saved['combat_source_references']
    report['runtime_manifest']=sha(runtime/'release.json')
    report['runtime_evidence']=runtime_evidence(runtime,manifest,log)
    diff.extend('map route '+key for key in report['runtime_evidence']['map_mismatches'])
    report['pending'].append('地图日志只证明选曲结果，静音、回家球与重入需双端听测')
    deck=manifest['deck_review']
    path=runtime/'review-only/shantien_deck_11023585.nro'
    require(sha(path)==deck['sha256'] and not deck['mounted'],'deck isolation')
    require(deck['preflight']==sha(root/'shantien/staging/m71-original-stage-input/formal-day-unregistered/preflight-readback.json'),'m71 preflight changed')
    report['deck_review']=dict(deck,has_arrival_trace=b'DS140 deck_arrival' in binary(path))
    if deck['blockers'] or not report['deck_review']['has_arrival_trace']:
        report['pending'].append('m71 未准入，竞技场包不能作为正式甲板转场证据')
    reached=sum(v=='TICK_OBSERVED' for v in report['runtime_evidence']['callbacks'].values())
    report['pending'].append(f'日志确认注册后进入更新 {reached}/{len(manifest["content"])}。分支事件另看 event_counts，不能用注册代替手测。')
    mounted={p.casefold() for p in manifest['providers']}
    for m in manifest['content'].values():
        mounted.update(p.casefold() for p in m['files'])
    files={p.relative_to(skills).as_posix():sha(p) for p in skills.rglob('*') if p.is_file()}
    require(len(files)==36 and not (mounted & {p.casefold() for p in files}),'skill file count or mount overlap')
    bridge=(root/'frontier-monster-runtime/src/lib.rs').read_text('utf8')
    assault=(root/'frontier-skills/batch1-t142/src/assault.rs').read_text('utf8')
    def addr(key):return int(re.search(key+r'\s*:\s*u32\s*=\s*(0x\w+)',bridge)[1],16)
    start,tail=addr('SITE'),addr('CONTINUATION')
    hook=int(re.search(r'base\s*\+\s*(0x\w+)\) as _,normal',assault)[1],16)
    require(start+8==tail==hook and 'base+CONTINUATION' in bridge and 'bx r1' in bridge,'HCM to assault continuation')
    weapon=(home/'src/weapon.rs').read_text('utf8')
    report['weapon']={}
    for name,keys in cfg['weapon'].items():
        require(all('dongshu::'+key in weapon for key in keys),'missing weapon binding '+name)
        if mods:
            hits=list(mods.glob('*/romfs/nativeNX/plugins/'+name))
            report['weapon'][name]=len(hits)
            if len(hits)>1:diff.append('duplicate '+name)
            if hits:
                data=binary(hits[0])
                for key in keys:
                    if ('dongshu::'+key).encode() not in data:diff.append(name+' marker '+key)
    if mods:
        hits=list(mods.glob('*/'+path))
        if len(hits)>1:diff.append('duplicate '+plugin)
        if hits:
            if b'dongshu::FrontierSkillsV1' not in binary(hits[0]):diff.append('installed.missing.FSK1')
            if sha(hits[0])!=cfg['skill_sha256']:diff.append('installed.skill.version')
    report['status']='DIFF' if diff else 'MATCH_CHECKED_FIELDS'
    report['skill_files']=len(files)
    report['pending'].append('HCM 返回点与技能入口相邻，实际跳转、加载顺序与武器联动待双端手测')
    return report

def package():
    cfg=json.loads((home/'sdk.json').read_text('utf8'))
    report=check(building=True)
    require(not report['differences'],report['differences'])
    out=home/'dist'/cfg['version']
    out.mkdir(parents=True,exist_ok=False)
    def archive(name,files):
        with ZipFile(out/name,'w',ZIP_DEFLATED) as z:
            for k,v in files.items():z.writestr(k,v)
        with ZipFile(out/name) as z:
            require(set(z.namelist())==set(files) and all(z.read(k)==v for k,v in files.items()),name)
    dev={p.relative_to(home).as_posix():p.read_bytes() for folder in ['src','include','docs']
         for p in (home/folder).rglob('*') if p.is_file() and p.name!='lib.rs'}
    for k in ['README.md','sdk.json','monsters.json']:dev[k]=(home/k).read_bytes()
    archive('dongshu-Frontier-SDK-'+cfg['version']+'.zip',dev)
    base=root/cfg['skills']
    payload={p.relative_to(base).as_posix():p.read_bytes() for p in base.rglob('*') if p.is_file()}
    payload['gu-mod.json']=json.dumps(dict(version='1.0.0-rc.1',requires=[SDK,FHR],author=cfg['author']),ensure_ascii=False).encode()
    archive('dongshu-Frontier-Skills-FSK1-03d78957.zip',payload)
    src,=(root/cfg['runtime']).glob('GU14-Frontier-Manager-*.zip')
    shutil.copy2(src,out/src.name)
    require(sha(out/src.name)==sha(src),'runtime copy')
    report['archives']={p.name:sha(p) for p in out.glob('*.zip')}
    (out/'release.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8')
    print(report['status'],out,list(report['archives']))

if __name__=='__main__':
    if sys.argv[1:]==['--package']:
        sys.path.insert(0,str(root.parent/'MHF cn/equipment_workshop'))
        import tool_activity
        with tool_activity.job('frontier-sdk','SDK 接口与独立模块交付',caller='Codex'):package()
    else:
        report=check(Path(sys.argv[1]) if len(sys.argv)>1 else None)
        print(json.dumps(report,ensure_ascii=False,indent=2))
        sys.exit(int(bool(report['differences'])))
