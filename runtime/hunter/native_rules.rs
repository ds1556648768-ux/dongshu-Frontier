//! Native attack rules. FHL1 owns quest and life, FHR1 owns the actual settlement.
use super::*;

#[repr(C)]
struct Provider { sample:Probe, review:Review, report:Verdict }
fn provider()->Option<&'static Provider>{
    unsafe{mhgu_sdk::service::find_on_game_thread(c"dongshu::FrontierProtectionV1",u32::from_le_bytes(*b"FHP1"))}
}

pub(super) fn allows_stock_contact(call:&StatusApplication)->bool{
    call.effect==BAD_POISON && provider().is_none() &&
        SESSION.with(|s|s.quest==call.life.quest && !s.ended) &&
        OWNERS.with(|all|all.get(&call.owner).is_some_and(|owner|
            owner.independent.values().any(|binding|binding.rule.effect==BAD_POISON &&
                same_guard(binding.guard,Some((sample,review,report))))))
}

pub(super) fn stock_protection(life:Life)->Option<Protection>{
    let hunter=unsafe{Hunter::local()}?;
    if hunter.actor_address()!=life.hunter || !hunter.is_quest() ||
        !unsafe{hunter.is_alive()}{return None}
    Some(Protection{life,confirmed:1,slot_available:1,
        protection_owner:life.hunter,..Protection::default()})
}

extern "C" fn sample(l:&Life,e:&Event,r:&Rule)->Protection{
    if e.phase!=BEFORE || e.raw==0 || e.generation==0 || e.hde==0 || e.hts==0 ||
        e.serial==UNKNOWN || e.row!=r.row || e.hunter!=l.hunter || current(l.quest,l.hunter)!=*l {
        return Protection::default()
    }
    if let Some(p)=provider(){return (p.sample)(l,e,r)}
    fx::shared_protection(&StatusApplication{life:*l,owner:e.owner,
        sequence:e.generation,effect:r.effect,parameter:0})
        .or_else(||stock_protection(*l)).unwrap_or_default()
}
extern "C" fn review(r:&Receipt,p:&Protection)->bool{
    if p.protection_owner!=r.life.hunter || p.effect_timer!=0 || p.resistance!=0{return false}
    provider().is_none_or(|bus|(bus.review)(r,p))
}
extern "C" fn report(r:&Receipt,p:&Protection){
    forge::log::prelude::info!("BRKP row={} source={} serial={} hp={}->{} phase={}",
        r.rule.row,r.rule.source,r.event.serial,r.hp_before,r.hp_after,r.event.phase);
    if let Some(bus)=provider(){(bus.report)(r,p)}
}
extern "C" fn bind(q:u32,owner:u32,r:&Rule)->bool{
    // The catalog checks the exact original mask. Other effects need their
    // own eligibility rules before accepting native-only registrations.
    r.effect==BAD_POISON && protected(q,owner,r,sample,review,report)
}
static BUS:NativeRules=NativeRules{bind};
pub(super) fn publish(){
    if !unsafe{mhgu_sdk::service::publish(NATIVE_RULE_NAME,NATIVE_RULE_MAGIC,&BUS)}{
        forge::log::prelude::error!("FHN1 conflict");
    }
}
