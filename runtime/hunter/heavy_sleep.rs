//! Zenith heavy sleep: the verified original standing/ground route only.
use super::*;
use crate::independent::SESSION;
use mhgu_sdk::{archive,weapon::{controller::{self,ControllerGroup,ExitReason,HunterController},
    style::{Input,input}}};

const DOZE:u8=0;
const ASLEEP:u8=1;
const WAKING:u8=2;
// The original also reads other input banks. Only actual GU A/B/X/Y edges
// have an already verified cross-platform mapping.
const FACE_MASK:u16=0x01b0;
static READY:AtomicBool=AtomicBool::new(false);
static GROUP:ControllerGroup=ControllerGroup::new(HEAVY_SLEEP,10);
static MODE:HunterController=HunterController{
    slot:0x81c3,enter:Some(enter),suspend:Some(suspend),resume:Some(no_resume),
    ..HunterController::new(&GROUP,1,update,exit)
};
static BANK:action::MotionBanks<1>=action::MotionBanks::new([cr"player\mot\dongshu_sleep\heavy_sleep"]);
static CURRENT:Shared<Option<Run>>=Shared::new(None);

#[derive(Clone,Copy)]
struct Run {
    life:Life, area:u8, phase:u8, remaining:u16, packed:[u16;3],
    source_age:u32, cooldown:u8, mash:bool, completed:bool,
}

fn live(l:Life)->Option<Hunter<'static>>{
    if !mhgu_sdk::service::on_game_thread() ||
        !SESSION.with(|s|s.players.get(&l.hunter).is_some_and(|p|p.life==l && p.managed)){return None}
    unsafe{Hunter::local()}.filter(|a|a.actor_address()==l.hunter && a.is_quest() && unsafe{a.is_alive()})
}
fn ground(a:&Hunter<'_>)->bool{
    let c=a.character();
    !a.airborne() && !unsafe{a.is_restrained() || action::forced(a.actor_address())}
        && c.floor_at(c.position()).is_some_and(f32::is_finite)
}
fn resolve(l:Life)->Option<[u16;3]>{
    if !READY.load(Ordering::Acquire) || !archive::bind(archive::Route{
        namespace:c"dongshu_sleep",archive:cr"arc\dongshu\zenith_heavy_sleep",dependency:None,
    }){return None}
    let mut clips=[0;3];
    for (i,slot) in clips.iter_mut().enumerate(){
        *slot=unsafe{BANK.encode(l.hunter,0,i as u8)}?;
        if unsafe{BANK.group(l.hunter,*slot)}!=Some(0){return None}
    }
    Some(clips)
}
fn play(l:Life,packed:u16,start:f32,blend:f32)->bool{
    let Some(a)=live(l) else{return false};
    let request=u32::from(packed>>8)*1000+u32::from(packed&255);
    (unsafe{action::play_motion(l.hunter,request,start,blend)})==Some(packed) &&
        a.character().packed_motion()==packed && !a.character().motion_ended()
}
// The original downgrade is a Zenith reinforcement, absent from stock GU.
// Ordinary Negate Sleep alone does not meet that reinforcement condition.
pub(crate) fn stock_protection(life:Life,dose:u32)->Option<Protection>{
    if dose==0{return None}
    live(life)?;
    Some(Protection{
        life,confirmed:1,slot_available:1,protection_owner:life.hunter,
        effect_stacks:dose,..Protection::default()
    })
}
pub(crate) fn start(l:Life,mut receipt:Receipt,p:&Protection)->u32{
    if p.resistance==1{return EFFECT_REJECTED}
    if p.resistance!=0 || p.effect_stacks==0{return EFFECT_NO_DRIVER}
    let Some(a)=live(l) else{return EFFECT_REJECTED};
    if CURRENT.with(|x|x.is_some_and(|v|v.life==l && v.area==a.area() &&
        a.current_action()==(16,MODE.slot) && a.character().packed_motion()==v.packed[v.phase as usize])){
        return EFFECT_RETAINED
    }
    if !ground(&a) || a.current_action().0==16 ||
        !unsafe{input::commands_enabled(l.hunter)}{return EFFECT_REJECTED}
    let Some(packed)=resolve(l) else{return EFFECT_NO_DRIVER};
    if !CURRENT.with(|x|{
        if x.is_some(){return false}
        *x=Some(Run{life:l,area:a.area(),phase:DOZE,remaining:0,packed,source_age:0,
            cooldown:0,mash:false,completed:false});
        true
    }){return EFFECT_REJECTED}
    if !unsafe{MODE.start(l.hunter,1)}{
        CURRENT.with(|x|if x.is_some_and(|r|r.life==l){*x=None});
        return EFFECT_REJECTED
    }
    receipt.event.phase=APPLIED;
    let committed=SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l && p.managed) else{return false};
        p.active.insert(HEAVY_SLEEP,receipt);
        true
    });
    if !committed{retire(l);return EFFECT_REJECTED}
    EFFECT_STARTED
}
fn clear_active(l:Life){
    SESSION.with(|s|if let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l){
        p.active.remove(&HEAVY_SLEEP);
    });
}
pub(crate) fn retire(l:Life){
    if CURRENT.with(|x|x.is_some_and(|v|v.life==l)){
        unsafe{MODE.release(l.hunter)};
        CURRENT.with(|x|if x.is_some_and(|v|v.life==l){*x=None});
    }
    clear_active(l);
}
pub(crate) fn end(q:u32){
    if let Some(r)=CURRENT.with(|x|*x).filter(|r|r.life.quest==q){retire(r.life)}
}
pub(crate) fn step(l:Life){
    let Some(r)=CURRENT.with(|x|*x).filter(|r|r.life==l) else{return};
    if live(l).is_none_or(|a|a.area()!=r.area || a.current_action()!=(16,MODE.slot)){
        retire(l);return
    }
    CURRENT.with(|x|if let Some(v)=x.as_mut().filter(|v|v.life==l){
        v.source_age=v.source_age.saturating_add(1);
        if v.phase==ASLEEP{
            v.cooldown=v.cooldown.saturating_sub(1);
            let n=v.mash && v.cooldown==0;
            if n{v.cooldown=3;}
            v.mash=false;
            v.remaining=v.remaining.saturating_sub(1+u16::from(n));
        }
    });
}
unsafe extern "C" fn enter(h:u32,peer:bool,value:u16)->bool{
    let Some(v)=CURRENT.with(|x|*x).filter(|v|v.life.hunter==h && !peer && value==1) else{return false};
    if live(v.life).is_none_or(|a|a.area()!=v.area || !ground(&a)){return false}
    play(v.life,v.packed[DOZE as usize],0.,2.)
}
unsafe extern "C" fn no_resume(_:u32,_:bool,_:u16)->bool{false}
unsafe extern "C" fn update(h:u32,_:&Input)->u32{
    let Some(v)=CURRENT.with(|x|*x).filter(|v|v.life.hunter==h) else{return controller::FINISH};
    let Some(a)=live(v.life).filter(|a|a.current_action()==(16,MODE.slot) && a.area()==v.area && ground(a))
        else{return controller::FINISH};
    let c=a.character();
    if c.packed_motion()!=v.packed[v.phase as usize]{return controller::FINISH}
    let change=match v.phase{
        // EMD phase-1 counter=0. Original distinct updates then reach phase3.
        DOZE if v.source_age>=2 =>Some((ASLEEP,128.,7.)),
        ASLEEP if v.remaining==0 =>Some((WAKING,0.,5.)),
        ASLEEP if unsafe{input::commands_enabled(h) && !input::item_selector_active(h) &&
            input::Buttons::native(h).pressed&FACE_MASK!=0}=>{
            CURRENT.with(|x|if let Some(r)=x.as_mut().filter(|r|r.life==v.life){r.mash=true});
            None
        }
        WAKING if c.motion_ended()=>{
            CURRENT.with(|x|if let Some(r)=x.as_mut().filter(|r|r.life==v.life){r.completed=true});
            return controller::FINISH
        }
        _=>None,
    };
    if let Some((phase,start,blend))=change{
        if !play(v.life,v.packed[phase as usize],start,blend){return controller::FINISH}
        CURRENT.with(|x|if let Some(r)=x.as_mut().filter(|r|r.life==v.life && r.phase==v.phase){
            r.phase=phase;
            if phase==ASLEEP{r.remaining=crate::independent::status_guard::HEAVY_SLEEP_DURATION;}
        });
    }
    0
}
unsafe extern "C" fn exit(h:u32,why:ExitReason){
    let old=CURRENT.with(|x|if x.is_some_and(|r|r.life.hunter==h){x.take()}else{None});
    if let Some(v)=old{
        clear_active(v.life);
        // Exit is tied to actual controller and last real wake frame,
        // not a callback that blindly reports every interruption as finished.
        forge::log::prelude::info!("heavy sleep {:?} native_finish={}",why,v.completed);
    }
}
unsafe extern "C" fn suspend(h:u32){unsafe{exit(h,ExitReason::Interrupted)}}
extern "C" fn view(l:&Life,out:&mut HeavySleepView)->bool{
    if !mhgu_sdk::service::on_game_thread(){return false}
    let Some(r)=CURRENT.with(|x|*x).filter(|r|r.life==*l) else{return false};
    let Some(a)=live(*l).filter(|a|a.area()==r.area && a.current_action()==(16,MODE.slot)) else{return false};
    let packed=a.character().packed_motion();
    if packed!=r.packed[r.phase as usize]{return false}
    *out=HeavySleepView{life:*l,phase:u32::from(r.phase)+1,remaining:r.remaining,packed};
    true
}
static VIEW:HeavySleepState=HeavySleepState{view};
extern "C" fn register(){READY.store(unsafe{MODE.register()},Ordering::Release);}
pub(crate) fn install(){
    if unsafe{mhgu_sdk::service::publish(HEAVY_SLEEP_NAME,HEAVY_SLEEP_MAGIC,&VIEW)}{
        controller::when_ready(register);
    }
}
