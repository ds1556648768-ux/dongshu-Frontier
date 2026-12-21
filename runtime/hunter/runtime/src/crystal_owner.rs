//! One local controller, separate from equipment and GU's ordinary restraints.
use crate::{api as fhr,independent::SESSION};
use mhgu_sdk::{hunter::Hunter,sync::Shared,weapon::{controller::{self,ControllerGroup,HunterController,ExitReason},style::{Input,action,input::Buttons,movement}}};
use core::ffi::CStr;
use core::sync::atomic::{AtomicU32,Ordering};
include!("crystal_contract.inc");

static GROUP:ControllerGroup=ControllerGroup::new(MAGIC,10);
static MODE:HunterController=HunterController{
    slot:0x81c1,enter:Some(entered),suspend:Some(suspended),resume:Some(reject_resume),
    ..HunterController::new(&GROUP,1,update,exit)
};
static NEXT:AtomicU32=AtomicU32::new(0);
static ORIGINAL_BANK:action::MotionBanks<1>=action::MotionBanks::new([cr"player\mot\dongshu_crystal\body"]);
const HOLD:u8=0; // 1/101
const BREAK:u8=2; // 407/507
const POP:u8=3; // 213/313
const FALL:u8=4; // 214/314
const LAND:u8=5; // 206/306
const STAND:u8=6; // 207/307
#[derive(Clone,Copy)]
struct Fall{phase:u8,vy:f32,vx:f32,vz:f32,delay:u8}
fn native_packed(l:fhr::Life,slot:u8)->Option<u16>{
    let _=local(l)?;
    let m=unsafe{ORIGINAL_BANK.encode(l.hunter,0,slot)}?;
    // Keep the bank itself, not only a coincidentally equal motion number.
    (unsafe{ORIGINAL_BANK.group(l.hunter,m)}==Some(0)).then_some(m)
}
fn play_original(l:fhr::Life,slot:u8,blend:f32)->Option<u16>{
    let expected=native_packed(l,slot)?;
    let request=u32::from(expected>>8)*1000+u32::from(expected&255);
    let got=unsafe{action::play_motion(l.hunter,request,0.,blend)}?;
    let state=local(l)?.character();
    (got==expected && state.packed_motion()==expected && !state.motion_ended()).then_some(got)
}
extern "C" fn configure_original(l:&fhr::Life,buttons:u16,grace:u32,gates:extern "C" fn(&fhr::Life)->u32)->bool{
    if buttons==0 || !matches!(grace,15|30) ||
        ![HOLD,BREAK,POP,FALL,LAND,STAND].iter().all(|&s|native_packed(*l,s).is_some()){return false}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==*l) else{return false};
        if p.active.contains_key(&EFFECT){return false}
        // Logical requests are produced by the owned bank per actual hunter.
        p.clock.crystal=Some(fhr::CrystalSpec{enter:0,escape:0,timeout:0,grace,buttons,gates});
        p.clock.crystal_original=true;true
    })
}
extern "C" fn terminal_packed(l:&fhr::Life,timeout:bool)->u16{
    if !is_original(l){return u16::MAX}
    native_packed(*l,if timeout{STAND}else{BREAK}).unwrap_or(u16::MAX)
}
fn is_original(l:&fhr::Life)->bool{
    SESSION.with(|s|s.players.get(&l.hunter).filter(|p|p.managed && p.life==*l)
        .is_some_and(|p|p.clock.crystal_original))
}
#[derive(Clone,Copy)]
struct Run{
    o:Observation, spec:fhr::CrystalSpec, packed:u16, threshold:u32,
    grace:u32, edge:bool, area:u8, recovery:bool, ended:bool,original:bool,fall:Option<Fall>,
}
static RUN:Shared<Option<Run>>=Shared::new(None);
fn local(id:fhr::Life)->Option<Hunter<'static>>{
    if !mhgu_sdk::service::on_game_thread() ||
       !SESSION.with(|s|s.players.get(&id.hunter).is_some_and(|p|p.managed && p.life==id)){return None}
    unsafe{Hunter::local()}.filter(|h|h.actor_address()==id.hunter && h.is_quest() && unsafe{h.is_alive()})
}
fn same(r:&Run,l:&fhr::Life,t:u32)->bool{r.o.life==*l && t!=0 && r.o.token==t}
fn owns(r:&Run)->bool{
    local(r.o.life).is_some_and(|a|a.area()==r.area && a.current_action()==(16,MODE.slot) &&
        a.character().packed_motion()==r.packed && !unsafe{a.is_restrained() || action::forced(a.actor_address())})
}
extern "C" fn configure(l:&fhr::Life,d:&fhr::CrystalSpec)->bool{
    if local(*l).is_none() || d.escape==d.timeout || d.enter==d.escape || d.enter==d.timeout ||
        [d.enter,d.escape,d.timeout].iter().any(|&m|m==action::NO_MOTION || m==u32::MAX) ||
        d.buttons==0 || d.grace==0{return false}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==*l) else{return false};
        if p.active.contains_key(&EFFECT){return false}
        p.clock.crystal=Some(*d);p.clock.crystal_original=false;true
    })
}
fn spec(l:&fhr::Life)->Option<fhr::CrystalSpec>{
    SESSION.with(|s|s.players.get(&l.hunter).filter(|p|p.managed && p.life==*l).and_then(|p|p.clock.crystal))
}
// Zero is still unknown, and a preview may not mask reported source bits.
fn evaluated_gates(d:&fhr::CrystalSpec,l:&fhr::Life)->Option<u32>{
    let gates=(d.gates)(l);
    if gates==fhr::CRYSTAL_DEFER_FRONTIER_PROTECTION{
        return Some(0)
    }
    const KNOWN:u32=fhr::CRYSTAL_KNOWN|fhr::CRYSTAL_IMMUNE|fhr::CRYSTAL_BLOCK|fhr::CRYSTAL_SLOW;
    (gates & fhr::CRYSTAL_KNOWN!=0 && gates & !KNOWN==0).then_some(gates)
}
extern "C" fn probe(l:&fhr::Life,e:&fhr::Event,r:&fhr::Rule,p:&Policy)->fhr::Protection{
    let mut result=fhr::Protection::default();
    if p.effect!=EFFECT || r.effect!=EFFECT || p.hit_input==0 || e.hunter!=l.hunter{return result}
    let (Some(a),Some(d))=(local(*l),spec(l)) else{return result};
    let Some(gates)=evaluated_gates(&d,l) else{return result};
    // This confirms the native/selected policy, not capture of source resistance.
    result.life=*l;result.confirmed=1;
    result.blocked=(gates & (fhr::CRYSTAL_IMMUNE|fhr::CRYSTAL_BLOCK)!=0 ||
        unsafe{a.is_restrained() || action::forced(l.hunter)}) as u32;
    result.slot_available=RUN.with(|x|x.as_ref().is_none_or(|v|v.o.life==*l)) as u32;
    result
}
extern "C" fn qualify(r:&fhr::Receipt,s:&fhr::Protection,p:&Policy)->bool{
    p.effect==EFFECT && r.rule.effect==EFFECT && s.life==r.life && s.confirmed==1 &&
    s.blocked==0 && s.slot_available==1 && r.event.flags&fhr::GUARD==0 && r.hp_before>r.hp_after &&
    r.hp_after>0 && p.source_ticks>0 && p.escape_threshold>0
}
extern "C" fn enter(r:&fhr::Receipt,p:&Policy)->u32{
    let l=r.life;
    if r.event.phase!=fhr::APPLIED || r.rule.effect!=EFFECT || p.effect!=EFFECT ||
        !SESSION.with(|s|s.players.get(&l.hunter).filter(|x|x.life==l).and_then(|x|x.active.get(&EFFECT))
            .is_some_and(|v|v.event.owner==r.event.owner && v.event.raw==r.event.raw && v.event.generation==r.event.generation && v.event.serial==r.event.serial)){return 0}
    let (Some(a),Some(d))=(local(l),spec(&l)) else{return 0};
    let Ok(old)=NEXT.try_update(Ordering::Relaxed,Ordering::Relaxed,|n|n.checked_add(1)) else{return 0};
    let token=old+1;
    let original=is_original(&l);
    if !RUN.with(|x|{
        if x.is_some(){return false}
        *x=Some(Run{o:Observation{life:l,token,phase:WAITING,action:ENTER,remaining:p.source_ticks,
            tie_action:ESCAPE,..Default::default()},spec:d,packed:0,threshold:p.escape_threshold,
            grace:d.grace.saturating_add(1),area:a.area(),edge:false,recovery:false,ended:false,original,fall:None});true
    }){return 0}
    SESSION.with(|s|if let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l){p.clock.completion=None});
    if unsafe{MODE.start(l.hunter,1)}{token}else{clear(&l,token);0}
}
unsafe extern "C" fn entered(h:u32,peer:bool,value:u16)->bool{
    let Some(r)=RUN.with(|x|*x) else{return false};
    if peer || value!=1 || r.o.life.hunter!=h || r.o.phase!=WAITING || local(r.o.life).is_none(){return false}
    let motion=if r.original{play_original(r.o.life,HOLD,4.)}
        else{unsafe{action::play_motion(h,r.spec.enter,0.,0.)}};
    let Some(m)=motion else{return false};
    RUN.with(|x|x.as_mut().filter(|v|same(v,&r.o.life,r.o.token)).is_some_and(|v|{v.packed=m;true}))
}
unsafe extern "C" fn update(h:u32,_:&Input)->u32{
    let Some(r)=RUN.with(|x|*x) else{return controller::FINISH};
    if !SESSION.with(|s|s.players.get(&h).is_some_and(|p|p.life==r.o.life && p.active.contains_key(&EFFECT))){return controller::FINISH}
    if r.o.life.hunter!=h || !owns(&r) || r.o.phase==0{return controller::FINISH}
    let edge=unsafe{Buttons::native(h)}.pressed & r.spec.buttons !=0;
    let mut ended=r.recovery && local(r.o.life).is_some_and(|a|a.character().motion_ended());
    if let Some(f)=r.fall {
        if ended && matches!(f.phase,POP|LAND){
            let next=if f.phase==POP{FALL}else{STAND};
            let Some(packed)=play_original(r.o.life,next,if next==STAND{2.}else{0.})
                else{return controller::FINISH};
            return RUN.with(|x|{
                let Some(v)=x.as_mut().filter(|v|same(v,&r.o.life,r.o.token)) else{return controller::FINISH};
                v.fall=Some(Fall{phase:next,..f});v.packed=packed;0
            })
        }
        ended &= f.phase==STAND;
    }
    RUN.with(|x|{
        let Some(v)=x.as_mut().filter(|v|same(v,&r.o.life,r.o.token)) else{return controller::FINISH};
        if ended{v.ended=true;return controller::FINISH}
        v.o.phase=ACTIVE;
        v.edge|=edge;
        0
    })
}
pub(super) fn step(l:fhr::Life){
    let Some(r)=RUN.with(|x|*x).filter(|v|v.o.life==l && v.o.phase==ACTIVE) else{return};
    if r.recovery{
        if let Some(f)=r.fall.filter(|f|matches!(f.phase,POP|FALL)){advance_original_fall(r,f)}
        return
    }
    if !owns(&r) || !SESSION.with(|s|s.players.get(&l.hunter).is_some_and(|p|p.life==l && p.active.contains_key(&EFFECT))){
        clear(&l,r.o.token);return
    }
    let Some(gates)=evaluated_gates(&r.spec,&l) else{clear(&l,r.o.token);return};
    RUN.with(|x|{
        let Some(v)=x.as_mut().filter(|v|same(v,&l,r.o.token)) else{return};
        v.o.remaining=v.o.remaining.saturating_sub(1);
        if core::mem::take(&mut v.edge) && (gates & fhr::CRYSTAL_SLOW==0 || v.o.remaining%2==0){
            v.o.progress=v.o.progress.saturating_add(1);
        }
        if v.grace>0{v.grace-=1}
        v.o.evidence=RESTRICTED|NATIVE_CLOCK|NATIVE_ESCAPE|ENTER_ACK;
    });
}
// The field units are unchanged world units; the displacement is computed
// once on each true 30 Hz source step, then passed as velocity divided by
// the delta actually used by GU's native integrator. No frame-count landing.
fn advance_original_fall(r:Run,mut f:Fall){
    let l=r.o.life;
    if !owns(&r){clear(&l,r.o.token);return}
    let Some(a)=local(l).filter(|a|a.airborne()) else{clear(&l,r.o.token);return};
    let c=a.character();
    let dt=c.scene_frames();
    if !dt.is_finite() || dt<=0.{return}
    let pos=c.position();
    let query=[pos[0]+f.vx,pos[1],pos[2]+f.vz];
    let Some(floor)=c.floor_at(query).filter(|y|y.is_finite()) else{clear(&l,r.o.token);return};
    f.vy-=1.;
    let in_delay=f.delay>0;
    f.delay=f.delay.saturating_sub(1);
    let lift=if in_delay{(floor+63.-pos[1]-f.vy).max(0.)}else{0.};
    let reach=(!in_delay && f.vy<=0.).then_some(63.);
    let moved=unsafe{movement::advance_airborne(l.hunter,[f.vx/dt,f.vy/dt,f.vz/dt],[0.;3],[0.,lift],reach)};
    if !moved.landed{
        if moved.blocked{f.vx=0.;f.vz=0.}
        RUN.with(|x|if let Some(v)=x.as_mut().filter(|v|same(v,&l,r.o.token)){v.fall=Some(f)});
        return
    }
    let Some(packed)=play_original(l,LAND,0.) else{clear(&l,r.o.token);return};
    RUN.with(|x|if let Some(v)=x.as_mut().filter(|v|same(v,&l,r.o.token)){
        v.fall=Some(Fall{phase:LAND,..f});v.packed=packed;
    });
}
extern "C" fn observe(l:&fhr::Life,t:u32)->Observation{
    let Some(r)=RUN.with(|x|*x).filter(|r|same(r,l,t)) else{return Observation::default()};
    let mut o=r.o;
    if !matches!(o.action,ENTER|HOLD_A|HOLD_B|ESCAPE|TIMEOUT){return Observation::default()}
    if o.phase==ACTIVE && !owns(&r){o.phase=0}
    if o.phase==ACTIVE && o.evidence==0{o.phase=WAITING}
    o
}
extern "C" fn release(l:&fhr::Life,t:u32,requested:u32)->bool{
    let Some(r)=RUN.with(|x|*x).filter(|v|same(v,l,t) && v.o.phase==ACTIVE && v.grace==0 && !v.recovery) else{return false};
    let (want,motion)=if r.o.progress>=r.threshold{(ESCAPE,r.spec.escape)}
        else if r.o.remaining==0{(TIMEOUT,r.spec.timeout)}else{return false};
    if requested!=want || !owns(&r){return false}
    let next=if r.original{
        play_original(*l,if want==ESCAPE{BREAK}else{POP},if want==ESCAPE{6.}else{0.})
    }else{unsafe{action::play_motion(l.hunter,motion,0.,0.)}};
    let Some(m)=next else{clear(l,t);return false};
    if m==r.packed || local(*l).is_none_or(|a|a.character().motion_ended()){clear(l,t);return false}
    let mut fall=None;
    if r.original && want==TIMEOUT{
        let Some(h)=local(*l) else{clear(l,t);return false};
        let angle=mhgu_sdk::geometry::Angle::from_units(h.character().model_yaw());
        let (sin,cos)=angle.sin_cos();
        unsafe{action::start_airborne_weapon_state(l.hunter)};
        if !h.airborne(){clear(l,t);return false}
        fall=Some(Fall{phase:POP,vy:10.,vx:-22.34*sin,vz:-22.34*cos,delay:16});
    }
    RUN.with(|x|x.as_mut().filter(|v|same(v,l,t)).is_some_and(|v|{
        v.recovery=true;v.o.action=want;v.packed=m;v.fall=fall;true
    }))
}
unsafe extern "C" fn exit(h:u32,why:ExitReason){
    let finished=RUN.with(|x|{
        let r=x.as_mut().filter(|v|v.o.life.hunter==h)?;
        r.o.phase=if why==ExitReason::Finished && r.ended && r.recovery{RELEASED}else{0};
        (r.o.phase==RELEASED).then_some(fhr::CrystalCompletion{life:r.o.life,token:r.o.token,action:r.o.action,packed:r.packed})
    });
    if let Some(v)=finished{SESSION.with(|s|{
        if let Some(p)=s.players.get_mut(&h).filter(|p|p.life==v.life){p.clock.completion=Some(v)}
    })}
}
extern "C" fn completed(l:&fhr::Life,out:&mut fhr::CrystalCompletion)->bool{
    SESSION.with(|s|{
        let Some(v)=s.players.get(&l.hunter).filter(|p|p.life==*l).and_then(|p|p.clock.completion) else{return false};
        *out=v;true
    })
}
unsafe extern "C" fn suspended(h:u32){unsafe{exit(h,ExitReason::Interrupted)}}
unsafe extern "C" fn reject_resume(_:u32,_:bool,_:u16)->bool{false}
extern "C" fn clear(l:&fhr::Life,t:u32){
    let r=RUN.with(|x|if x.as_ref().is_some_and(|r|same(r,l,t)){x.take()}else{None});
    if r.is_some() && local(*l).is_some(){unsafe{MODE.release(l.hunter)}}
}
pub(super) fn retire(l:fhr::Life){
    if let Some(r)=RUN.with(|x|*x).filter(|r|r.o.life==l){clear(&l,r.o.token)}
}
pub(super) fn end(quest:u32){
    if let Some(r)=RUN.with(|x|*x).filter(|r|r.o.life.quest==quest){retire(r.o.life)}
}
static API:Provider=Provider{probe,qualify,enter,observe,release,clear};
static SETUP:fhr::CrystalBinding=fhr::CrystalBinding{configure,completed};
static ORIGINAL:fhr::OriginalCrystalBinding=fhr::OriginalCrystalBinding{configure:configure_original,terminal_packed};
extern "C" fn register(){
    if unsafe{MODE.register()} && unsafe{mhgu_sdk::service::publish(SERVICE,MAGIC,&API)}{
        unsafe{
            mhgu_sdk::service::publish(fhr::BIND_NAME,fhr::BIND_MAGIC,&SETUP);
            mhgu_sdk::service::publish(fhr::ORIGINAL_CRYSTAL_NAME,fhr::ORIGINAL_CRYSTAL_MAGIC,&ORIGINAL);
        }
    }
}
pub(super) fn install(){controller::when_ready(register)}
