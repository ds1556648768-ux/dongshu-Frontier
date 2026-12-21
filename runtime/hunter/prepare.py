from pathlib import Path
import shutil
root=Path(__file__).resolve().parent
gu=root.parent
def rd(f):return f.read_text(encoding='utf-8-sig')
def write(f,s):f.write_text(s,encoding='utf8')
def patch(f,a,b):
    s=rd(f)
    if s.count(a)!=1:raise ValueError((f,a,s.count(a)))
    write(f,s.replace(a,b))
def clone(folder,src):
    dest=root/folder/'plugin'
    dest.mkdir(parents=True,exist_ok=True)
    for n in ['.cargo','link','src']:
        shutil.copytree(src/n,dest/n,dirs_exist_ok=True)
    for n in ['armv7a-none-eabi.json','build.rs','Cargo.lock','Cargo.toml']:
        shutil.copyfile(src/n,dest/n)
    release=root/folder/'release'
    release.mkdir(exist_ok=True)
    for f in (src.parent/'release').glob('*.rs'):
        shutil.copyfile(f,release/f.name)
    shutil.copyfile(root/'api.rs',dest/'src/fhr.rs')
    f=dest/'src/lib.rs'
    patch(f,'extern crate alloc;','extern crate alloc;\nmod fhr;')
    return dest/'src'
mi=clone('mi-ru',gu/'mi-ru/plugin')
un=clone('unknown-23605',gu/'unknown-23605/plugin')
sk=clone('frontier-skills',gu/'frontier-skills')
patch(sk.parent/'Cargo.toml','../mhgu-mods','F:/GU/mhgu-mods')
f=sk/'contact.rs'
s=rd(f)
power=s[s.index('#[forge::hook(offset=0x2f4a2c)]'):s.index('pub fn install')]
s=s[:s.index('// Only count')] + '''extern "C" fn settled(e:&crate::fhr::Event) {
    use crate::fhr::*;
    if e.phase!=AFTER || e.hunter!=local() || e.flags&SKILL_WINDOW==0 {return}
    let h=e.hunter;
    let guarded=e.flags&GUARD!=0;
    let knocked=e.flags&THROWN!=0;
    let r=e.result;
''' + s[s.index('    STATE.with(|s|{',s.index('unsafe fn defend')):s.index('    r\n}',s.index('unsafe fn defend'))] + '}\n'+s[s.index('pub fn install'):]
s=s[:s.index('static DEFENDING')]+s[s.index('#[forge::hook'):]
s=s[:s.index('    forge::install_hook!(base,defend);')]+'}\n'
write(f,s.replace('    let h=local();\n    if h==0','''    static READY:AtomicU32=AtomicU32::new(0);
    if READY.load(Relaxed)==0 && let Some(bus)=crate::fhr::api(){
        (bus.subscribe)(settled);
        READY.store(1,Relaxed);
    }
    let h=local();
    if h==0'''))
f=un/'hunter_reaction.rs'
s=rd(f)
s=s[:s.index('#[forge::hook(offset = 0x168be8)]')]+'''extern "C" fn event(e:&crate::fhr::Event){
    match e.phase {
        crate::fhr::INIT=>init_hde(e.raw,e.owner,e.hde),
        crate::fhr::BEFORE=>before(e.hunter),
        crate::fhr::AFTER=>after(e.hunter),
        _=>{}
    }
}
fn init_hde(raw:u32,owner:u32,hde:u32) {
'''+s[s.index('    if !HITS.with'):]
s=s.replace('return result;', 'return;',1).replace('    result\n}\n\npub extern','}\n\npub extern',1)
s=s.replace('pub fn bind_owner(owner: u32) {','pub fn bind_owner(owner: u32) {\n    if let Some(bus)=crate::fhr::api(){(bus.subscribe)(event);}')
s=s.replace('#[forge::hook(offset = 0x2ee508)]\nunsafe fn settle(hunter: u32) -> u32 {','''static IN_FLIGHT:Shared<alloc::vec::Vec<Option<Launch>>>=Shared::new(alloc::vec::Vec::new());
fn before(hunter:u32){''').replace('    let result = original!(hunter);','''    IN_FLIGHT.with(|stack|stack.push(pending));
}
fn after(hunter:u32){
    let pending=IN_FLIGHT.with(|stack|stack.pop().flatten());''',1)
s=s.replace('    result\n}\n\n#[forge::hook(offset = 0x2ba82c)]','}\n\n#[forge::hook(offset = 0x2ba82c)]')
write(f,s.replace('    forge::install_hook!(base, init_hde);\n    forge::install_hook!(base, settle);\n',''))
f=mi/'lib.rs'
patch(f,'        on_damage_credit:','        on_hunter_hit: Some(accepted),\n        on_damage_credit:')
patch(f,'extern "C" fn destroyed(actor: u32) {','''extern "C" fn accepted(ctx:&MonsterContext<'_>,hit:&mut mhgu_sdk::monster::hit::HunterHit<'_>){
    if let Some(bus)=fhr::api(){
        (bus.accepted)(ctx.actor_address(),hit.hunter().actor_address(),u32::from(hit.hit_serial()));
    }
}
mod mi_status;
extern "C" fn destroyed(actor: u32) {
    if let Some(bus)=fhr::api(){(bus.retire)(actor);}''')
patch(f,'    destroyed(ctx.actor_address());','''    destroyed(ctx.actor_address());
    mi_status::bind(ctx);''')
shutil.copyfile(root/'mi_status.rs',mi/'mi_status.rs')
patch(mi/'tactics.rs','(3, 56, Some(136)) => Some(sample >= 200.),','(3, 56, Some(136)) => Some(sample >= 200. || sample >= 156. && crate::mi_status::any_restrained(ctx,0xb4)),')
patch(mi/'tactics.rs','56 => 58,','56 if crate::mi_status::any_restrained(ctx,0xb4) => 57,\n        56 => 58,')
patch(mi.parent.parent/'release/routes.rs','131 => &[16],','131 => &[16, 18],')
patch(mi/'source_world.rs','        (131, 16) => {','''        (131, 18) => {
            // 81A3328A / 81A332B0 pass scale 1 to both source rows.
            // F16 is the independent fixed aim attack (scale 12).
            let row=if form==3 {ATTACK_CLASS82_56} else {ATTACK_CLASS82_81};
            for point in crate::mi_status::restrained(ctx,0x74).into_iter().flatten(){
                scaled(ctx,row,point,1.,elapsed);
            }
        }
        (131, 16) => {''')
d=root/'runtime'
(d/'src').mkdir(parents=True,exist_ok=True)
for n in ['.cargo','link']:shutil.copytree(mi.parent/n,d/n,dirs_exist_ok=True)
for n in ['armv7a-none-eabi.json','build.rs','Cargo.lock','Cargo.toml']:
    shutil.copyfile(mi.parent/n,d/n)
for n in ['Cargo.toml','Cargo.lock']:patch(d/n,'name = "mi-ru"','name = "frontier-hunter-runtime"')
patch(d/'Cargo.toml','mhfz-sdk = { path = "F:/GU/mhgu-mods/crates/mhfz-sdk" }\n','')
lock=rd(d/'Cargo.lock')
import re
lock=re.sub(r'\[\[package\]\]\nname = "mhfz-sdk".*?(?=\[\[package\]\])','',lock,flags=re.S)
write(d/'Cargo.lock',lock.replace(' "mhfz-sdk",\n',''))
shutil.copyfile(root/'api.rs',d/'src/api.rs')
shutil.copyfile(root/'independent.rs',d/'src/independent.rs')
write(d/'src/lib.rs',rd(root/'runtime.rs').replace('__SKILL_HOOKS__',power))
manifest=d/'Cargo.toml'
text=rd(manifest)
if "world-freeze" not in text:
    text=text.replace("[features]","[features]\nworld-freeze = []",1) if "[features]" in text else text+"\n[features]\nworld-freeze = []\n"
    write(manifest,text)


shutil.copyfile(root/'cure.rs',d/'src/cure.rs')
shutil.copyfile(root/'hunter_clock.rs',d/'src/hunter_clock.rs')
shutil.copyfile(root/'timing.rs',d/'src/timing.rs')

shutil.copyfile(root/'crystal_owner.rs',d/'src/crystal_owner.rs')
contract=rd(gu/'mi-ru/plugin/src/crystal.rs')
write(d/'src/crystal_contract.inc',contract[contract.index('pub const EFFECT'):contract.index('fn provider()')])
