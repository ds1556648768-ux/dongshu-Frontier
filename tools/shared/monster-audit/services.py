"""Inspect packaged services, consumers and optional installed overlays without loading code."""
from pathlib import Path
import json,struct,re,hashlib
from zipfile import ZipFile
from fx_audit import sha

FHR='frontier_hunter_runtime.nro'
HCM='frontier_contact_runtime.nro'
FRT='frontier_combat_runtime.nro'
COMBAT=b'dongshu::RuntimeV1'
COMBAT_OWNER=b'FRT1 duplicate provider'
SDK='mhgu-sdk.nro'
SUPPORT='00-frontier-monster-runtime'
CONTACT=(b'GUHunterContactV1',b'GUContactCoordinatorV1')
HUNTER=b'dongshu::FrontierHunterV1'
OWNER=b'HCM1/HQC1 conflict'

def binary(path):
    b=path.read_bytes()
    if b[16:20]!=b'NRO0' or struct.unpack_from('<I',b,24)[0]!=len(b):
        raise ValueError("invalid NRO "+str(path))
    return b

def verify(out,mods):
    r=json.loads((out/'release.json').read_text('utf8'))
    diffs=[]
    pending=['静态标记不能证明注册顺序、实际结算、主控切换和重接']
    def check(label,ok):
        if not ok:diffs.append(label)
    def listed(folder,hashes):
        actual={p.relative_to(folder).as_posix():sha(p) for p in folder.rglob('*') if p.is_file()}
        check(folder.name+'.manifest',actual==hashes)
    folder=out/'shared/mods'/SUPPORT
    listed(folder,r["providers"])
    plugins=folder/'romfs/nativeNX/plugins'
    hcm=binary(plugins/HCM)
    fhr=binary(plugins/FHR)
    check("provider.HCM1/HQC1",all(s in hcm for s in (*CONTACT,OWNER)))
    check("provider.FHR1",HUNTER in fhr)
    has_combat=r.get('combat_abi')==1
    if has_combat:
        rt=binary(plugins/FRT)
        version=r['release']
        check('provider.FRT1',all(k in rt for k in [COMBAT,COMBAT_OWNER,HUNTER,('GU-Mod-Provenance:v1|frontier-combat-runtime|'+version+'|').encode()]))
        if version=='1.4.2':
            check('provider.map.resolver',b'DS142 map quest=' in rt and b'DS142 map resolver install requested' in rt)
        check('provider.singleton',all(COMBAT_OWNER not in data for data in (hcm,fhr)))
        check('provider.FRT1.version',json.loads((folder/'gu-mod.json').read_text('utf8'))['components'].get(FRT)==version)
        for service in set(re.findall(rb'dongshu::Frontier[A-Za-z0-9_]+',rt)):
            check('provider.FHR link '+service.decode(),service in fhr)
    check("provider.sdk",json.loads((folder/'gu-mod.json').read_text('utf8'))['requires']==[SDK])
    archive=next(out.glob('GU14-Frontier-Runtime-*.zip'),None)
    if not archive:raise ValueError("missing dependency archive")
    with ZipFile(archive) as z:
        check("shared.zip",len(z.namelist())==len(r['providers']) and
              {k:hashlib.sha256(z.read('mods/'+SUPPORT+'/'+k)).hexdigest()
               for k in r['providers']}==r['providers'])
    if 'release' in r:
        with ZipFile(out/f"GU14-Frontier-Manager-{r['release']}.zip") as z:
            check("manager.zip",len(z.namelist())==len(r['providers']) and
              {k:hashlib.sha256(z.read(k)).hexdigest() for k in r['providers']}==r['providers'])
        registry=json.loads((out.parent.parent/'consumers.json').read_text("utf8")) if (out.parent.parent/'consumers.json').exists() else []
        if registry:
            check('inventory',set(r["content"])=={row[0] for row in registry})
            for name,_,_,plugin,channel in registry:
                item=r["content"].get(name,{})
                check(name+'.configured',item.get('plugin')==plugin and channel in item.get('requires',[]))
    mounts={k.casefold():SUPPORT for k in r['providers'] if k.startswith('romfs/')}
    clients={}
    available={SDK,HCM,FHR}
    if has_combat:available.add(FRT)
    for name,entry in r["content"].items():
        consumer=out/'consumers'/name
        listed(consumer,entry["files"])
        for path in entry["files"]:
            if not path.startswith('romfs/'):continue
            prior=mounts.setdefault(path.casefold(),name)
            check('overlap '+prior+' '+name+' '+path,prior==name)
        meta=json.loads((consumer/'gu-mod.json').read_text('utf8'))
        check(name+'.requires',meta['requires']==entry['requires'] and meta['version']==entry['version'])
        pn=consumer/'romfs/nativeNX/plugins'
        for p in pn.glob("*.nro"):
            check("duplicate "+p.name,p.name not in available)
            available.add(p.name)
            b=binary(p)
            check(name+'.embedded_owner',OWNER not in b and sha(p) not in r.get('legacy_hooks',[]))
            if has_combat:check(name+'.duplicate.FRT1',COMBAT_OWNER not in b)
            if p.name!=entry['plugin']:continue
            if r.get("registration")==1:
                expected=b"CONTACT" if HCM in meta['requires'] else b"HUNTER"
                check(name+".registration",set(re.findall(rb"dongshu::MonsterRegistrationV1/(HUNTER|CONTACT|CUSTOM)",b))=={expected})
            if has_combat:check(name+'.FRT1',COMBAT in b and FRT in meta['requires'])
            markers=set(re.findall(rb'dongshu::Frontier[A-Za-z0-9_]+',b))
            missing=[key.decode() for key in markers if key not in fhr]
            check(name+'.FHR1 '+str(missing),not missing)
            contact=any(s in b for s in CONTACT)
            if contact:
                check(name+'.contact',all(s in b for s in CONTACT) and HCM in meta['requires'])
            if markers:check(name+'.FHR1.declaration',FHR in meta['requires'])
            if HCM in meta['requires']:check(name+'.HCM1.consumer',contact)
            relay=has_combat and entry.get('passive') and COMBAT in b and HUNTER in rt
            if FHR in meta['requires'] and not markers and not relay:
                if 'release' in r:diffs.append(name+'.FHR1.consumer')
                pending.append(name+' 声明 FHR 但当前构建未见直接调用标记')
            clients[name]=dict(plugin=p.name,contact=contact,hunter_markers=len(markers))
        check(name+'.primary',name in clients)
    for name,entry in r['content'].items():
        check(name+'.unresolved',set(entry['requires'])<=available)
    variants=r.get('variants',{})
    def slots(paths):
        ids=set()
        quests=set()
        for path in paths:
            em=re.search(r'/arc/enemy/em(\d+)_(\d+)\.arc$',path,re.I)
            if em:ids.add(int(em[1])+256*int(em[2]))
            q=re.search(r'/quest/q(\d+)\.arc$',path,re.I)
            if q:quests.add(int(q[1]))
        return sorted(ids),sorted(quests)
    if variants:
        check('variants.inventory',{n for n,v in variants.items() if v['profile']['role']=='consumer'}==set(r['content']))
        occupied={}
        for name,rec in variants.items():
            cfg=rec['profile']
            key=hashlib.sha256(json.dumps(cfg,sort_keys=True,separators=(',',':')).encode()).hexdigest()[:20]
            check(name+'.identity',rec['key']==key and cfg['id']==name and cfg['version']==r.get('consumer_release',r['release']))
            check(name+'.isolated',occupied.setdefault(('key',key),name)==name)
            if cfg['role']=='host':continue
            plugin=cfg['plugin']
            if cfg['role']=='review':
                path=out/'review-only'/plugin
            else:
                data=r['content'][name]
                check(name+'.slots',slots(data['files'])==(cfg['kinds'],cfg['quests']))
                for field in ('kinds','quests'):
                    for id_ in cfg[field]:
                        old=occupied.setdefault((field,id_),name)
                        check(f'{field} {id_} {old} {name}',old==name)
                folder=out/'consumers'/name
                info=json.loads((folder/'gu-mod.json').read_text('utf8'))
                check(name+'.variant',info.get('frontier_variant')==dict(key=key,kinds=cfg['kinds'],quests=cfg['quests']))
                path=folder/'romfs/nativeNX/plugins'/plugin
                check(name+'.plugin',plugin==data['plugin'])
            check(name+'.artifact',sha(path)==rec['files'][plugin])
            data=binary(path)
            if cfg['role']=='consumer' or b'dongshu::MonsterRegistrationV1/' in data:
                check(name+'.compiled_variant',key.encode() in data)
            else:
                pending.append(name+' 未开放注册，仅校验离线产物和配置')
    live={}
    if mods:
        if not mods.is_dir():raise ValueError("invalid mods root")
        nros=list(mods.glob("*/romfs/nativeNX/plugins/*.nro"))
        for required in ([FHR,HCM,SDK,FRT] if has_combat else [FHR,HCM,SDK]):
            found=[p for p in nros if p.name.casefold()==required.casefold()]
            live[required]=[str(p.relative_to(mods)) for p in found]
            check('installed.count.'+required,len(found)==1)
            if len(found)==1:
                expected=r['sdk'] if required==SDK else sha(plugins/required)
                check('installed.hash.'+required,sha(found[0])==expected)
                if required!=SDK:
                    check('installed.provider_folder.'+required,found[0].parents[3].name==SUPPORT)
        for p in nros:
            digest=sha(p)
            if has_combat and p.name!=FRT and COMBAT_OWNER in p.read_bytes():
                diffs.append('installed.duplicate.FRT1.'+str(p.relative_to(mods)))
            if p.name!=FHR and digest==r['providers']['romfs/nativeNX/plugins/'+FHR]:
                diffs.append('installed.renamed_fhr.'+str(p.relative_to(mods)))
            if p.name!=HCM and (OWNER in p.read_bytes() or digest in r.get('legacy_hooks',[])):
                diffs.append('installed.legacy_owner.'+str(p.relative_to(mods)))
        for key,expected in r["providers"].items():
            if not key.endswith('.arc'):continue
            copies=list(mods.glob("*/"+key))
            check("installed.resource."+key,len(copies)==1 and sha(copies[0])==expected
                  and copies[0]==mods/SUPPORT/key)
        for name,item in clients.items():
            p=item['plugin']
            owners=[x for x in nros if x.name==p]
            if owners:
                check('installed.consumer.'+name,len(owners)==1 and sha(owners[0])==
                      sha(out/'consumers'/name/'romfs/nativeNX/plugins'/p))
        if variants:
            mounted={}
            for path in nros:
                content=path.read_bytes()
                for name,v in variants.items():
                    if v['key'].encode() in content or (v['profile']['role']=='review' and hashlib.sha256(content).hexdigest()==v['files'].get(v['profile']['plugin'])):
                        check('installed.variant.'+str(path.relative_to(mods)),v['profile']['role']=='consumer' and
                              path.parents[3].name==name and path.name==v['profile']['plugin'])
                        mounted[name]=path.parents[3]
            for name,folder in mounted.items():
                if name not in r['content']:continue
                for path,digest in r['content'][name]['files'].items():
                    if not path.startswith('romfs/'):continue
                    actual=folder/path
                    check('installed.file.'+name+'/'+path,actual.is_file() and sha(actual)==digest)
                    copies=list(mods.glob('*/'+path))
                    check('installed.mount.'+path,len(copies)==1 and copies[0]==actual)
            for spec in ('*/romfs/nativeNX/arc/enemy/em*.arc','*/romfs/nativeNX/loc/arc/quest/q*.arc'):
                for item in mods.glob(spec):
                    rel=item.relative_to(mods)
                    kinds,quests=slots([rel.as_posix()])
                    for field,nums in [('kinds',kinds),('quests',quests)]:
                        for num in nums:
                            owner=occupied.get((field,num))
                            if owner in mounted:check('installed.slot.'+rel.as_posix(),owner==rel.parts[0])
    return dict(profile='shared-services',status='DIFF' if diffs else 'MATCH_CHECKED_FIELDS',
                consumers=clients,installed=live,differences=diffs,pending=pending)
