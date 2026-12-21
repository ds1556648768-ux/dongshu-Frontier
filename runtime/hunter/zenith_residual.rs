//! Original recurrent phase only; initial paralysis remains a real native host event.
use super::*;
use crate::independent::{SESSION, remove};
use core::sync::atomic::{AtomicBool,Ordering};
use mhgu_sdk::{archive,weapon::{controller::{self,ControllerGroup,HunterController,ExitReason},style::Input}};

const SOURCE_DURATION:u16=900;
const SOURCE_CADENCE:u32=60;
const SOURCE_PROBABILITY:u32=30;
static READY:AtomicBool=AtomicBool::new(false);
static GROUP:ControllerGroup=ControllerGroup::new(ZENITH_CRYSTAL_PARALYSIS,10);
static MODE:HunterController=HunterController{
    slot:0x81c2,enter:Some(enter),suspend:Some(suspend),resume:Some(no_resume),
    ..HunterController::new(&GROUP,1,update,exit)
};
static BANK:action::MotionBanks<1>=action::MotionBanks::new([cr"player\mot\dongshu_zenith\crystal_paralysis"]);

#[derive(Clone,Copy)]
pub(crate) struct Run{
    request:EffectRequest,receipt:Receipt,token:u32,remaining:u16,
    pending:bool,last_opportunity:Option<u32>,area:u8,
}
#[derive(Clone,Copy)]
struct Playback { life:Life, area:u8, packed:u16, source_tick:u32, ended:bool }
static PLAYING:Shared<Option<Playback>>=Shared::new(None);

fn live(l:Life)->Option<Hunter<'static>>{
    if !mhgu_sdk::service::on_game_thread() ||
        !SESSION.with(|s|s.players.get(&l.hunter).is_some_and(|p|p.life==l && p.managed)){return None}
    unsafe{Hunter::local()}.filter(|a|a.actor_address()==l.hunter && a.is_quest() && unsafe{a.is_alive()})
}
fn ground(a:&Hunter<'_>)->bool{
    let c=a.character();
    // 2A9820 identifies these native paralysis actions. The pending timer
    // is cleared by the action's entry, before the animation has released.
    !matches!(a.current_action(), (64,30..=32|113..=114))
        && !a.airborne() && !unsafe{a.is_restrained() || action::forced(a.actor_address())}
        && c.floor_at(c.position()).is_some_and(f32::is_finite)
}
fn packed(l:Life)->Option<u16>{
    live(l)?;
    let m=unsafe{BANK.encode(l.hunter,0,0)}?;
    (unsafe{BANK.group(l.hunter,m)}==Some(0)).then_some(m)
}
pub(crate) extern "C" fn bind(l:&Life,driver:&ResidualDriver)->bool{
    if !READY.load(Ordering::Acquire) || !archive::bind(archive::Route{
        namespace:c"dongshu_zenith",archive:cr"arc\dongshu\zenith_crystal_paralysis",dependency:None,
    }) || packed(*l).is_none(){return false}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==*l && p.managed) else{return false};
        let d=p.clock.residual_driver.get_or_insert(*driver);
        core::ptr::fn_addr_eq(d.poll,driver.poll) && core::ptr::fn_addr_eq(d.draw,driver.draw)
    })
}
pub(crate) extern "C" fn last(l:&Life,out:&mut ResidualPlayback)->bool{
    SESSION.with(|s|{
        let Some(v)=s.players.get(&l.hunter).filter(|p|p.life==*l).and_then(|p|p.clock.residual_last)
            else{return false};
        *out=v;true
    })
}
// Stock GU lacks the original resistance reinforcement for the residual
// phase. Initial paralysis and its release still require the bound driver.
pub(crate) fn stock_protection(life:Life,token:u32)->Option<Protection>{
    if token==0{return None}
    live(life)?;
    SESSION.with(|s|{
        let player=s.players.get(&life.hunter).filter(|p|p.managed && p.life==life)?;
        player.clock.residual_driver?;
        Some(Protection{
            life,confirmed:1,slot_available:1,protection_owner:life.hunter,
            effect_stacks:token,..Protection::default()
        })
    })
}
pub(crate) fn start(r:EffectRequest,receipt:Receipt,p:&Protection)->u32{
    // Token is the real applied initial-paralysis state, not a native slot or timestamp.
    if p.resistance==1{return EFFECT_REJECTED}
    if p.resistance!=0 || p.effect_stacks==0 || packed(r.life).is_none(){return EFFECT_NO_DRIVER}
    let Some(a)=live(r.life) else{return EFFECT_REJECTED};
    let d=SESSION.with(|s|s.players.get(&r.life.hunter).filter(|x|x.life==r.life)
        .and_then(|x|x.clock.residual_driver));
    let Some(d)=d else{return EFFECT_NO_DRIVER};
    let proof=(d.poll)(&r.life,p.effect_stacks);
    if proof.life!=r.life || proof.initial_token!=p.effect_stacks || proof.initial_phase!=RESIDUAL_INITIAL{
        return EFFECT_NO_DRIVER
    }
    SESSION.with(|s|{
        let Some(h)=s.players.get_mut(&r.life.hunter).filter(|h|h.life==r.life) else{return EFFECT_REJECTED};
        if h.clock.residual.is_some(){return EFFECT_REJECTED}
        h.clock.residual_last=None;
        h.clock.residual=Some(Run{request:r,receipt,token:p.effect_stacks,remaining:SOURCE_DURATION,
            pending:true,last_opportunity:None,area:a.area()});
        EFFECT_QUEUED
    })
}
pub(crate) fn step(l:Life){
    let Some(a)=live(l) else{return};
    let current=SESSION.with(|s|{
        let p=s.players.get(&l.hunter).filter(|p|p.life==l && p.managed)?;
        Some((p.clock.residual?,p.clock.residual_driver?))
    });
    let Some((mut run,d))=current else{return};
    if a.area()!=run.area{remove(&l,ZENITH_CRYSTAL_PARALYSIS);return}
    let f=(d.poll)(&l,run.token);
    let same=f.life==l && f.initial_token==run.token;
    if run.pending {
        if !same || !matches!(f.initial_phase,RESIDUAL_INITIAL|RESIDUAL_RELEASED){
            remove(&l,ZENITH_CRYSTAL_PARALYSIS);return
        }
        if f.initial_phase!=RESIDUAL_RELEASED || f.eligible!=1 || !ground(&a){return}
        run.pending=false;
        run.receipt.event.phase=APPLIED;
        SESSION.with(|s|if let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l){
            p.active.insert(ZENITH_CRYSTAL_PARALYSIS,run.receipt);p.clock.residual=Some(run);
        });
        return
    }
    run.remaining=run.remaining.saturating_sub(1);
    if run.remaining==0 {remove(&l,ZENITH_CRYSTAL_PARALYSIS);return}
    let opportunity=same && f.initial_phase==RESIDUAL_RELEASED && f.eligible==1 &&
        f.phase_valid==1 && f.source_tick%SOURCE_CADENCE==0 &&
        run.last_opportunity.is_none_or(|old|f.source_tick>old) && ground(&a) && a.current_action().0!=16 &&
        PLAYING.with(|x|x.is_none());
    if opportunity{run.last_opportunity=Some(f.source_tick);}
    let commit=SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l &&
            p.clock.residual.is_some_and(|r|r.request==run.request)) else{return false};
        p.clock.residual=Some(run);true
    });
    if opportunity && commit {
        let draw=(d.draw)(&l,run.token,f.source_tick);
        if draw!=u32::MAX && draw%100<SOURCE_PROBABILITY{play(l,run.area,f.source_tick);}
    }
}
fn play(l:Life,area:u8,source_tick:u32){
    let Some(m)=packed(l) else{return};
    if !PLAYING.with(|x|{
        if x.is_some(){return false}
        *x=Some(Playback{life:l,area,packed:m,source_tick,ended:false});true
    }){return}
    if !unsafe{MODE.start(l.hunter,1)}{PLAYING.with(|x|*x=None);}
}
unsafe extern "C" fn no_resume(_:u32,_:bool,_:u16)->bool{false}
unsafe extern "C" fn enter(h:u32,peer:bool,value:u16)->bool{
    let Some(v)=PLAYING.with(|x|*x).filter(|v|v.life.hunter==h && !peer && value==1) else{return false};
    let Some(a)=live(v.life).filter(|a|a.area()==v.area && ground(a)) else{return false};
    let req=u32::from(v.packed>>8)*1000+u32::from(v.packed&255);
    if unsafe{action::play_motion(h,req,0.,0.)}!=Some(v.packed) ||
        a.character().packed_motion()!=v.packed || a.character().motion_ended(){return false}
    record(v,RESIDUAL_STARTED);
    true
}
unsafe extern "C" fn update(h:u32,_:&Input)->u32{
    let Some(v)=PLAYING.with(|x|*x).filter(|v|v.life.hunter==h) else{return controller::FINISH};
    let Some(a)=live(v.life).filter(|a|a.current_action()==(16,MODE.slot) && a.area()==v.area && ground(a))
        else{return controller::FINISH};
    let c=a.character();
    if c.packed_motion()!=v.packed{return controller::FINISH}
    if c.motion_ended(){
        PLAYING.with(|x|if let Some(p)=x.as_mut().filter(|p|p.life==v.life){p.ended=true});
        return controller::FINISH
    }
    0
}
fn record(v:Playback,phase:u32){
    SESSION.with(|s|if let Some(p)=s.players.get_mut(&v.life.hunter).filter(|p|p.life==v.life){
        p.clock.residual_last=Some(ResidualPlayback{life:v.life,source_tick:v.source_tick,phase,packed:v.packed});
    });
}
unsafe extern "C" fn exit(h:u32,why:ExitReason){
    let old=PLAYING.with(|x|if x.is_some_and(|p|p.life.hunter==h){x.take()}else{None});
    if let Some(v)=old{
        record(v,if why==ExitReason::Finished && v.ended {RESIDUAL_FINISHED}else{RESIDUAL_ABORTED});
    }
}
unsafe extern "C" fn suspend(h:u32){unsafe{exit(h,ExitReason::Interrupted)}}
pub(crate) fn retire(l:Life){
    if PLAYING.with(|x|x.is_some_and(|v|v.life==l)){unsafe{MODE.release(l.hunter)};
        PLAYING.with(|x|if x.is_some_and(|v|v.life==l){*x=None});
    }
}
pub(crate) fn end(quest:u32){
    if let Some(v)=PLAYING.with(|x|*x).filter(|v|v.life.quest==quest){retire(v.life);}
}
extern "C" fn register(){READY.store(unsafe{MODE.register()},Ordering::Release);}
pub(crate) fn install(){controller::when_ready(register);}
