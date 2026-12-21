"""Build isolated GU calibration candidates from project sources. Never installs."""
from pathlib import Path as P
import re,shutil,os,subprocess as sp,json,sys,struct
OUT=P(__file__).resolve().parent
ROOT=OUT.parents[1]
sys.path.insert(0,str(ROOT/'equipment_workshop'))
import tool_activity
config=json.loads((ROOT/'equipment_workshop/gu_balance.json').read_text('utf-8-sig'))
projects={11900132:'ice-fatalis/ordinary-plugin',11023626:'elzelion/normal-R31/source',11023605:'unknown-23605/plugin',11055531:'mi-ru/plugin',11021988:'odibatorasu/plugin'}
def snapshot(rel):
    src=ROOT/rel
    dst=OUT/'work'/rel
    for f in src.rglob('*'):
        r=f.relative_to(src)
        if r.parts[0] in ('target','bgm-tool','.git') or not f.is_file():continue
        g=dst/r
        g.parent.mkdir(exist_ok=True,parents=True)
        if f.suffix not in ('.rs','.toml'):
            shutil.copyfile(f,g)
            continue
        s=f.read_text('utf-8')
        def patch(m):
            p=(f.parent/m[1]).resolve()
            if p.is_relative_to(src) or not p.exists() or m[1]=='../ordinary-combat':return m[0]
            return '"'+p.as_posix()+'"'
        s=re.sub(r'"(\.\./[^"\n]+)"',patch,s)
        g.write_text(s,'utf-8')
    return dst
def edit(f,a,b):
    s=f.read_text('utf-8')
    if a not in s:raise ValueError((f,a))
    f.write_text(s.replace(a,b),'utf-8')
def build(q):
    name,t,h,a,_=next(x for x in config['targets'] if x[-1]==q)
    tier=config['tiers'][t-1]
    lo,hi,d=tier[2:5]
    dst=snapshot(projects[q])
    lib=dst/'src/lib.rs'
    diff=dst/'src/difficulty.rs'
    if q==11900132:
        body=snapshot('ice-fatalis/ordinary-combat')
        for f in (body/'src').rglob('*.rs'):
            s=f.read_text('utf-8')
            if '-6.8)' not in s:continue
            s=s.replace('(c.attack_rate()-6.8).abs()<0.0001','(c.attack_rate().is_finite() && c.attack_rate()>0.)')
            s=s.replace('(c.attack_rate()-6.8).abs()>0.0001','c.attack_rate()<=0.')
            s=s.replace('(rate-6.8).abs()<0.0001','rate.is_finite()&&rate>0.')
            assert '-6.8)' not in s
            f.write_text(s,'utf-8')
        ground=body/'src/gu_ground.rs'
        edit(ground,'max==SOURCE_HUNT_HP&&hp<=EMD118_HP','hp>0 && hp<=max && u64::from(hp)*u64::from(SOURCE_HUNT_HP)<=u64::from(max)*u64::from(EMD118_HP)')
        edit(ground,'if max==SOURCE_HUNT_HP && next.source()', 'if hp>0 && hp<=max && next.source()')
        edit(ground,'first_hp_rewrite(hp as i32,','first_hp_rewrite((u64::from(hp)*u64::from(SOURCE_HUNT_HP)).div_ceil(u64::from(max)) as i32,')
        edit(ground,'Apply the source\'s absolute thresholds to actual GU HP in this quest.', 'Map live HP to source units, rounding up to preserve the inclusive cutoff.')
        s=lib.read_text('utf-8')
        edit(lib,s[s.index('extern "C" fn source_defense'):s.index('extern "C" fn bind()')],'')
        edit(lib,'attack_rate_bonus:Some(source_defense),','')
    if q==11023626:
        s=lib.read_text('utf-8')
        edit(lib,s[s.index('const TEMPLATE_ATTACK_RATE'):s.index('fn scope(ctx:')],'fn valid_rate(ctx:&MonsterContext)->bool {let r=ctx.attack_rate(); r.is_finite() && r>0.}\\n'.replace('\\n',chr(10)))
        edit(lib,'attack_rate_bonus:Some(attack_rate_bonus),','')
        edit(lib,'refresh_template_rate(ctx);','')
        edit(lib,'(ctx.attack_rate()-SOURCE_ATTACK_RATE).abs()<0.0001','valid_rate(ctx)')
        edit(lib,'(ctx.attack_rate()-SOURCE_ATTACK_RATE).abs()>=0.0001','!valid_rate(ctx)')
        edit(lib,'let expected=SOURCE_ATTACK_RATE;','')
        edit(lib,'(rate-expected).abs()<0.0001','rate>0.')
        assert 'SOURCE_ATTACK_RATE' not in lib.read_text('utf-8')
        edit(dst/'src/entry.rs','PRIVATE_ENTRY:u32=12036260;',f'PRIVATE_ENTRY:u32={q};')
    if q==11023605:
        s=diff.read_text('utf-8')
        def curve(data,x,y):
            return '['+', '.join(f'{x+(v-data[0])*(y-x)/(data[-1]-data[0]):.6f}' for v in data)+']'
        atk=curve([20,22,26,28,30,34,40,52],lo,a)
        defense=curve([26,24,22,18,16,14,10,5],.8,d)
        edit(diff,s[s.index('// FZ'):s.index('const GU_ATTACK')],f'const ATTACK: [f32; 8] = {atk};\nconst DEFENSE: [f32; 8] = {defense};\n')
        edit(diff,'GU_ATTACK: f32 = 12.8','GU_ATTACK: f32 = 14.0')
        edit(dst/'src/tower_cart.rs','[u32; 2] = [11023605, 11055531]','[u32; 1] = [11023605]')
    if q==11055531:
        edit(diff,'GU_ATTACK: f32 = 11.6','GU_ATTACK: f32 = 14.0')
        edit(diff,'GU_DAMAGE_TAKEN: f32 = 0.35','GU_DAMAGE_TAKEN: f32 = 0.7')
        edit(diff,'routes::QUEST_MULTIPLIERS[2] * routes::PHASE_DEFENSE[form]',f'({d} + (routes::PHASE_DEFENSE[form]-1.) * 0.25)')
        edit(diff,'routes::QUEST_MULTIPLIERS[1] * routes::PHASE_ATTACK[form]',f'({lo}. + (routes::PHASE_ATTACK[form]-1.5) * {(a-lo)*2.})')
    if q==11021988:
        edit(lib,'ctx.health().1!=30000','ctx.health().1==0')
        edit(lib,'ctx.health().1==30000','ctx.health().1>0')
        s=lib.read_text('utf-8')
        edit(lib,s[s.index('let values=include_bytes!'):s.index('let rate=ctx.attack_rate();',s.index('let values=include_bytes!'))],f'let (attack,native_attack,received,native_received)=({a}f32,11.2f32,{d}f32,0.75f32);\n ')
    target=ROOT/'toolchain/target-gu-balance'
    env=dict(os.environ,CARGO_TARGET_DIR=str(target),ODIBA_NATIVE_QUEST_ID='11021988',ODIBA_NATIVE_KIND='362',ODIBA_NATIVE_MAP='22',ODIBA_SOURCE_PROFILE='9')
    crate=re.search(r'name\s*=\s*"([^"]+)"',(dst/'Cargo.toml').read_text())[1].replace('-','_')
    with (OUT/f'{q}.log').open('w') as log:
        sp.run('cargo -Zjson-target-spec build --release --locked --offline --quiet'.split(),cwd=dst,env=env,stdout=log,stderr=log,check=True)
        sp.run([ROOT/'toolchain/pack/target/release/gu-pack.exe',target/f'armv7a-none-eabi/release/lib{crate}.so',OUT/f'{q}.nro'],stdout=log,stderr=log,check=True)
if __name__=='__main__':
    failed=[]
    with tool_activity.job('gu_balance','GU 数值隔离候选',caller='Codex'):
        for q in list(map(int,sys.argv[1:])) or projects:
            try:build(q);print(q,'OK',flush=True)
            except Exception as e:print(q,e,flush=True);failed.append(q)
        if failed:raise RuntimeError(failed)

