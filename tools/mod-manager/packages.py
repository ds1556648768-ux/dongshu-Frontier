"""Compile known Switch delivery receipts into the manager's read-only index."""
from pathlib import Path, PurePosixPath
import hashlib,json,zipfile,re

def compile_packages(root,here,manifest):
    sw=root/'Switch-GU14'
    mods=root/'MHGU-1.4-Test/Windows-MHGURecomp/mods'
    names={s.split('\t')[0] for s in (here/'names.tsv').read_text('utf-8-sig').splitlines()}
    receipts=json.loads((mods/'zz-dongshu-workshop-edits/gu-workshop-receipt.json').read_text('utf-8-sig'))['files']
    paths={}
    prefix='atmosphere/contents/0100770008DD8000/'
    def register(path,group,h):
        assert path.startswith('romfs/nativeNX/') and '..' not in PurePosixPath(path).parts and not re.search(r'[:\\\t\r\n]',path)
        assert re.fullmatch('[a-f0-9]{64}',h)
        if path in paths and paths[path][0]!=group: raise ValueError('conflicting providers: '+path)
        paths.setdefault(path,(group,set()))[1].add(h)
    for pkg in manifest.values():
        for path,row in pkg['files'].items():
            g=row['source']
            if g.startswith('Forge-'): continue
            if g=='zz-dongshu-workshop-edits':
                rec=receipts[path[len('romfs/nativeNX/'):]]
                assert row['sha256']==rec['out']
                g=rec['provider']
            if path.endswith('/gu_scroll_manager.nro'): g='shared-scroll'
            register(path,g,row['sha256'])
    for z in [*sw.glob('SD-before-Unknown-eye*/*Eye*.zip'),*sw.glob('GU14-Switch-Unknown*.zip'),*sw.glob('*Quest-Trace*.zip')]:
        with zipfile.ZipFile(z) as arc:
            for n in arc.namelist():
                if not n.startswith(prefix) or n.endswith('/'):continue
                p=n[len(prefix):]
                g='quest-trace' if p=='romfs/nativeNX/plugins/zz_quest_trace.nro' else paths[p][0]
                register(p,g,hashlib.sha256(arc.read(n)).hexdigest())
    sdk='0-mhgu-sdk'
    deps={g:set() if g in {sdk,'quest-trace','99-phase-boost'} else {sdk} for g,_ in paths.values()}
    # Derive cross-package map requirements from the actual v203 quest records.
    maps={int(m[1]):g for p,(g,_) in paths.items() if (m:=re.search(r'/arc/stage/m(\d+)d/',p))}
    consumers={}
    relative={p[len('romfs/nativeNX/'):].encode():p for p in paths if not p.endswith('.nro')}
    for obj in manifest.values():
        with zipfile.ZipFile(sw/obj['filename']) as arc:
            for p in obj['files']:
                if p.endswith('.nro'):
                    data=arc.read(prefix+p)
                    assert hashlib.sha256(data).hexdigest() in paths[p][1]
                    for ref in relative:
                        if ref in data:
                            path=relative[ref]
                            if paths[path][0]!=paths[p][0]: consumers.setdefault(path,set()).add(paths[p][0])
                if not p.endswith('.ext'):continue
                b=arc.read(prefix+p)
                assert hashlib.sha256(b).hexdigest() in paths[p][1] and len(b)==369 and b[:8]==bytes.fromhex('00004b4301000000')
                g=paths[p][0]
                if b[20] in maps and maps[b[20]]!=g: deps[g].add(maps[b[20]])
    for w in ['9-dongshu-sunbreak-ls','9-dongshu-sunbreak-hh']:
        deps[w].update(['shared-scroll','9-dongshu-wiredash'])
    deps['9-dongshu-sunbreak-ls'].add('9-dongshu-sunbreak-hh')
    assert all(d<=deps.keys() for d in deps.values())
    assert len(set(p.lower() for p in paths))==len(paths)
    missing={p.stem for p in mods.glob('*/romfs/nativeNX/plugins/*.nro')}|{Path(p).stem for p in paths if p.endswith('.nro')}
    assert not missing-names,missing-names
    print('shared',consumers)
    with (here/'packages.tsv').open('w',encoding='utf8') as out:
        for p,(g,hs) in sorted(paths.items()):
            print(g,p,','.join(sorted(hs)),','.join(sorted(deps[g])),','.join(sorted(consumers.get(p,[]))),sep='\t',file=out)
    print(len(paths),'paths',len(deps),'groups',[(g,d-{sdk}) for g,d in deps.items() if d-{sdk}])
