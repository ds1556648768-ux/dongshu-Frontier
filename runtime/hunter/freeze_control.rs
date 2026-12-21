//! Shared proven ground freeze control. Air physics and unknown input stay disabled.
use super::{contract::{FreezeClock,Playback,can_enter,playback},*};
use core::sync::atomic::{AtomicBool,Ordering};
use mhgu_sdk::weapon::{controller::{self,ControllerGroup,ExitReason,HunterController},
    style::{Input,action,input}};
#[path="freeze_pose.rs"] mod pose;
use pose::{FreezeClips,Phase};

#[derive(Clone,Copy,PartialEq,Eq)]
enum Source{
    World(WorldTicket),
    Direct(EffectRequest),
}
impl Source{
    fn owner(self)->u32{
        match self{Self::World(t)=>t.owner,Self::Direct(r)=>r.owner}
    }
}

const SLOT:u16=0x81c4;
static READY:AtomicBool=AtomicBool::new(false);
static GROUP:ControllerGroup=ControllerGroup::new(ELZ_FREEZE,10);
static MODE:HunterController=HunterController{slot:SLOT,enter:Some(enter),suspend:Some(suspend),
    resume:Some(no_resume),..HunterController::new(&GROUP,1,update,exit)};

#[derive(Clone,Copy)]
struct Run{
    life:Life,area:u8,source:Source,clips:FreezeClips,clock:FreezeClock,phase:Phase,
    admitted:bool,completed:bool,last_tick:u64,
}
static CURRENT:Shared<Option<Run>>=Shared::new(None);
static LAST:Shared<Option<FreezeView>>=Shared::new(None);

pub(super) fn qualification()->Option<&'static FreezeQualification>{
    unsafe{mhgu_sdk::service::find_on_game_thread(FREEZE_QUAL_NAME,FREEZE_QUAL_MAGIC)}
}
fn live(life:Life)->Option<Hunter<'static>>{
    if !mhgu_sdk::service::on_game_thread() ||
        !independent::SESSION.with(|s|s.players.get(&life.hunter).is_some_and(|p|p.managed && p.life==life)){return None}
    unsafe{Hunter::local()}.filter(|a|a.actor_address()==life.hunter &&
        a.is_quest() && unsafe{a.is_alive()})
}
fn alive(life:Life,area:u8)->Option<Hunter<'static>>{
    live(life).filter(|a|a.area()==area)
}
fn ground(h:&Hunter<'_>)->bool{
    !h.airborne() && !unsafe{h.is_restrained() || action::forced(h.actor_address())} &&
        h.character().floor_at(h.character().position()).is_some_and(f32::is_finite)
}
pub(super) fn start(receipt:&WorldReceipt,rule:&WorldSourceRule,p:&FreezePermit){
    let t=receipt.result.ticket;
    let qualified=p.life==t.life && p.confirmed==1 && p.blocked==0 && p.slot_available==1;
    if !can_enter(receipt.result.outcome,receipt.hp_after,qualified,p.route==FREEZE_GROUND,true){return}
    if !qualification().is_some_and(|q|(q.review)(receipt,rule,p)){return}
    let _=begin(t.life,t.area,Source::World(t));
}

pub(crate) fn start_direct(request:&EffectRequest,proof:&Protection)->u32{
    if proof.environment!=u32::from(FREEZE_GROUND){return EFFECT_REJECTED}
    let Some(a)=live(request.life) else{return EFFECT_REJECTED};
    begin(request.life,a.area(),Source::Direct(*request))
}

fn begin(life:Life,area:u8,source:Source)->u32{
    let Some(a)=alive(life,area) else{return EFFECT_REJECTED};
    if active(&life){return EFFECT_RETAINED}
    if CURRENT.with(|r|r.is_some()) || !ground(&a) || a.current_action().0==16 ||
        !unsafe{input::commands_enabled(life.hunter)}{return EFFECT_REJECTED}
    if !READY.load(Ordering::Acquire){return EFFECT_NO_DRIVER}
    let Some(clips)=pose::resolve(life.hunter) else{return EFFECT_NO_DRIVER};
    CURRENT.with(|r|*r=Some(Run{life,area,source,clips,clock:FreezeClock::new(),
        phase:Phase::Freeze,admitted:false,completed:false,last_tick:0}));
    if !unsafe{MODE.start(life.hunter,1)} ||
       !alive(life,area).is_some_and(|a|a.current_action()==(16,SLOT)) ||
       !pose::is_current(life.hunter,clips,Phase::Freeze) ||
       pose::completed(life.hunter,clips,Phase::Freeze){
        retire_run(life);
        return EFFECT_REJECTED
    }
    let admitted=CURRENT.with(|v|v.as_mut().filter(|r|r.life==life && r.source==source).is_some_and(|r|{
        r.admitted=true;
        true
    }));
    if !admitted{return EFFECT_REJECTED}
    LAST.with(|v|if v.is_some_and(|x|x.life==life){*v=None});
    EFFECT_STARTED
}
fn view_of(r:Run,phase:u32)->FreezeView{
    let mut view=FreezeView{life:r.life,owner:r.source.owner(),phase,
        remaining:r.clock.remaining,packed:r.clips.packed(r.phase),..FreezeView::default()};
    if let Source::World(t)=r.source{
        view.owner_epoch=t.owner_epoch;
        view.shell=t.shell;
        view.attack_epoch=t.attack_epoch;
        view.pending_epoch=t.pending_epoch;
    }
    view
}
fn retire_run(life:Life){
    if CURRENT.with(|v|v.is_some_and(|r|r.life==life)){
        if unsafe{Hunter::local()}.is_some_and(|a|a.actor_address()==life.hunter && a.is_quest()){
            unsafe{MODE.release(life.hunter)}
        }
        CURRENT.with(|v|if v.is_some_and(|r|r.life==life){*v=None});
    }
}
pub(super) fn retire(life:Life){
    retire_run(life);
    LAST.with(|v|if v.is_some_and(|r|r.life==life){*v=None});
}
pub(crate) fn active(life:&Life)->bool{
    let mut out=FreezeView::default();
    view(life,&mut out) && matches!(out.phase,FREEZE_ACTIVE|FREEZE_RECOVERING)
}
pub(crate) fn remove(life:&Life)->bool{
    if !mhgu_sdk::service::on_game_thread(){return false}
    let had=CURRENT.with(|v|v.is_some_and(|r|r.life==*life && r.admitted));
    retire(*life);
    had
}
pub(super) fn owner_gone(owner:u32){
    if let Some(life)=CURRENT.with(|v|v.filter(|r|r.source.owner()==owner).map(|r|r.life)){retire(life)}
    LAST.with(|v|if v.is_some_and(|r|r.owner==owner){*v=None});
}
pub(super) fn reset(){
    if let Some(life)=CURRENT.with(|v|v.map(|r|r.life)){retire(life)}
    LAST.with(|v|*v=None);
}
pub(crate) fn step(life:Life,tick:u64){
    let Some(r)=CURRENT.with(|v|*v).filter(|r|r.life==life && r.admitted &&
        matches!(r.phase,Phase::Freeze)) else{return};
    if !alive(life,r.area).is_some_and(|a|a.current_action()==(16,SLOT) && ground(&a)) ||
       !pose::is_current(life.hunter,r.clips,Phase::Freeze) ||
       pose::completed(life.hunter,r.clips,Phase::Freeze){retire(life);return}
    if tick<=r.last_tick || r.clock.remaining==0{return}
    let n=qualification().map_or(0,|p|(p.qualified_inputs)(&life,tick));
    CURRENT.with(|v|if let Some(run)=v.as_mut().filter(|x|x.life==life && x.source==r.source && x.last_tick<tick){
        run.clock.step(n);run.last_tick=tick;
    });
}
unsafe extern "C" fn enter(h:u32,peer:bool,value:u16)->bool{
    let Some(r)=CURRENT.with(|v|*v).filter(|r|r.life.hunter==h && !peer && value==1) else{return false};
    alive(r.life,r.area).is_some_and(|a|ground(&a)) &&
        pose::play(h,r.clips,Phase::Freeze,0.,0.)
}
unsafe extern "C" fn no_resume(_:u32,_:bool,_:u16)->bool{false}
unsafe extern "C" fn update(h:u32,_:&Input)->u32{
    let Some(r)=CURRENT.with(|v|*v).filter(|r|r.life.hunter==h) else{return controller::FINISH};
    if !alive(r.life,r.area).is_some_and(|a|a.current_action()==(16,SLOT) && ground(&a)){
        return controller::FINISH
    }
    if !r.admitted{return 0}
    match playback(matches!(r.phase,Phase::Recovery),r.clock.remaining,
        pose::is_current(h,r.clips,r.phase),pose::completed(h,r.clips,r.phase)){
        Playback::Hold=>(),
        Playback::Interrupt=>return controller::FINISH,
        Playback::Finish=>{
            CURRENT.with(|v|if let Some(x)=v.as_mut().filter(|x|x.life==r.life && x.source==r.source){x.completed=true});
            return controller::FINISH
        }
        Playback::Recover=>{
            if !pose::play(h,r.clips,Phase::Recovery,0.,0.){return controller::FINISH}
            CURRENT.with(|v|if let Some(x)=v.as_mut().filter(|x|x.life==r.life && x.source==r.source){x.phase=Phase::Recovery});
        }
    }
    0
}
unsafe extern "C" fn exit(h:u32,why:ExitReason){
    let old=CURRENT.with(|v|if v.is_some_and(|r|r.life.hunter==h){v.take()}else{None});
    if let Some(r)=old.filter(|r|r.admitted){
        let phase=if r.completed && why==ExitReason::Finished{FREEZE_FINISHED}else{FREEZE_INTERRUPTED};
        LAST.with(|v|*v=Some(view_of(r,phase)));
    }
}
unsafe extern "C" fn suspend(h:u32){unsafe{exit(h,ExitReason::Interrupted)}}
extern "C" fn view(id:&Life,out:&mut FreezeView)->bool{
    if !mhgu_sdk::service::on_game_thread() || !independent::SESSION.with(|s|
        s.players.get(&id.hunter).is_some_and(|p|p.managed && p.life==*id)){return false}
    if let Some(r)=CURRENT.with(|v|*v).filter(|r|r.life==*id && r.admitted){
        if !alive(*id,r.area).is_some_and(|a|a.current_action()==(16,SLOT) && ground(&a)) ||
           !pose::is_current(id.hunter,r.clips,r.phase) ||
           pose::completed(id.hunter,r.clips,r.phase){return false}
        *out=view_of(r,match r.phase{Phase::Freeze=>FREEZE_ACTIVE,Phase::Recovery=>FREEZE_RECOVERING});
        return true
    }
    if let Some(v)=LAST.with(|v|*v).filter(|v|v.life==*id){*out=v;true}else{false}
}
static VIEW:FreezeApi=FreezeApi{view};
extern "C" fn native_facts(id:&Life,out:&mut FreezeNativeFacts)->bool{
    if !mhgu_sdk::service::on_game_thread(){return false}
    let Some(a)=unsafe{Hunter::local()}.filter(|a|a.actor_address()==id.hunter &&
        a.is_quest() && unsafe{a.is_alive()}) else{return false};
    let Some(source_tick)=independent::SESSION.with(|s|s.players.get(&id.hunter)
        .filter(|p|p.managed && p.life==*id).map(|p|p.clock.tick)) else{return false};
    let flags=u8::from(a.airborne())*FFN_AIRBORNE |
        u8::from(unsafe{action::forced(id.hunter)})*FFN_FORCED |
        u8::from(unsafe{a.is_restrained()})*FFN_RESTRAINED |
        u8::from(unsafe{input::commands_enabled(id.hunter)})*FFN_COMMANDS |
        u8::from(unsafe{input::item_selector_active(id.hunter)})*FFN_ITEM_SELECTOR |
        u8::from(a.character().floor_at(a.character().position()).is_some_and(f32::is_finite))*FFN_FLOOR_VALID;
    let evade_left=unsafe{a.evade_invulnerability_remaining()};
    if !evade_left.is_finite(){return false}
    let mut native_freeze=FreezeView::default();
    let phase=if view(id,&mut native_freeze) &&
       matches!(native_freeze.phase,FREEZE_ACTIVE|FREEZE_RECOVERING){
        native_freeze.phase
    }else{0};
    let (native_group,native_slot)=a.current_action();
    *out=FreezeNativeFacts{life:*id,native_group,native_slot,packed:a.character().packed_motion(),
        area:a.area(),flags,source_tick,evade_left,freeze_phase:phase};
    true
}
static NATIVE_FACTS:FreezeNativeFactsApi=FreezeNativeFactsApi{view:native_facts};
extern "C" fn register(){READY.store(unsafe{MODE.register()},Ordering::Release);}
pub(super) fn install(){
    if unsafe{mhgu_sdk::service::publish(FREEZE_VIEW_NAME,FREEZE_VIEW_MAGIC,&VIEW)}{
        // FFN1 is read only. It cannot assert original immunities on its own.
        let _=unsafe{mhgu_sdk::service::publish(FREEZE_NATIVE_FACTS_NAME,FREEZE_NATIVE_FACTS_MAGIC,&NATIVE_FACTS)};
        controller::when_ready(register);
    }
}
