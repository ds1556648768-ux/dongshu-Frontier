"""GU Frontier return ports. Reuse team profiles, converters and archive readers."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import struct
import sys
import tomllib

HERE = Path(__file__).resolve().parent
GU = HERE.parents[1]


def check(ok, msg):
    if not ok:
        raise ValueError(str(msg))


def load(path):
    return tomllib.loads(path.read_text(encoding="utf-8-sig"))


def show(data):
    print(json.dumps(data, ensure_ascii=False, indent=2))


def catalog(ids, selected, details=False):
    from quest_names import MONSTERS
    root = qc.core.game_root(game)
    if selected:
        check(all(re.fullmatch(r'[0-9]{5}',s) for s in selected),'任务号应为五位数字')
        numbers = sorted(set(selected))
    else:
        index = qc.encounter_catalog(root)
        numbers = set()
        for species in ids:
            check(species in MONSTERS.names, f"任务标签缺少 {species}，请用 --quest")
            for options in index.get(MONSTERS.show(species), {}).values():
                numbers.update(p.name[:5] for p in options.values())
        numbers = sorted(numbers)
    files = {p.stem:p for n in numbers for p in sorted((root/'bin/quests').glob(n+'[dn][012].bin'))}
    check(files and all(any(f.startswith(n) for f in files) for n in numbers), "未找到对应任务文件")
    variants = {}
    phase_proof = {}
    for stem, data in qc.quest_payloads(files, qc.core.ROOT/'cache/quests'):
        q = qc.Quest(data)
        if not any(m[0] in ids for m in q.monsters):
            if selected:
                raise ValueError(f"{stem} 未发现配置的物种，请查变体")
            continue
        row = dict(quest=stem[:5], name=q.texts[0], map=q.map_id, actors=q.monsters,
                   objectives=q.objectives, strength=qc.read(data,0x48), form=data[q.main+0x91])
        key = json.dumps(row, ensure_ascii=False)
        variants.setdefault(key,dict(**row,files=[]))['files'].append(stem)
        if details:
            phase_proof[stem] = dict(decoded_sha256=hashlib.sha256(q.data).hexdigest(),
                fields=q.fields, general=q.general, rewards=q.rewards,
                reward_headers=[h.hex() for h in q.reward_headers],
                actor_slot_bytes=[q.data[o:o+60].hex() for o in q.monster_offsets])
    check(variants, "未命中目标物种")
    if details:
        for row in variants.values():
            row['source_file_details'] = {stem:phase_proof[stem] for stem in row['files']}
    return list(variants.values())



def native_encounter(number):
    """Read actual stock GU spawn slots, exposing instance count separately from species count."""
    from frontier_quest import BOSS_SET, EXT, LINK, MESSAGE, quest_messages
    check(0 < number < 10_000_000, "native stock quest ID required")
    source=romfs/'nativeNX/loc/arc/quest'/f'q{number:07}.arc'
    check(source.is_file(),source)
    raw=source.read_bytes()
    records=list(fm.members(raw))
    ext,=[u() for _,kind,_,_,u in records if kind==EXT]
    qdl,=[u() for _,kind,_,_,u in records if kind==LINK]
    check(struct.unpack_from('<fI',ext)==(203.0,1) and len(ext)>=165 and len(qdl)>=108
          and struct.unpack_from('<I',ext,12)[0]==number,"stock quest layout or identity mismatch")
    result=[]
    for i in range(5):
        species,=struct.unpack_from('<H',ext,100+13*i)
        leaf=qdl[12+20*i:28+20*i].split(bytes(1),1)[0].decode('ascii')
        if not species:
            continue
        matching=[u() for n,kind,_,_,u in records if kind==BOSS_SET and n.rsplit('\\',1)[-1]==leaf]
        check(len(matching)==1 and len(matching[0])>=32,"missing or ambiguous physical boss set")
        slot,heading,*xyz=struct.unpack_from('<I4f',matching[0],12)
        result.append(dict(slot=i,species=species,area=slot,heading_degrees=heading,
                    position=xyz,boss_set=leaf,ext_spawn_record=ext[100+13*i:113+13*i].hex()))
    texts={}
    for n,k,_,_,u in records:
        if k==MESSAGE:
            _,v=quest_messages(u())
            texts[n.split('\\',1)[0]]={"title":v[0],"target":v[4]}
    return dict(quest=number,sha256=hashlib.sha256(raw).hexdigest(),map_raw=ext[20],
                time_minutes=ext[22],carts=ext[23],primary_species=struct.unpack_from('<H',ext,32)[0],
                main_objective_marker=ext[31],texts=texts,instances=result,
                distinct_required_species=sorted({v['species'] for v in result}),
                scope="native EXT/QDL/BOSS_SET structural readback only; not a copied encounter, not registered")

def inventory(ids):
    paths = {}
    for species in ids:
        prefix = f'em{species:03}'
        paths[str(species)] = [str(p) for d in ('emmodel','emmodel-hd') for p in
            sorted((dat/d).glob(prefix+'*.pac')) if re.fullmatch(prefix+r'(?:[_-].*)?\.pac',p.name)]
    return paths


def occupied(tag, project):
    hits = []
    for path in [romfs/'nativeNX/arc/enemy'/f'{tag}.arc',
                 *mods.glob(f'*/romfs/nativeNX/arc/enemy/{tag}.arc')]:
        if path.is_file():
            hits.append(str(path))
    for p in [*(repo/'plugins').glob('*/port.toml'),*GU.glob('*/release/port.toml'),*GU.glob('*/port.toml')]:
        if p.resolve()==(project/'port.toml').resolve():
            continue
        obj = load(p)
        for actor in [obj,*obj.get('entities',{}).values()]:
            if isinstance(actor.get('target'),int) and tag==f"em{actor['target']:03}_{actor.get('target_variant',0):02}":
                hits.append(str(p))
    return hits


def configure(args, ids):
    sid = fm.source_species(args.source)
    check(sid in ids, "PAC 不属于本配置的候选物种")
    check((dat/'emmodel'/f'{args.source}.pac').is_file(),"缺少标准 PAC")
    check(1<=args.target<=255 and 1<=args.variant<=15,"需要独立 GU 变种，不能覆盖原种")
    base = romfs/'nativeNX/arc/enemy'/f'em{args.target:03}_00.arc'
    check(base.is_file(),f"GU 原种未找到 {base}")
    records = catalog([sid],[args.quest])
    tag=f'em{args.target:03}_{args.variant:02}'
    hits=occupied(tag, project)
    check(not hits, f"已有同名资源或登记 {hits}")
    check(args.resources_only or (args.rank is not None and args.hp is not None and 0<=args.rank<12 and args.hp>0),"核对原版 rank 和基础体力")
    check(not project.is_relative_to(repo) and not project.is_relative_to(mods)
          and not project.is_relative_to(romfs) and not project.is_relative_to(game),
          "只允许独立工程目录")
    project.mkdir(parents=True,exist_ok=True)
    port=project/'port.toml'
    check(not args.resources_only or (args.rank is None and args.hp is None), 'resource-only rejects rank/hp')
    with port.open('x',encoding='utf8') as f:
        f.write(f'# Frontier quest {args.quest}; no registration by init\nsource = "{args.source}"\ntarget = {args.target}\n'
                f'target_variant = {args.variant}\n')
        if args.resources_only:
            check(args.rank is None and args.hp is None,"resource-only does not accept unverified combat numbers")
        else:
            f.write(f'\n[combat]\nrank = {args.rank}\nbase_hp = {args.hp}\n')
    actor=fm.actors(port)[0]
    return dict(profile=str(port),tag=actor.tag,species=actor.species,source_tasks=records,
                note="登记只查本机已有清单和 ARC，未占号。多实体按团队 entities 配置，双同种需核实两个出生槽。")


def roster(ids):
    actors=fm.actors(project/'port.toml')
    check(fm.source_species(actors[0].profile['source']) in ids,"主物种与配置不符")
    for a in actors:
        check((dat/'emmodel'/(a.profile['source']+'.pac')).is_file(),a.profile['source'])
    return actors


def manifests(actors):
    ids = fm.material_ids((project/'materials.json').read_bytes()) if (project/'materials.json').exists() else set()
    target=[a.species for a in actors]
    if (project/'rewards.json').exists():
        fm.reward_manifest((project/'rewards.json').read_bytes(),target,ids)
    config=json.loads((project/'quest.json').read_bytes())
    area=config['quests'][0].get('required_map',16)
    icon=10000+fm.source_species(actors[0].profile['source'])
    _, raw=fm.quest_data(config,target[0] if len(target)==1 else target,icon,area,ids)
    return json.loads(raw)


def read_arc(path, tag):
    entries={}
    cmd=None
    for name,kind,_,_,unpack in fm.members(path.read_bytes()):
        key=(name.replace(tag,'<actor>'),kind)
        check(key not in entries,f"重复成员 {name}")
        raw=unpack()
        entries[key]=hashlib.sha256(raw).digest()
        if name==rf'enemy\cmd_tbl\{tag}_cmdtbl' and kind==0x3AABBA02:
            cmd=raw
    return entries,cmd


def compare(a, folder, full, native=None):
    tag=a.tag
    base=f"em{a.profile['target']:03}_00"
    original=romfs/'nativeNX/arc/enemy'/f'{base}.arc'
    other,cmd=read_arc(folder/f'{tag}.arc',tag)
    result=dict(tag=tag,species=a.species,base=base,converted=len(other),cmd_bytes=len(cmd or b''))
    if original.exists():
        old,_=read_arc(original,base)
        same=sum(old[k]==other[k] for k in old.keys() & other.keys())
        result.update(stock=len(old),identical=same,changed=len(old.keys() & other.keys())-same,
                      added=len(other.keys()-old.keys()),stock_only=len(old.keys()-other.keys()))
        if full:
            result['differences']=[(name,hex(kind),'changed' if (name,kind) in old else 'added')
                for (name,kind),v in other.items() if old.get((name,kind))!=v]
    else:
        result['stock']='无同号 GU 原种 ARC，需单独确认供体'
    if native is None:
        return result
    emc=native/'enemy'/tag/'main.emc'
    check(cmd and emc.read_bytes()==cmd,f'{tag} ARC 命令与 main.emc 不匹配')
    return result


def inspect(args, actors):
    native=overlay/'romfs/nativeNX'
    expected=manifests(actors)
    name=project.name.split('-',1)[-1].replace('-','_')
    manifest=native/'table/quest'/f'{name}.json'
    check(json.loads(manifest.read_bytes())==expected,f'实包任务清单不一致 {manifest}')
    nro=native/'plugins'/(project.name.replace('-','_')+'.nro')
    check(nro.read_bytes()[16:20]==b'NRO0',nro)
    for q in expected:
        path=native/'loc/arc/quest'/f"q{q['quest_id']:07}.arc"
        check(list(fm.members(path.read_bytes())),path)
    area=expected[0].get('required_map',16)
    roots=[romfs/'nativeNX',*mods.glob('*/romfs/nativeNX')]
    return dict(actors=[compare(a,native/'arc/enemy',args.full,native) for a in actors],
                quests=[q['quest_id'] for q in expected],map=area,
                map_files=[str(p) for root in roots for p in (root/'arc/stage').glob(f'm{area:02}[dn]/a01.arc')],
                behavior_extension=behavior(),plugin=str(nro),
                scope="仅静态核对，区域文件不代表已注册，相同成员不证明骨架可互换，未验证实战")


def behavior():
    src=project/'assets/src/main.rs'
    return src.exists() and bool(re.search(r'behavior\s*:\s*Some\s*\(',src.read_text(encoding='utf8')))


def build(args, actors):
    out=args.out.resolve()
    check(not any(out.is_relative_to(x) for x in (repo,romfs,mods,game,project/'assets',project/'src'))
          and out!=project and not out.exists(),'输出须为全新独立目录')
    check(not any(project.is_relative_to(x) for x in (repo,game,mods,romfs)),'参考工程只读，请使用独立工程')
    check(vita.is_file(),vita)
    if args.mode=='package':
        check((project/'package.py').is_file(),'需要独立工程的 package.py')
        manifests(actors)
        check(behavior(),"未发现插件 behavior 扩展，请核对 assets/src/main.rs")
        cmd=[sys.executable,'-B',str(project/'package.py'),str(romfs),'--dat',str(dat),'--vita',str(vita),
             '--python',sys.executable,'--output',str(out)]
    else:
        if args.mode=='resources':
            manifest=repo/'tools/mhfz-monster-port/Cargo.toml'
        else:
            check(behavior(),'需要物种 assets 的 behavior 扩展')
            manifest=project/'assets/Cargo.toml'
        check(manifest.is_file(),manifest)
        cmd=['cargo','run',*(['--locked'] if (manifest.parent/'Cargo.lock').exists() else []),'--release','--manifest-path',str(manifest),'--',
             '--profile',str(project/'port.toml'),'--dat',str(dat),'--romfs',str(romfs),
             '--vita',str(vita),'--output',str(out/(actors[0].tag+'.arc'))]
    env=dict(os.environ,MHFZ_PYTHON=sys.executable,CARGO_TARGET_DIR=str(project/'target'),PYTHONUTF8='1')
    if 'toolchain' in paths:
        tc=locate('toolchain')
        env.update(CARGO_HOME=str(tc/'cargo'),RUSTUP_HOME=str(tc/'rustup'),
                   RUSTUP_TOOLCHAIN=paths['rust'],PATH=str(tc/'cargo/bin')+os.pathsep+env['PATH'])
    if args.cargo_home is not None:
        home = args.cargo_home.resolve()
        check(home.is_dir(), f"missing Cargo home {home}")
        env["CARGO_HOME"] = str(home)
    needs=[x for x in (['cargo','cargo-forge'] if args.mode=='package' else ['cargo'])
           if not shutil.which(x,path=env['PATH'])]
    # CreateProcess on Windows uses the caller's search path to locate the
    # executable before passing the child environment (not env['PATH']).
    if cmd[0] == 'cargo':
        cmd[0] = shutil.which('cargo',path=env['PATH']) or cmd[0]
    if args.execute:
        check(not needs,f"构建工具未就绪 {needs}")
        if args.mode!='package':
            out.mkdir(parents=True)
        subprocess.run(cmd,check=True,cwd=project,env=env)
        if args.mode=='package':
            return inspect(args,actors)
        for a in actors:
            check((out/(a.tag+'.arc')).is_file() and (out/(a.tag+'.bindings.rs')).is_file(),a.tag)
    return dict(command=subprocess.list2cmdline(cmd),executed=args.execute,mode=args.mode,missing_tools=needs,
                actors=[compare(a,out,args.full) for a in actors] if args.execute else [],
                note="resources 仅资源，behavior 需核对源脚本及真实执行；封包后需独立核实注册和引用")


def main(args):
    ids=cfg['species']
    if args.mode=='discover':
        return dict(pacs=inventory(ids),scope="指定任务" if args.quest else "工坊任务索引及命中任务全部昼夜文件",
                    tasks=catalog(ids,args.quest,args.details))
    if args.mode=='native-donor':
        return native_encounter(args.native_quest)
    if args.mode=='init':
        return configure(args,ids)
    actors=roster(ids)
    if args.mode=='inspect':
        return inspect(args,actors)
    return build(args,actors)


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('profile',type=Path)
    parser.add_argument('--project',type=Path)
    parser.add_argument('--overlay',type=Path)
    parser.add_argument('--cargo-home',type=Path,help='override the local dependency cache without changing the toolchain or lock')
    sub=parser.add_subparsers(dest='mode',required=True)
    find=sub.add_parser('discover')
    find.add_argument('--quest',action='append')
    find.add_argument('--details',action='store_true', help='Report per-file time, size, reward lanes and exact actor records via the existing workshop reader')
    donor=sub.add_parser('native-donor')
    donor.add_argument('--native-quest',type=int,required=True)
    init=sub.add_parser('init')
    for key in ['quest','source','target','variant','rank','hp']:
        init.add_argument('--'+key,required=key not in ('rank','hp'),type=str if key in ('quest','source') else int)
    init.add_argument('--resources-only',action='store_true',help='initialise unregistered geometry/audio assets only; do not guess combat rank or HP')
    for mode in ['resources','behavior','package','inspect']:
        p=sub.add_parser(mode)
        p.add_argument('--full',action='store_true')
        if mode!='inspect':
            p.add_argument('--out',type=Path,required=True)
            p.add_argument('--execute',action='store_true')
    args=parser.parse_args()
    cfg=load(args.profile)
    paths=load(HERE/'paths.toml')
    def locate(key):
        return (GU/paths[key]).resolve()
    repo,game,romfs,mods,vita,workshop=map(locate,['repo','game','romfs','mods','vita','workshop'])
    dat=game/'dat'
    def location(key):
        value=getattr(args,key)
        return value.resolve() if value else (GU/cfg[key]).resolve() if key in cfg else None
    project=location('project')
    overlay=location('overlay') if args.mode=='inspect' else getattr(args,'out',None)
    if overlay:overlay=overlay.resolve()
    sys.path[:0]=[str(repo/'tools'),str(workshop)]
    import frontier_monster as fm
    import quest_core as qc
    from tool_activity import job
    try:
        with job('senyu',args.mode,1,caller=os.getenv('WORKSHOP_CALLER','Codex')) as progress:
            check(args.mode in ('discover','native-donor') or project is not None,'需要 --project')
            check(args.mode!='inspect' or overlay is not None,'需要 --overlay')
            show(main(args))
            progress.update(done=1)
    except (OSError,ValueError,KeyError,subprocess.CalledProcessError) as e:
        raise SystemExit(str(e))

