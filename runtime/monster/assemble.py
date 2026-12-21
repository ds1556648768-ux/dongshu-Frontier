"""Assemble independent service and content releases from reviewed local inputs."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
import json, sys, shutil, re, variants
home=Path(__file__).resolve().parent
root=home.parent
sys.path.insert(0,str(root/'GU共享开发包/monster-audit'))
from fx_audit import sha
from services import FHR, HCM, FRT, SDK, SUPPORT, verify
from contextlib import nullcontext

def write(path, data):
    path.write_text(json.dumps(data,ensure_ascii=False,indent=2)+'\n',encoding='utf8')

def snapshot(folder):
    return {f.relative_to(folder).as_posix():sha(f) for f in sorted(folder.rglob('*')) if f.is_file()}

def assemble(out):
    shared=out/'shared/mods'/SUPPORT
    fhr=root/'frontier-hunter-runtime/dist/world-freeze/v1.15.0'
    with ZipFile(fhr/'GU14-FrontierHunterSupport-T120-v1.15.0-a28b2c39.zip') as z:
        proof=json.loads(z.read('manifest.json'))
        prefix='mods/00-frontier-hunter-support/'
        source=fhr/prefix
        expected={k[len(prefix):]:v['sha256'] for k,v in proof['files'].items() if k.startswith(prefix)}
        if not expected or snapshot(source)!=expected:
            raise ValueError('FHR archive/input disagreement')
        shutil.copytree(source,shared)
    plugins=shared/'romfs/nativeNX/plugins'
    shutil.copy2(home/HCM,plugins/HCM)
    shutil.copy2(home/FRT,plugins/FRT)
    passive={e['package'] for e in json.loads((root/'dongshu-Frontier-SDK/monsters.json').read_text('utf8')) if e.get('package') and e['passive']}
    write(shared/'gu-mod.json',dict(version=out.name,requires=[SDK],
          components={FHR:proof["version"],HCM:"1.1.0",FRT:out.name},provenance={"author":"冻树"}))
    legacy=json.loads((root/'elzelion/build/normal-R31/m16-local-t4-isolated/assembly-readback.json').read_text('utf-8-sig'))
    result=dict(combat_abi=1,registration=1,release=out.name,legacy_hooks=legacy['contact_provider']['client_must_replace_not_co_load'],sdk=proof["target"]["sdk_sha256"],providers=snapshot(shared),content={})
    profiles=variants.load()
    consumers=json.loads((home/'consumers.json').read_text('utf8'))
    if sorted(v[0] for v in consumers)!=sorted(k for k,v in profiles.items() if v['role']=='consumer'):
        raise ValueError('consumer registry disagrees with build variants')
    result['variants']={}
    cfg=json.loads((root/'dongshu-Frontier-SDK/sdk.json').read_text('utf8'))
    if cfg['version']!=out.name:raise ValueError('runtime release mismatch')
    build_version=cfg.get('consumer_release',out.name)
    result['consumer_release']=build_version
    prior=None
    if build_version!=out.name:
        if not re.fullmatch(r'[0-9]+[.][0-9]+[.][0-9]+',build_version):raise ValueError('consumer release')
        previous=home/'dist'/build_version
        baseline=previous/'release.json'
        old=json.loads((root/'dongshu-Frontier-SDK/dist'/build_version/'release.json').read_text('utf8'))
        if sha(baseline)!=old['runtime_manifest']:raise ValueError('changed baseline')
        prior=json.loads(baseline.read_text('utf8'))
        if prior['combat_abi']!=result['combat_abi']:raise ValueError('consumer ABI')

    for name,v in profiles.items():
        if v['version']!=build_version:raise ValueError(name+' build version')
        rec=variants.readback(v)
        result['variants'][name]=rec
    if prior is not None and prior['variants']!=result['variants']:raise ValueError('consumer snapshot changed')
    for row in consumers:
        name, folder, version, plugin, channel = row
        if prior is not None:
            item=prior['content'][name]
            if (item['plugin'],item['version'],item['source'])!=(plugin,version,folder) or channel not in item['requires']:
                raise ValueError(name+' changed configuration')
            src=previous/'consumers'/name
            if snapshot(src)!=item['files']:raise ValueError(name+' changed baseline files')
            shutil.copytree(src,out/'consumers'/name)
            result['content'][name]=item
            continue
        base=root/folder
        dst=out/'consumers'/name
        payload=base/'payload-nativeNX'
        src=payload if payload.is_dir() else base/'romfs/nativeNX'
        if not src.is_dir(): raise ValueError(str(src))
        target=dst/'romfs/nativeNX'
        shutil.copytree(src,target)
        metadata=base/'gu-mod.json'
        meta=json.loads(metadata.read_text("utf-8-sig")) if metadata.is_file() else {}
        meta["version"]=version
        meta["requires"]=list(dict.fromkeys([SDK,FRT,*meta.get("requires",[]),*([channel] if channel else [])]))
        v=profiles[name]
        if v['role']!='consumer' or v['plugin']!=plugin:raise ValueError(name+' incorrect variant')
        meta['frontier_variant']=dict(key=variants.key(v),kinds=v['kinds'],quests=v['quests'])
        shutil.copy2(variants.folder(v)/plugin,target/'plugins'/plugin)
        if b'dongshu::MonsterRegistrationV1/' not in (target/'plugins'/plugin).read_bytes():
            raise ValueError('legacy plugin '+plugin)
        write(dst/'gu-mod.json',meta)
        original=snapshot(src)
        current=snapshot(target)
        changed=sorted(k for k in original.keys()|current.keys() if original.get(k)!=current.get(k))
        if set(changed)-{'plugins/'+plugin}:raise ValueError(changed)
        result['content'][name]=dict(passive=name in passive,source=folder,version=version,plugin=plugin,
            requires=meta["requires"],changed=changed,files=snapshot(dst))
    # Never mount both variants or silently promote the arena bundle to a deck run.
    preview=root/'shantien/staging/m71-original-stage-input/formal-day-unregistered/preflight-readback.json'
    review=json.loads(preview.read_text('utf8'))
    deck=out/'review-only'/'shantien_deck_11023585.nro'
    deck.parent.mkdir()
    for name,v in profiles.items():
        if v['role']=='review':
            shutil.copy2(variants.folder(v)/v['plugin'],deck.parent/v['plugin'])
    result['deck_review']=dict(feature='formal-original-deck',sha256=sha(deck),
        preflight=sha(preview),blockers=review['blocked_by'],mounted=False)
    write(out/'release.json',result)
    with ZipFile(out/f'GU14-Frontier-Runtime-{out.name}.zip','w',ZIP_DEFLATED) as z:
        for f in shared.rglob('*'):
            if f.is_file():z.write(f,f.relative_to(out/'shared').as_posix())
    with ZipFile(out/f'GU14-Frontier-Manager-{out.name}.zip','w',ZIP_DEFLATED) as z:
        for f in shared.rglob('*'):
            if f.is_file():z.write(f,f.relative_to(shared).as_posix())
    info=verify(out,None)
    if info["differences"]:raise ValueError(info["differences"])
    print(info["status"],len(result['content']),out)

if __name__=="__main__":
    workshop=root.parent/'MHF cn/equipment_workshop'
    job=nullcontext()
    if (workshop/'tool_activity.py').exists():
        sys.path.insert(0,str(workshop))
        import tool_activity
        job=tool_activity.job('frontier-services','独立共享依赖与消费包回读',caller='Codex')
    with job:
        if len(sys.argv)!=2 or not re.fullmatch(r'\d+\.\d+\.\d+',sys.argv[1]):raise SystemExit('assemble.py MAJOR.MINOR.PATCH')
        out=home/'dist'/sys.argv[1]
        out.mkdir(exist_ok=False,parents=True)
        assemble(out)
