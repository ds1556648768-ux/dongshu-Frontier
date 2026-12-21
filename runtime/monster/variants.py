"""Build independent ARM32 consumers. Registration slots come from reviewed profiles."""
from pathlib import Path
import argparse, concurrent.futures, hashlib, json, os, re, subprocess, sys, tomllib
HOME=Path(__file__).resolve().parent
ROOT=HOME.parent
TARGET='armv7a-none-eabi'
def sha(p):
    return hashlib.sha256(p.read_bytes()).hexdigest()
def key(row):
    raw=json.dumps(row,sort_keys=True,separators=(',',':')).encode()
    return hashlib.sha256(raw).hexdigest()[:20]
def folder(row):
    return HOME/'target/v'/key(row)
def load():
    rows=json.loads((HOME/'variants.json').read_text('utf8'))
    seen={}
    if not rows:raise ValueError('empty build catalog')
    for row in rows:
        if row['role'] not in ('host','review','consumer'):raise ValueError(row['role'])
        if row['role']!='host' and not row['plugin'].endswith('.nro'):raise ValueError(row['id'])
        if len(set(row['kinds']))!=len(row['kinds']) or len(set(row['quests']))!=len(row['quests']):raise ValueError('duplicate slot '+row['id'])
        for field in ('id','plugin'):
            value=row.get(field)
            if not value and field=='plugin':continue
            if not re.fullmatch('[A-Za-z0-9_.-]+',value) or value in ('.','..'):raise ValueError(field)
            k=(field,value.casefold())
            if k in seen:raise ValueError('duplicate '+field+' '+value)
            seen[k]=row['id']
        project=(ROOT/row['root']).resolve()
        if not project.is_relative_to(ROOT) or not (project/'Cargo.toml').is_file():raise ValueError(project)
        if row['target']!=TARGET:raise ValueError('unsupported target')
        if any(not re.fullmatch('[A-Z][A-Z0-9_]*',v) or v.startswith(('CARGO','RUST','DS_')) or v in ('PATH','COMSPEC','SYSTEMROOT') for v in row['env']):raise ValueError('invalid build parameter')
        if row['role']=='consumer' and (not row['kinds'] or not row['quests'] or not row['plugin']):raise ValueError(row['id'])
        for kind in row['kinds']:
            if not 0<kind<4096 or kind%256==0:raise ValueError(kind)
        if row['role']!='consumer':continue
        for field in ('kinds','quests'):
            for value in row[field]:
                k=(field,value)
                if k in seen:raise ValueError(f'{field} {value}: {seen[k]} / {row["id"]}')
                seen[k]=row['id']
    return {r['id']:r for r in rows}
def readback(row):
    dest=folder(row)
    report=json.loads((dest/'receipt.json').read_text('utf8'))
    required={report['dep'],str(Path(report['dep']).with_suffix('.so')).replace(chr(92),'/')}
    if row['plugin']:required.add(row['plugin'])
    if required!=set(report['files']):raise ValueError(row['id']+' incomplete artifacts')
    if report['profile']!=row or report['key']!=key(row):raise ValueError(row['id']+' variant')
    for name,digest in report['files'].items():
        if sha(dest/name)!=digest:raise ValueError(row['id']+' stale '+name)
    return report
def build(row,env_keys):
    cd=ROOT/row['root']
    manifest=tomllib.loads((cd/'Cargo.toml').read_text('utf8'))
    crate=manifest['lib'].get('name',manifest['package']['name'].replace('-','_'))
    dst=folder(row)
    dst.mkdir(parents=True,exist_ok=True)
    env={k:v for k,v in os.environ.items() if k not in env_keys}
    env.update(row['env'])
    env.update(CARGO_TARGET_DIR=str(dst),DS_VARIANT_KEY=key(row),DS_VARIANT_KINDS=','.join(map(str,row['kinds'])))
    args=['cargo']
    if row['plugin']:args+=['-Zjson-target-spec']
    else:args+=['--config','unstable.json-target-spec=true','--config','unstable.build-std=["core","alloc"]','--config','unstable.build-std-features=["compiler-builtins-mem"]']
    args+=['build','--offline','--locked','--release','--quiet','-j','3']
    if not row['plugin']:args+=['--target',str(ROOT/'toolchain/forge-check/armv7a-none-eabi.json')]
    if row['feature']:args+=['--features',row['feature']]
    path=dst/TARGET/'release'/('lib'+crate)
    so=path.with_suffix('.so')
    dep=path.with_suffix('.d')
    files=[so,dep]
    with (dst/'build.log').open('wb') as log:
        subprocess.run(args,env=env,cwd=cd,stdout=log,stderr=subprocess.STDOUT,check=True)
        if row['plugin']:
            nro=dst/row['plugin']
            subprocess.run([str(ROOT/'toolchain/pack/target/release/gu-pack.exe'),str(so),str(nro)],cwd=cd,env=env,stdout=log,stderr=subprocess.STDOUT,check=True)
            files.append(nro)
    if not (cd/'src/lib.rs').resolve() in {Path(x).resolve() for x in dep.read_text('utf8').splitlines()[0].split() if x.endswith('.rs')}:raise ValueError('wrong depfile '+row['id'])
    proof=dict(profile=row,key=key(row),dep=dep.relative_to(dst).as_posix(),files={f.relative_to(dst).as_posix():sha(f) for f in files})
    tmp=dst/'receipt.tmp'
    tmp.write_text(json.dumps(proof,indent=2),encoding='utf8')
    tmp.replace(dst/'receipt.json')
    print('OK',row['id'],key(row),flush=True)
if __name__=='__main__':
    ap=argparse.ArgumentParser()
    ap.add_argument('--only',nargs='*')
    opts=ap.parse_args()
    rows=load()
    keys=set().union(*(r['env'].keys() for r in rows.values()))
    selected=list(rows.values())
    if opts.only:
        selected=[]
        for name in opts.only:
            hits=[r for r in rows.values() if name.replace(chr(92),'/').casefold() in [r['id'].casefold(),r['root'].casefold()]]
            if not hits:raise SystemExit('unknown variant '+name)
            selected.extend(r for r in hits if r not in selected)
    sys.path.insert(0,str(ROOT.parent/'MHF cn/equipment_workshop'))
    import tool_activity
    failed=[]
    with tool_activity.job('gu-variants','独立个体编译与产物登记',caller='Codex'), concurrent.futures.ThreadPoolExecutor(max_workers=3) as pool:
        jobs={pool.submit(build,row,keys):row for row in selected}
        for job in concurrent.futures.as_completed(jobs):
            try:job.result()
            except Exception as e:
                row=jobs[job];failed.append(row['id'])
                print('FAIL',row['id'],folder(row),str(e)[:210],flush=True)
        if failed:raise SystemExit('failed '+','.join(failed))
