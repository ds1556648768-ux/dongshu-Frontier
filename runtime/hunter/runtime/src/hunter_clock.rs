//! FHR1 owns the only hunter status tick. No scene or monster polling.
use super::*;
use super::independent::{SESSION,remove};
use core::sync::atomic::{AtomicBool,Ordering};
include!("timing.rs");
#[path="cure.rs"] mod cure;
pub(crate) use cure::bind_life as bind_cure_items;
#[path="../../zenith_venom.rs"] pub(super) mod zenith_venom;
#[path="../../zenith_ward.rs"] mod zenith_ward;
#[path="../../zenith_residual.rs"] pub(super) mod zenith_residual;
#[path="../../darkness.rs"] pub(super) mod darkness;
#[path="../../heavy_sleep.rs"] pub(super) mod heavy_sleep;
#[path="../../zenith_water.rs"] pub(super) mod zenith_water;
#[path="../../zenith_fire.rs"] pub(super) mod zenith_fire;
#[path="../../zenith_dragon.rs"] pub(super) mod zenith_dragon;
#[path="../../frostbite.rs"] mod frostbite;
#[path="../../frostbite_native.rs"] mod frostbite_native;
#[path="../../frost_runtime.rs"] pub(crate) mod frost_runtime;
#[cfg(feature="world-freeze")]
#[path="../../absolute_freeze.rs"] mod absolute_freeze;
#[cfg(feature="world-freeze")]
#[path="../../absolute_freeze_native.rs"] mod absolute_freeze_native;
#[cfg(feature="world-freeze")]
#[path="../../absolute_freeze_runtime.rs"] pub(crate) mod absolute_freeze_runtime;
#[cfg(feature="world-freeze")]
#[path="../../absolute_freeze_presentation.rs"] mod absolute_freeze_presentation;
// Compile the source-backed policies while their native providers are pending.
#[path="../../enhanced_blast.rs"] mod enhanced_blast;
#[cfg(feature="world-freeze")]
#[path="../../blast_runtime.rs"] pub(crate) mod blast_runtime;
#[cfg(feature="world-freeze")]
#[path="../../blast_presentation.rs"] mod blast_presentation;
#[cfg(feature="world-freeze")]
#[path="../../zenith_ice.rs"] mod zenith_ice;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder.rs"] mod zenith_thunder;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder_native.rs"] mod zenith_thunder_native;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder_runtime.rs"] pub(crate) mod zenith_thunder_runtime;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder_presentation.rs"] mod zenith_thunder_presentation;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder_rescue.rs"] mod zenith_thunder_rescue;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder_hit_guard.rs"] mod zenith_thunder_hit_guard;
#[cfg(feature="world-freeze")]
#[path="../../zenith_thunder_motion.rs"] mod zenith_thunder_motion;
#[cfg(feature="world-freeze")]
#[path="../../zenith_ice_runtime.rs"] pub(crate) mod zenith_ice_runtime;
#[cfg(feature="world-freeze")]
#[path="../../zenith_ice_native.rs"] mod zenith_ice_native;
#[cfg(feature="world-freeze")]
#[path="../../magnetism.rs"] mod magnetism;
#[cfg(feature="world-freeze")]
#[path="../../magnetism_native.rs"] mod magnetism_native;
#[cfg(feature="world-freeze")]
#[path="../../magnetism_runtime.rs"] pub(crate) mod magnetism_runtime;
#[cfg(feature="world-freeze")]
#[path="../../magnetism_presentation.rs"] mod magnetism_presentation;
#[cfg(feature="world-freeze")]
#[path="../../magnetism_type19.rs"] mod magnetism_type19;

static READY:AtomicBool=AtomicBool::new(false);
static HP_READY:AtomicBool=AtomicBool::new(false);
pub(super) fn ready(h:u32)->bool{READY.load(Ordering::Acquire) && health_ready(h)}
pub(super) fn health_ready(h:u32)->bool{
    if !HP_READY.load(Ordering::Acquire) || !local(h).is_some_and(|a|unsafe{a.is_alive()}){return false}
    let vt=unsafe{read::<u32>(h,0)};
    vt!=0 && unsafe{read::<u32>(vt,1264)}==forge::mem::text_addr()+0x2a451c
}
pub(super) const POISON:u32=KEY;

#[derive(Default)]
pub(super) struct Clock{
    pub tick:u64,
    frames:f32,
    pub damage_frames:f32,
    pub zenith_frames:f32,
    pub zenith:Option<zenith_venom::Run>,
    pub zenith_ward:u16,
    pub residual:Option<zenith_residual::Run>,
    pub darkness:Option<darkness::Run>,
    pub water:Option<zenith_water::Run>,
    pub fire:Option<zenith_fire::Run>,
    pub fire_source:Option<FireFrameSource>,
    pub dragon:Option<zenith_dragon::Run>,
    frostbite:Option<frostbite::Run>,
    #[cfg(feature="world-freeze")]
    absolute_freeze:Option<absolute_freeze_runtime::Entry>,
    #[cfg(feature="world-freeze")]
    zenith_ice:Option<zenith_ice_runtime::Entry>,
    #[cfg(feature="world-freeze")]
    zenith_thunder:Option<zenith_thunder_runtime::Entry>,
    #[cfg(feature="world-freeze")]
    ice_post_thaw_guard:u16,
    #[cfg(feature="world-freeze")]
    magnetism:Option<magnetism_runtime::Entry>,
    #[cfg(feature="world-freeze")]
    magnetic_sources:BTreeMap<u32, magnetism_runtime::Source>,
    #[cfg(feature="world-freeze")]
    blast:Option<enhanced_blast::Run>,
    dragon_recovery:Option<zenith_dragon::RecoveryHost>,
    pub residual_driver:Option<ResidualDriver>,
    pub residual_last:Option<ResidualPlayback>,
    pub completion:Option<CrystalCompletion>,
    pub crystal:Option<CrystalSpec>,
    pub crystal_original:bool,
    cures:BTreeMap<u16,CureRoute>,
    pub listener:Option<HunterListener>,
    pub poison:Option<u16>,
    pub last:Option<HealthReceipt>,
}

extern "C" fn bind(id:&Life,listener:HunterListener)->bool{
    if !mhgu_sdk::service::on_game_thread(){return false}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&id.hunter).filter(|p|p.managed && p.life==*id) else{return false};
        if let Some(old)=p.clock.listener{return core::ptr::fn_addr_eq(old,listener)}
        p.clock.listener=Some(listener);true
    })
}
extern "C" fn last(id:&Life,out:&mut HealthReceipt)->bool{
    SESSION.with(|s|{
        let Some(r)=s.players.get(&id.hunter).filter(|p|p.life==*id).and_then(|p|p.clock.last) else{return false};
        *out=r;true
    })
}
static BUS:HunterClock=HunterClock{bind,last,bind_cure:cure::bind_cure};

fn local<'a>(h:u32)->Option<Hunter<'a>>{
    unsafe{Hunter::local()}.filter(|a|a.actor_address()==h && a.is_quest())
}
fn advance(h:u32,expected:Life){
    let Some(a)=local(h) else{return};
    if !unsafe{a.is_alive()}{clear_hunter(h);return}
    let dt=a.character().scene_frames();
    if !dt.is_finite() || dt<=0.{return}
    #[cfg(feature="world-freeze")]
    let abfz_promoted=absolute_freeze_runtime::poll_landing(expected);
    #[cfg(feature="world-freeze")]
    zenith_ice_runtime::sample_frame(expected);
    #[cfg(feature="world-freeze")] zenith_thunder_rescue::sample(expected);
    #[cfg(not(feature="world-freeze"))]
    let abfz_promoted=false;
    let (steps,hp_steps,zenith_steps)=SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&h).filter(|p|p.life==expected) else{return (0,0,0)};
        let steps=consume(&mut p.clock.frames,dt);
        let damage=if p.clock.poison.is_some(){consume(&mut p.clock.damage_frames,dt)}else{0};
        let zenith=if p.clock.zenith.is_some(){consume(&mut p.clock.zenith_frames,dt)}else{0};
        (steps,damage,zenith)
    });
    for n in 0..steps.max(hp_steps).max(zenith_steps){
        if n<hp_steps{damage_step(h,expected)}
        if n<zenith_steps{zenith_step(h,expected)}
        if n<steps{source_step(h,expected,abfz_promoted)}
    }
}
const fn consume(rem:&mut f32,dt:f32)->u32{
    let total=*rem+dt;
    let n=(total/2.) as u32;
    *rem=total-2.*n as f32;
    n
}
const _:()={
    let mut one=0.;let mut two=0.;let mut n=0;let mut count=0;
    while n<1800{
        assert!(consume(&mut one,1.)==0);
        assert!(consume(&mut one,1.)==1);
        assert!(consume(&mut two,2.)==1);
        n+=1;
        if hp_at(n)==1{count+=1}
    }
    assert!(count==207 && one==0. && two==0.);
};
fn damage_step(h:u32,id:Life){
    let due=SESSION.with(|s|{
        let p=s.players.get_mut(&h).filter(|p|p.managed && p.life==id)?;
        let c=&mut p.clock;
        let elapsed=c.poison.as_mut()?;
        *elapsed+=1;
        if *elapsed>=DURATION{p.active.remove(&KEY);c.poison=None;return None}
        if hp_at(*elapsed)!=1{return None}
        Some((*p.active.get(&KEY)?,*elapsed))
    });
    if let Some((r,n))=due{ pay(h,id,r,KEY,n.into(),1); }
}
fn zenith_step(h:u32,id:Life){
    let run=SESSION.with(|s|s.players.get(&h).filter(|p|p.managed && p.life==id).and_then(|p|p.clock.zenith));
    let Some(mut z)=run else{return};
    let Some((profile,timer))=z.current(id) else{ remove(&id,ZENITH_VENOM);return };
    if timer!=0 || z.doses<=0 { remove(&id,ZENITH_VENOM);return }
    let debit=z.step(profile);
    let known=SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&h).filter(|p|p.life==id && p.active.contains_key(&ZENITH_VENOM)) else{return false};
        p.clock.zenith=Some(z); true
    });
    if known && let Some(n)=debit {
        pay(h,id,z.receipt,ZENITH_VENOM,z.elapsed,n);
        if z.doses==0 { SESSION.with(|s|{
            if let Some(p)=s.players.get_mut(&h).filter(|p|p.life==id && p.clock.zenith.is_some_and(|r|r.doses==0)){
                p.clock.zenith=None;p.active.remove(&ZENITH_VENOM);
            }
        }); }
    }
}
fn native_debit(h:u32,amount:u16)->u32{
    let mut saved=0u32;
    let apply:unsafe extern "C" fn(u32,i32,&mut u32,u32)->u32=
        unsafe{core::mem::transmute((forge::mem::text_addr()+0x2f0c9c) as usize)};
    unsafe{apply(h,-i32::from(amount),&mut saved,1)}
}
fn pay(h:u32,id:Life,r:Receipt,effect:u32,step:u32,amount:u16){
    if !(if matches!(effect,ZENITH_VENOM|ENHANCED_BLAST){health_ready(h)}else{ready(h)}){remove(&id,effect);return}
    let before=unsafe{read::<i16>(h,5078)};
    if before<=0{clear_hunter(h);return}
    // Same real native HP path used by BRKP. It preserves fainting without
    // the unrelated class-0 environment and class-4 one-HP cap.
    let native=native_debit(h,amount);
    let Some(a)=local(h) else{return};
    let after=unsafe{read::<i16>(h,5078)};
    let paid=(i32::from(before)-i32::from(amount)).max(0)==i32::from(after);
    SESSION.with(|s|{
        if let Some(p)=s.players.get_mut(&h).filter(|p|p.life==id){
            p.clock.last=Some(HealthReceipt{life:id,effect,owner:r.event.owner,
                serial:r.event.serial,generation:r.event.generation,step,before,after,native,paid:paid.into()});
        }
    });
    if !unsafe{a.is_alive()}{clear_hunter(h);return}
    if !paid{remove(&id,effect);}
}
fn source_step(h:u32,id:Life,_abfz_promoted:bool){
    let Some(a)=local(h) else{return};
    let Some((tick,listener))=SESSION.with(|s|{
        let p=s.players.get_mut(&h).filter(|p|p.managed && p.life==id)?;
        p.clock.tick=p.clock.tick.checked_add(1)?;
        Some((p.clock.tick,p.clock.listener))
    }) else{return};
    crate::crystal_owner::step(id);
    zenith_residual::step(id);
    zenith_ward::step(id);
    darkness::step(id);
    zenith_water::step(id);
    zenith_fire::step(id,tick);
    zenith_dragon::step(id);
    frost_runtime::step(id);
    #[cfg(feature="world-freeze")]
    if !_abfz_promoted{absolute_freeze_runtime::step(id)}
    #[cfg(feature="world-freeze")] zenith_ice_runtime::step(id,tick);
    #[cfg(feature="world-freeze")] zenith_thunder_rescue::room_step(id, tick as u16);
    #[cfg(feature="world-freeze")] zenith_thunder_runtime::step(id, tick as u16);
    #[cfg(feature="world-freeze")] magnetism_runtime::step(id, tick as u16);
    #[cfg(feature="world-freeze")] blast_runtime::step(id);
    heavy_sleep::step(id);
    #[cfg(feature="world-freeze")] crate::world_settlement::freeze::step(id,tick);
    if let Some(f)=listener && SESSION.with(|s|s.players.get(&h).is_some_and(|p|p.life==id)){
        let (group,slot)=a.current_action();
        f(&HunterStep{life:id,tick,group,slot,area:a.area(),phase:unsafe{action::phase(h)},
            forced:unsafe{action::forced(h)} as u8,restrained:unsafe{a.is_restrained()} as u8});
    }
}

static mut ORIGINAL:*const core::ffi::c_void=core::ptr::null();
unsafe extern "C" fn status(h:u32)->u32{
    let life=mhgu_sdk::service::on_game_thread().then(||SESSION.with(|s|s.players.get(&h).filter(|p|p.managed).map(|p|p.life))).flatten();
    let eligible=life.is_some() &&
        unsafe{read::<u32>(h,5068)&1!=0 && read::<u16>(h,9478)!=256 && read::<u8>(h,10058)&32==0};
    let original:unsafe extern "C" fn(u32)->u32=unsafe{core::mem::transmute(ORIGINAL)};
    let result=unsafe{original(h)};
    if let Some(id)=life.filter(|_|eligible){advance(h,id)}
    result
}

// Preserve the original signed load and VMOV. Only r0 and s2 are outputs.
// 178B00 keeps hunter in r9. 179228..244 still handles defense bypass.
#[unsafe(naked)]
unsafe extern "C" fn defense(){
    core::arch::naked_asm!(
        "ldrsh r0,[r3,r0]",
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "mov r1,r9",
        "bl {choose}",
        "mov r12,r1",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d0-d7}}",
        "vmov s2,r0",
        "ldr r1,[sp,#4]",
        "ldr r2,[sp,#8]",
        "ldr r3,[sp,#12]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "add sp,sp,#16",
        "pop {{r12,pc}}",
        choose=sym choose,
    )
}
extern "C" fn choose(value:i32,h:u32)->u64{
    let active=mhgu_sdk::service::on_game_thread() &&
        SESSION.with(|s|s.players.get(&h).is_some_and(|p|p.managed && p.clock.poison.is_some())) &&
        ready(h) && local(h).is_some_and(|a|unsafe{a.is_alive()});
    let result=if active{1}else{value};
    u64::from(result as u32) | (u64::from(forge::mem::text_addr()+0x179220)<<32)
}
pub(super) fn install(base:u32){
    if unsafe{((base+0x2a49c0) as *const [u32;2]).read()}!=[0xe92d4ff0,0xe24dd004]{return}
    let clock=unsafe{forge::sys::hook::forge_hook_create((base+0x2a49c0) as _,status as _,&raw mut ORIGINAL)};
    if clock.target.is_null() || clock.detour.is_null() || clock.original.is_null() || unsafe{ORIGINAL.is_null()}{return}
    if !unsafe{mhgu_sdk::service::publish(CLOCK_NAME,CLOCK_MAGIC,&BUS)}{return}
    HP_READY.store(true,Ordering::Release);
    cure::install(base);
    #[cfg(feature="world-freeze")] absolute_freeze_native::install();
    #[cfg(feature="world-freeze")] zenith_thunder_native::install();
    #[cfg(feature="world-freeze")] zenith_thunder_hit_guard::install();
    #[cfg(feature="world-freeze")] zenith_thunder_rescue::install();
    #[cfg(feature="world-freeze")] magnetism_runtime::install();
    let at=base+0x179218;
    if unsafe{(at as *const [u32;2]).read()}!=[0xe19300f0,0xee010a10]{return}
    let mut ptr=core::ptr::null();
    let link=unsafe{forge::sys::hook::forge_hook_create(at as _,defense as _,&mut ptr)};
    READY.store(!link.target.is_null() && !link.original.is_null() && !link.detour.is_null(),Ordering::Release);
}