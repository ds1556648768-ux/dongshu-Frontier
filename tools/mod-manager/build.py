import re, os, pathlib, subprocess, json, hashlib, zipfile, sys
P=pathlib.Path
here=P(__file__).resolve().parent
root=P(sys.argv[1]) if len(sys.argv)>1 else here.parent
sw=root/'Switch-GU14'
def read(p): return json.loads(p.read_text('utf-8-sig'))
catalog={}
def add(h,src,ver=''):
    old=catalog.setdefault(h,['',''])
    if src and src not in old[0]: old[0]=', '.join(filter(None,[old[0],src]))
    if ver: old[1]=ver
manifest=read(sw/'manifest.json')
for pkg,obj in manifest.items():
    for path,rec in obj['files'].items():
        if path.endswith('.nro'): add(rec['sha256'],obj['filename']+' / '+rec['source'])
for p in sw.glob('*.zip'):
    if p.name in [x['filename'] for x in manifest.values()]: continue
    with zipfile.ZipFile(p) as z:
        for n in z.namelist():
            if n.endswith('.nro'):
                rev=re.search(r'-(R\d+)$',p.stem,re.I)
                add(hashlib.sha256(z.read(n)).hexdigest(),p.name,rev[1] if rev else '')
for p in sorted((root/'群文件').glob('*.zip')):
    if not zipfile.is_zipfile(p): continue
    with zipfile.ZipFile(p) as z:
        for n in z.infolist():
            if not n.filename.lower().endswith('.nro') or n.file_size>32*1024*1024: continue
            b=z.read(n)
            if b[16:20]!=b'NRO0': continue
            h=hashlib.sha256(b).hexdigest()
            v=re.search(r'-(v[0-9]+|beta[0-9.]+|[0-9]+[.][0-9]+)$',p.stem,re.I)
            add(h,'群文件/'+p.name,('包 '+v[1]) if v else '')
for rec in read(root/'sunbreak-hh/dist/R320/manifest.json'):
    if rec['path'].endswith('.nro'): add(rec['after'],'sunbreak-hh/dist/R320','R320 交付')
for path,rec in read(root/'MHGU-1.4-Test/rollback-five-boost-20261219-200349/manifest.json')['files'].items():
    if path.endswith('.nro'): add(rec['after'],'T133 / '+path.split('/')[0],'T133 装机')
add('d7a74afabb61fb6d958138b92a6dceb8d3fcada4b4458710ac758659009d941b','mezeporta','R60')
for p in (root/'MHGU-1.4-Test/Windows-MHGURecomp/mods').glob('*/romfs/nativeNX/plugins/*.nro'):
    h=hashlib.sha256(p.read_bytes()).hexdigest()
    if h not in catalog: add(h,'重编版 / '+p.parents[3].name)
(here/'catalog.tsv').write_text(''.join('\t'.join([h]+v)+'\n' for h,v in sorted(catalog.items())),encoding='utf8')
from packages import compile_packages
compile_packages(root,here,manifest)
print('catalog',len(catalog))
subprocess.run([os.environ['WINDIR']+r'\Microsoft.NET\Framework64\v4.0.30319\csc.exe','/nologo','/target:winexe','/optimize+','/codepage:65001','/out:GU Mod管理器.exe','/resource:catalog.tsv,catalog','/r:System.IO.Compression.dll','/r:System.IO.Compression.FileSystem.dll','/resource:names.tsv,names','/resource:packages.tsv,packages','/r:System.Web.Extensions.dll','Manager.cs','Switch.cs','History.cs','Install.cs','Input.cs','Ids.cs','QuestCategories.cs'],cwd=here,check=True)
