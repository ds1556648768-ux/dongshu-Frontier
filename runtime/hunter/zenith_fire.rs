//! Shared Zenith fire cadence and native GU health settlement.
use super::*;

use crate::independent::status_guard::{FIRE_CADENCE, FIRE_CAP_FLOOR as CAP_FLOOR, FIRE_DURATION as DURATION, FIRE_RESISTANCE as RESISTANCE};
const HP:u32=5078;
const CAP:u32=5080;
const RED:u32=5082;
const ADJUST_CAP:u32=0x2a490c;

#[derive(Clone,Copy)]
pub(crate) struct Run {
    remaining:u16,
}

extern "C" fn bind(id:&Life,source:FireFrameSource)->bool {
    if !mhgu_sdk::service::on_game_thread() || !health_ready(id.hunter){return false}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&id.hunter).filter(|p|p.life==*id && p.managed) else{return false};
        if let Some(old)=p.clock.fire_source{return core::ptr::fn_addr_eq(old,source)}
        p.clock.fire_source=Some(source);
        true
    })
}

pub(crate) fn start(id:Life,mut receipt:Receipt,proof:&Protection)->u32 {
    if proof.environment!=FIRE_ZENITH || proof.resistance>=RESISTANCE{return EFFECT_REJECTED}
    let cap_fn=forge::mem::text_addr()+ADJUST_CAP;
    if unsafe{(cap_fn as *const [u32;2]).read()}!=[0xe92d4070,0xe1a06002]{return EFFECT_NO_DRIVER}
    let Some((source,tick))=SESSION.with(|s|{
        let p=s.players.get(&id.hunter).filter(|p|p.life==id && p.managed)?;
        Some((p.clock.fire_source?,p.clock.tick))
    }) else{return EFFECT_NO_DRIVER};
    let mut frame=FireFrame::default();
    if !source(&id,tick,&mut frame) || frame.em166_qualified>1{return EFFECT_NO_DRIVER}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&id.hunter).filter(|p|p.life==id && p.managed) else{return EFFECT_REJECTED};
        if p.clock.fire.is_some(){return EFFECT_RETAINED}
        p.clock.fire=Some(Run{remaining:DURATION});
        receipt.event.phase=APPLIED;
        p.active.insert(ZENITH_FIRE,receipt);
        EFFECT_STARTED
    })
}

const fn cadence(strength:u8,em166_qualified:u8)->(u16,i16) {
    let row=match (em166_qualified,strength){
        (1,55)|(_,b'C')=>3,
        (1,54)|(_,b'B')=>2,
        (_,b'A')=>1,
        _=>0,
    };
    FIRE_CADENCE[row]
}

const fn plan(hp:i16,red:i16,cap:i16,damage:i16)->(i16,i16,i16) {
    let hp_after=if hp>damage{hp-damage}else{0};
    let red_after=if hp>=red{hp_after}else{red-damage};
    let cap_after=if hp_after>0 && cap-damage>CAP_FLOOR{cap-damage}else{cap};
    (hp_after,red_after,cap_after)
}

pub(super) fn step(id:Life,tick:u64){
    let Some((r,source))=SESSION.with(|s|{
        let p=s.players.get(&id.hunter).filter(|p|p.life==id && p.managed)?;
        let _=p.clock.fire?;
        Some((*p.active.get(&ZENITH_FIRE)?,p.clock.fire_source?))
    }) else{return};
    let mut frame=FireFrame::default();
    if !source(&id,tick,&mut frame) || frame.em166_qualified>1{
        remove(&id,ZENITH_FIRE);
        return;
    }
    if frame.action_lock!=0{return}
    let Some((elapsed,expired))=SESSION.with(|s|{
        let p=s.players.get_mut(&id.hunter).filter(|p|p.life==id)?;
        let run=p.clock.fire.as_mut()?;
        run.remaining-=1;
        Some((DURATION-run.remaining,run.remaining==0))
    }) else{return};
    let (period,damage)=cadence(frame.strength,frame.em166_qualified);
    if frame.phase%period==0 {
        pay(id,r,elapsed,damage);
    }
    if expired{remove(&id,ZENITH_FIRE);}
}

fn pay(id:Life,r:Receipt,elapsed:u16,damage:i16){
    let h=id.hunter;
    if !health_ready(h){remove(&id,ZENITH_FIRE);return}
    let [hp,red,cap]=[HP,RED,CAP].map(|field|unsafe{read::<i16>(h,field)});
    if hp<=0 || hp>cap || cap>150 || !(0..=cap).contains(&red){remove(&id,ZENITH_FIRE);return}
    let (hp_target,red_target,cap_target)=plan(hp,red,cap,damage);
    let native=native_debit(h,damage as u16);
    let Some(actor)=local(h) else{return};
    if !SESSION.with(|s|s.players.get(&h).is_some_and(|p|p.life==id)){return}
    let hp_after=unsafe{read::<i16>(h,HP)};
    let alive=unsafe{actor.is_alive()};
    let mut paid=hp_after==hp_target;
    if alive && paid && hp_after>0 {
        // Class 1 damage preserves the red endpoint on nonlethal loss.
        // FIRE has its own red-endpoint rule. Set it before applying GU's
        // native effective-cap delta so its usual HP/RED clamps still apply.
        unsafe{((h+RED) as *mut i16).write(red_target)};
        if cap_target!=cap {
            let set_cap:unsafe extern "C" fn(u32,i32,u32)->u32=
                unsafe{core::mem::transmute((forge::mem::text_addr()+ADJUST_CAP) as usize)};
            unsafe{set_cap(h,-i32::from(damage),1)};
        }
        paid=unsafe{read::<i16>(h,HP)==hp_target && read::<i16>(h,CAP)==cap_target &&
            read::<i16>(h,RED)==red_target.min(cap_target)};
    }
    SESSION.with(|s|{
        if let Some(p)=s.players.get_mut(&h).filter(|p|p.life==id){
            p.clock.last=Some(HealthReceipt{life:id,effect:ZENITH_FIRE,owner:r.event.owner,
                serial:r.event.serial,generation:r.event.generation,step:u32::from(elapsed),
                before:hp,after:hp_after,native,paid:u32::from(paid)});
        }
    });
    if !alive{clear_hunter(h)}else if !paid{remove(&id,ZENITH_FIRE);}
}

static API:FireHealthApi=FireHealthApi{bind};
pub(crate) fn publish(){
    if !unsafe{mhgu_sdk::service::publish(FIRE_HEALTH_NAME,FIRE_HEALTH_MAGIC,&API)}{
        forge::log::prelude::error!("FFH1 conflict");
    }
}
