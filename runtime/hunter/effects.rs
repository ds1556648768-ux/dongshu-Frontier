//! Additional entry point, sharing the FHR1 native hit receiver and FHT1 drivers.
use super::*;
use super::super::{OWNERS, register};
use crate::hunter_clock::zenith_residual;

// Internal tracking only. Never emitted as a status or accepted through request.
pub(crate) const TRACK:u32=u32::from_le_bytes(*b"FXIN");
#[derive(Clone,Copy)]
struct Source { quest:u32, probe:EffectProbe, native:Option<NativeEffectHit> }
#[derive(Clone,Copy)]
struct Scope { fact:EffectFact, used:u16, bad_poison_route:bool }
static SOURCES:Shared<BTreeMap<u32,Source>>=Shared::new(BTreeMap::new());
static NATIVE:Shared<Option<Scope>>=Shared::new(None);

pub(super) fn reset(){SOURCES.with(|x|x.clear());NATIVE.with(|x|*x=None);}
pub(super) fn retire(owner:u32){SOURCES.with(|x|{x.remove(&owner);});}
fn source(q:u32,owner:u32)->Option<Source>{
    SOURCES.with(|x|x.get(&owner).copied().filter(|c|c.quest==q))
}
extern "C" fn bind_source(q:u32,owner:u32,probe:EffectProbe,native:Option<NativeEffectHit>)->bool{
    if !mhgu_sdk::service::on_game_thread() || q==0 || owner==0 ||
        !SESSION.with(|s|s.quest==q && !s.ended){return false}
    SOURCES.with(|x|{
        let c=x.entry(owner).or_insert(Source{quest:q,probe,native});
        c.quest==q && core::ptr::fn_addr_eq(c.probe,probe) &&
        match (c.native,native){(Some(a),Some(b))=>core::ptr::fn_addr_eq(a,b),(None,None)=>true,_=>false}
    })
}
extern "C" fn track_hit(q:u32,owner:u32,row:u32)->bool{
    if !mhgu_sdk::service::on_game_thread() || row>u16::MAX.into() ||
        !source(q,owner).is_some_and(|s|s.native.is_some()){return false}
    register(owner,row,TRACK,1)
}
pub(super) fn tracked(e:&Event)->bool{
    OWNERS.with(|a|a.get(&e.owner).is_some_and(|o|
        o.rows.get(&e.row).is_some_and(|r|r.get(&TRACK)==Some(&1))))
}
pub(super) fn native(e:&Event,life:Life,before:i16,after:i16,bad_poison_route:bool){
    if !tracked(e){return}
    let Some(f)=source(life.quest,e.owner).and_then(|s|s.native) else{return};
    let fact=EffectFact{life,phase:EFFECT_NATIVE_HIT,event:*e,hp_before:before,hp_after:after};
    let installed=NATIVE.with(|x|{
        if x.is_some(){return false}
        *x=Some(Scope{fact,used:0,bad_poison_route});true
    });
    if !installed{return}
    f(&fact);
    NATIVE.with(|x|*x=None);
}
fn blank(r:&EffectRequest,phase:u32)->EffectFact{
    EffectFact{life:r.life,phase,event:Event{hunter:r.life.hunter,owner:r.owner,effect:r.effect,..Event::default()},
        hp_before:0,hp_after:0}
}
pub(crate) fn tick_fact(r:&EffectRequest)->EffectFact{blank(r,EFFECT_TICK)}

fn admit(r:&EffectRequest)->Result<u16,u32>{
    if !mhgu_sdk::service::on_game_thread() || r.owner==0 || r.sequence==0 ||
        !SESSION.with(|s|s.players.get(&r.life.hunter).is_some_and(|p|p.life==r.life && p.managed)) {
        return Err(EFFECT_REJECTED)
    }
    let effect_bit=match r.effect{
        ZENITH_VENOM=>1,ZENITH_CRYSTAL_PARALYSIS=>2,BAD_POISON=>4,DARKNESS=>8,
        HEAVY_SLEEP=>16,ZENITH_WATER=>32,ZENITH_FIRE=>64,ZENITH_DRAGON=>256,FROSTBITE=>1024,
        #[cfg(feature="world-freeze")] ELZ_FREEZE=>128,
        #[cfg(feature="world-freeze")] ABSOLUTE_FREEZE=>2048,
        #[cfg(feature="world-freeze")] ZENITH_ICE=>4096,
        #[cfg(feature="world-freeze")] ZENITH_THUNDER=>16384,
        #[cfg(feature="world-freeze")] MAGNETISM=>8192,
        #[cfg(feature="world-freeze")] ENHANCED_BLAST=>512,
        _=>return Err(EFFECT_NO_DRIVER),
    };
    let ready=if r.effect==BAD_POISON{hunter_clock::ready(r.life.hunter)}
        else{hunter_clock::health_ready(r.life.hunter)};
    if !ready{return Err(EFFECT_NO_DRIVER)}
    Ok(effect_bit)
}

extern "C" fn request(r:&EffectRequest)->u32{
    if matches!(r.effect,ABSOLUTE_FREEZE|MAGNETISM|ZENITH_THUNDER){return EFFECT_NO_DRIVER}
    let effect_bit=match admit(r){Ok(bit)=>bit,Err(result)=>return result};
    let Some(driver)=source(r.life.quest,r.owner) else{return EFFECT_NO_DRIVER};
    let fact=match r.origin{
        EFFECT_NATIVE_HIT=>{
            let f=NATIVE.with(|x|{
                let s=x.as_ref()?;
                (s.used&effect_bit==0 && s.fact.request(r.effect)==*r &&
                    !(r.effect==FROSTBITE && s.bad_poison_route)).then_some(s.fact)
            });
            let Some(f)=f else{return EFFECT_REJECTED};
            f
        }
        EFFECT_SOURCE_CONTACT|EFFECT_WARD_RECEIPT=>blank(r,r.origin),
        _=>return EFFECT_REJECTED,
    };
    let mut proof=(driver.probe)(r,&fact);
    if r.effect==FROSTBITE && r.origin==EFFECT_NATIVE_HIT && proof.confirmed==0 &&
        proof.life==Life::default() && status_protection().is_none() &&
        let Some(stock)=hunter_clock::frost_runtime::ordinary_ice_compatibility(&fact) {
        proof=stock;
    }
    apply(r,fact,proof,zenith_venom::Driver::Effect(driver.probe,*r),effect_bit)
}

fn status_protection()->Option<&'static StatusProtectionApi>{
    unsafe{mhgu_sdk::service::find_on_game_thread(STATUS_PROTECTION_NAME,STATUS_PROTECTION_MAGIC)}
}

pub(crate) fn shared_protection(call:&StatusApplication)->Option<Protection>{
    let mut p=match status_protection(){
        Some(host)=>(host.read)(&call.life,call.effect),
        // These original slots compare actual elemental resistance with 55.
        // The ordinary water route uses GU's two supported waiver timers.
        None if elemental(call.effect)=>Protection{life:call.life,confirmed:1,
            slot_available:1,protection_owner:call.life.hunter,environment:WATER_STANDARD,
            ..Protection::default()},
        None if call.effect==ZENITH_VENOM=>venom_protection::stock(call.life)?,
        #[cfg(feature="world-freeze")]
        None if call.effect==ABSOLUTE_FREEZE=>hunter_clock::absolute_freeze_runtime::stock_protection(call.life),
        #[cfg(feature="world-freeze")]
        None if call.effect==MAGNETISM=>hunter_clock::magnetism_runtime::stock_protection(call.life),
        None if call.effect==FROSTBITE=>hunter_clock::frost_runtime::stock_protection(call.life,call.parameter)?,
        #[cfg(feature="world-freeze")]
        None if call.effect==ENHANCED_BLAST=>hunter_clock::blast_runtime::stock_protection(call.life)?,
        None if call.effect==HEAVY_SLEEP=>hunter_clock::heavy_sleep::stock_protection(call.life,call.parameter)?,
        None if call.effect==ZENITH_CRYSTAL_PARALYSIS=>zenith_residual::stock_protection(call.life,call.parameter)?,
        None=>return None,
    };
    match call.effect{
        ZENITH_VENOM|ELZ_FREEZE|FROSTBITE=>p.environment=call.parameter,
        DARKNESS|HEAVY_SLEEP|ZENITH_CRYSTAL_PARALYSIS=>p.effect_stacks=call.parameter,
        ZENITH_FIRE=>p.environment=FIRE_ZENITH,
        ZENITH_DRAGON=>p.environment=DRAGON_QUALIFIED,
        _=>(),
    }
    Some(p)
}

extern "C" fn confirmed(call:&StatusApplication)->u32{
    if (matches!(call.effect,ABSOLUTE_FREEZE|ZENITH_ICE) && call.parameter!=0)
        || (call.effect==ZENITH_THUNDER && !matches!(call.parameter,THUNDER_XL_HIT|THUNDER_FOLLOWUP_HIT)){
        return EFFECT_REJECTED
    }
    let r=EffectRequest{life:call.life,owner:call.owner,effect:call.effect,
        origin:EFFECT_SOURCE_CONTACT,sequence:call.sequence};
    let effect_bit=match admit(&r){Ok(bit)=>bit,Err(result)=>return result};
    let Some(proof)=shared_protection(call).or_else(||{
        native_rules::allows_stock_contact(call).then(||native_rules::stock_protection(call.life)).flatten()
    }) else{return EFFECT_NO_DRIVER};
    apply(&r,blank(&r,r.origin),proof,zenith_venom::Driver::Shared(*call),effect_bit)
}

fn elemental(effect:u32)->bool{matches!(effect,ZENITH_WATER|ZENITH_FIRE|ZENITH_DRAGON|ZENITH_ICE|ZENITH_THUNDER)}

fn apply(r:&EffectRequest,fact:EffectFact,mut proof:Protection,venom:zenith_venom::Driver,effect_bit:u16)->u32{
    if proof.confirmed!=1 || proof.life!=r.life || proof.protection_owner!=r.life.hunter{
        return EFFECT_NO_DRIVER
    }
    if r.origin!=EFFECT_NATIVE_HIT && !SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&r.life.hunter).filter(|p|p.life==r.life && p.managed) else{return false};
        let prev=p.effect_seen.entry((r.owner,r.effect,r.origin)).or_insert(0);
        if r.sequence<=*prev{return false}
        *prev=r.sequence;true
    }){return EFFECT_REJECTED}
    if r.origin==EFFECT_WARD_RECEIPT{
        if r.effect!=ZENITH_VENOM || proof.effect_timer==0{return EFFECT_REJECTED}
        return if remove(&r.life,r.effect){EFFECT_CLEARED}else{EFFECT_REJECTED};
    }
    if proof.blocked!=0 || proof.slot_available!=1{return EFFECT_REJECTED}
    if elemental(r.effect){
        let Some(resistance)=element_resistance::current(&r.life,r.effect) else{return EFFECT_NO_DRIVER};
        proof.resistance=resistance;
    }
    if r.origin==EFFECT_NATIVE_HIT && !NATIVE.with(|x|{
        let Some(s)=x.as_mut().filter(|s|s.used&effect_bit==0 && s.fact.request(r.effect)==*r) else{return false};
        s.used|=effect_bit;true
    }){return EFFECT_REJECTED}
    #[cfg(feature="world-freeze")]
    if r.effect==ELZ_FREEZE{return crate::world_settlement::freeze::start_direct(r,&proof)}
    let mut receipt=Receipt{
        life:r.life,rule:Rule{row:fact.event.row,source:0,kind:r.origin,effect:r.effect,mask:0},
        event:Event{phase:CANDIDATE,serial:if r.origin==EFFECT_NATIVE_HIT{fact.event.serial}else{r.sequence},
            generation:r.sequence,effect:r.effect,..fact.event},hp_before:fact.hp_before,hp_after:fact.hp_after,
    };
    #[cfg(feature="world-freeze")]
    if r.effect==ENHANCED_BLAST{return hunter_clock::blast_runtime::start(r.life,receipt,&proof)}
    if r.effect==FROSTBITE{return hunter_clock::frost_runtime::start(r.life,receipt,&proof)}
    #[cfg(feature="world-freeze")]
    if r.effect==ABSOLUTE_FREEZE{return hunter_clock::absolute_freeze_runtime::start(r.life,receipt,&proof)}
    #[cfg(feature="world-freeze")]
    if r.effect==ZENITH_ICE{return hunter_clock::zenith_ice_runtime::start(r.life,receipt,&proof)}
    #[cfg(feature="world-freeze")]
    if r.effect==ZENITH_THUNDER{
        let zenith_venom::Driver::Shared(contact)=venom else{return EFFECT_NO_DRIVER};
        return hunter_clock::zenith_thunder_runtime::start(r.life,receipt,&proof,contact.parameter);
    }
    #[cfg(feature="world-freeze")]
    if r.effect==MAGNETISM{
        let zenith_venom::Driver::Shared(contact)=venom else{return EFFECT_NO_DRIVER};
        return hunter_clock::magnetism_runtime::start(receipt,&proof,contact.parameter)
    }
    if r.effect==ZENITH_CRYSTAL_PARALYSIS{return zenith_residual::start(*r,receipt,&proof)}
    if r.effect==DARKNESS{return hunter_clock::darkness::start(r.life,receipt,&proof)}
    if r.effect==HEAVY_SLEEP{return hunter_clock::heavy_sleep::start(r.life,receipt,&proof)}
    if r.effect==ZENITH_WATER{return hunter_clock::zenith_water::start(r.life,receipt,&proof)}
    if r.effect==ZENITH_FIRE{return hunter_clock::zenith_fire::start(r.life,receipt,&proof)}
    if r.effect==ZENITH_DRAGON{return hunter_clock::zenith_dragon::start(r.life,receipt,&proof)}
    if r.effect==BAD_POISON{
        if proof.resistance!=0 || proof.effect_timer!=0 {
            return if matches!(proof.resistance,0|1){EFFECT_REJECTED}else{EFFECT_NO_DRIVER}
        }
        return SESSION.with(|s|{
            let Some(p)=s.players.get_mut(&r.life.hunter).filter(|p|p.life==r.life && p.managed) else{
                return EFFECT_REJECTED
            };
            if commit_poison(p,&mut receipt)==APPLIED{EFFECT_STARTED}else{EFFECT_RETAINED}
        });
    }
    let Some(profile)=zenith_venom::profile(r.life,&proof) else{return EFFECT_NO_DRIVER};
    if proof.effect_timer!=0{return EFFECT_REJECTED}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&r.life.hunter).filter(|p|p.life==r.life && p.managed) else{
            return EFFECT_REJECTED
        };
        if r.origin==EFFECT_NATIVE_HIT && p.active.get(&r.effect).is_some_and(|old|
            old.event.owner==r.owner && old.event.raw==receipt.event.raw &&
            old.event.generation==receipt.event.generation){return EFFECT_REJECTED}
        match commit_zenith(p,&mut receipt,profile,venom){
            APPLIED=>EFFECT_STARTED,RETAINED=>EFFECT_REFRESHED,_=>EFFECT_REJECTED,
        }
    })
}
static APPLICATION:StatusApplicationApi=StatusApplicationApi{apply:confirmed};
static BUS:EffectApi=EffectApi{bind_source,track_hit,request,
    bind_residual:zenith_residual::bind,last_residual:zenith_residual::last};
pub(super) fn publish(){
    if unsafe{mhgu_sdk::service::publish(EFFECT_NAME,EFFECT_MAGIC,&BUS)}{
        if !unsafe{mhgu_sdk::service::publish(STATUS_APPLICATION_NAME,STATUS_APPLICATION_MAGIC,&APPLICATION)}{
            forge::log::prelude::error!("FHA1 conflict");
        }
        zenith_residual::install();
        hunter_clock::heavy_sleep::install();
        hunter_clock::zenith_fire::publish();
        hunter_clock::zenith_dragon::publish();
    }else{
        forge::log::prelude::error!("FHE1 conflict");
    }
}
