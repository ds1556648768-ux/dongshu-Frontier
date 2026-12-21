#![no_std]
extern crate alloc;
mod api;
use api as hunter;
#[path="../../../dongshu-Frontier-SDK/src/hit_receipt.rs"]
mod hit_receipt;
#[path="../../native_hit_receipt.rs"]
mod native_hit_receipt;
mod independent;
mod hunter_clock;
mod crystal_owner;
#[cfg(feature="world-freeze")]
#[path="../../world_settlement.rs"] mod world_settlement;
use api::*;
use alloc::{vec::Vec,collections::BTreeMap};
use mhgu_sdk::{hunter::Hunter,sync::Shared,weapon::style::action};
use core::sync::atomic::{AtomicU32,Ordering::Relaxed};

static LIST:Shared<Vec<Listener>>=Shared::new(Vec::new());
extern "C" fn subscribe(f:Listener){
    LIST.with(|l|if !l.iter().any(|p|core::ptr::fn_addr_eq(*p,f)){l.push(f)});
}
fn emit(e:&Event){
    let n=LIST.with(|l|l.len());
    for i in 0..n {let f=LIST.with(|l|l[i]);f(e);}
}
#[derive(Default)]
struct Owner {
    rows:BTreeMap<u32,BTreeMap<u32,u32>>, // row -> effect -> raw input
    independent:BTreeMap<(u32,u32),independent::Binding>,
    handlers:BTreeMap<u32,&'static Status>,
    live:BTreeMap<u32,(u32,u32,u32,u32,u32)>, // attack address -> serial, row, generation
    totals:BTreeMap<(u32,u32),u32>,
}
static OWNERS:Shared<BTreeMap<u32,Owner>>=Shared::new(BTreeMap::new());
static PENDING:Shared<BTreeMap<u32,(Event,Option<Life>)>>=Shared::new(BTreeMap::new());
static GENERATION:AtomicU32=AtomicU32::new(1);
static SEEN:Shared<BTreeMap<(u32,u32,u32),u32>>=Shared::new(BTreeMap::new());
extern "C" fn register(owner:u32,row:u32,effect:u32,input:u32)->bool{
    if owner==0||effect==0{return false}
    OWNERS.with(|all|{
        let o=all.entry(owner).or_default();
        if o.independent.contains_key(&(row,effect)){return false}
        let rules=o.rows.entry(row).or_default();
        *rules.entry(effect).or_insert(input)==input
    })
}
extern "C" fn attach(owner:u32,effect:u32,s:&'static Status)->bool{
    if owner==0||effect==0{return false}
    OWNERS.with(|all|{
        let o=all.entry(owner).or_default();
        if o.independent.keys().any(|&(_,k)|k==effect){return false}
        let handlers=&mut o.handlers;
        core::ptr::eq(*handlers.entry(effect).or_insert(s),s)
    })
}
fn handler(owner:u32,effect:u32)->Option<&'static Status>{
    OWNERS.with(|all|all.get(&owner)?.handlers.get(&effect).copied())
}
extern "C" fn clear(owner:u32,h:u32,effect:u32){
    OWNERS.with(|all|if let Some(o)=all.get_mut(&owner){
        o.totals.remove(&(h,effect));
    });
    if let Some(s)=handler(owner,effect){(s.clear)(owner,h)}
}
extern "C" fn clear_hunter(h:u32){
    native_hit_receipt::forget_hunter(h);
    independent::death(h);
    PENDING.with(|p|{p.remove(&h);});
    SEEN.with(|s|s.retain(|&(hunter,_,_),_|hunter!=h));
    let active=OWNERS.with(|all|{
        let mut active=Vec::new();
        for (&owner,o) in all.iter_mut(){
            o.totals.retain(|&(hunter,_),_|hunter!=h);
            for &driver in o.handlers.values(){active.push((owner,driver));}
        }
        active
    });
    for (owner,s) in active{(s.clear)(owner,h)}
}
extern "C" fn retire(owner:u32){
    native_hit_receipt::retire(owner);
    independent::retire_source(owner);
    PENDING.with(|p|p.retain(|_,(e,_)|e.owner!=owner));
    SEEN.with(|s|s.retain(|&(_,o,_),_|o!=owner));
    if let Some(o)=OWNERS.with(|all|all.remove(&owner)){
        for s in o.handlers.values(){(s.clear)(owner,0)}
    }
}
extern "C" fn dose(owner:u32,h:u32,effect:u32)->u32{
    OWNERS.with(|all|all.get(&owner).and_then(|o|o.totals.get(&(h,effect)).copied()).unwrap_or(0))
}
extern "C" fn reduce(owner:u32,h:u32,effect:u32,amount:u32)->u32{
    let remaining=OWNERS.with(|all|{
        let total=all.get_mut(&owner)?.totals.get_mut(&(h,effect))?;
        *total=total.saturating_sub(amount);
        Some(*total)
    });
    if remaining==Some(0){clear(owner,h,effect)}
    remaining.unwrap_or(0)
}
extern "C" fn matches(owner:u32,effect:u32,slot:u32,wanted:u32)->bool{
    slot<4 && wanted!=UNKNOWN && handler(owner,effect).is_some_and(|s|(s.action)(owner,slot)==wanted)
}
#[forge::hook(offset=0x168be8)]
unsafe fn init_hde(raw:u32,class:u32,owner:u32,hde:u32,hts:u32,group:u32,targets:u32,source:u32)->u32{
    let result=original!(raw,class,owner,hde,hts,group,targets,source);
    if raw==0{return result}
    // Address reuse invalidates the previous attack even if the owner changed.
    OWNERS.with(|all|for o in all.values_mut(){o.live.remove(&raw);});
    if class!=1||source!=2||hde==0||hts==0{return result}
    let serial=unsafe{((raw+52) as *const u16).read()} as u32;
    emit(&Event{phase:INIT,owner,raw,hde,hts,serial,..Event::default()});
    let lookup:unsafe extern "C" fn(u32,u32)->u32=unsafe{core::mem::transmute((forge::mem::text_addr()+0x70ffc) as usize)};
    OWNERS.with(|all|{
        if let Some(o)=all.get_mut(&owner){
            let mut rows=o.rows.keys().filter(|&&r|unsafe{lookup(owner,r)}==hde);
            if let (Some(&row),None)=(rows.next(),rows.next()){
                o.live.insert(raw,(serial,row,GENERATION.fetch_add(1,Relaxed),hde,hts));
            }
        }
    });
    result
}
extern "C" fn accepted(owner:u32,hunter:u32,serial:u32){
    queue(owner,hunter,serial,None)
}
fn queue(owner:u32,hunter:u32,serial:u32,life:Option<Life>){
    let binding=OWNERS.with(|all|{
        let mut matches=all.get(&owner)?.live.iter().filter(|(_,v)|v.0==serial);
        let (&raw,&(_,row,generation,hde,hts))=matches.next()?;
        matches.next().is_none().then_some((raw,row,generation,hde,hts))
    });
    PENDING.with(|p|{
        p.remove(&hunter);
        if let Some((raw,row,generation,hde,hts))=binding {
            p.insert(hunter,(Event{owner,hunter,serial,raw,row,generation,hde,hts,..Event::default()},life));
        }
    });
}
// Non-HDE adapters may submit a uniquely identified post-settlement candidate.
// The registered driver is responsible for qualifying native outcomes.
extern "C" fn candidate(e:&Event){
    if e.phase!=AFTER || e.owner==0 || e.hunter==0 || e.generation==0 || e.raw==0 {return}
    let rules=OWNERS.with(|all|{
        let o=all.get(&e.owner)?;
        let mut rules=o.rows.get(&e.row)?.clone();
        rules.retain(|&effect,_|effect!=independent::fx::TRACK && effect!=native_hit_receipt::TRACK && !o.independent.contains_key(&(e.row,effect)));
        (!rules.is_empty()).then_some(rules)
    });
    let Some(rules)=rules else{return};
    if SEEN.with(|s|s.insert((e.hunter,e.owner,e.raw),e.generation)==Some(e.generation)){return}
    for (effect,input) in rules{
        let ev=Event{effect,input,phase:api::CANDIDATE,..*e};
        emit(&ev);
        let Some(s)=handler(e.owner,effect) else{continue};
        let old=dose(e.owner,e.hunter,effect);
        let amount=(s.settle)(&ev,old);
        if amount==UNKNOWN || amount==0{continue}
        let total=old.saturating_add(amount);
        if OWNERS.with(|all|{
            let Some(o)=all.get_mut(&e.owner) else{return false};
            o.totals.insert((e.hunter,effect),total);
            true
        }){(s.applied)(&ev,total);}
    }
}
fn consume(e:&Event,life:Option<Life>,before:i16,after:i16,evade:f32,evidence:independent::Evidence){
    if e.owner==0{return}
    if OWNERS.with(|all|all.get(&e.owner).is_some_and(|o|
        o.live.get(&e.raw)==Some(&(e.serial,e.row,e.generation,e.hde,e.hts)))){
        if let Some(id)=life {independent::settle(e,id,before,after,evade,evidence)}
        candidate(e);
    }
}
unsafe fn read<T:Copy>(h:u32,o:u32)->T{unsafe{((h+o) as *const T).read()}}
static DEFENDING:AtomicU32=AtomicU32::new(0);
static GUARDED:AtomicU32=AtomicU32::new(0);
static THROWN:AtomicU32=AtomicU32::new(0);
#[forge::hook(offset=0x2ee508)]
unsafe fn settle(h:u32)->u32{
    let pending=unsafe{read::<u8>(h,12768)}!=0;
    let cursor=unsafe{read::<u8>(h,12776)};
    let serial=if pending&&cursor<20{unsafe{read::<u16>(h,12778+2*u32::from((cursor+19)%20)) as u32}}else{UNKNOWN};
    let (mut e,life)=PENDING.with(|p|p.remove(&h)).filter(|(e,_)|e.serial==serial).unwrap_or_default();
    e.phase=BEFORE;e.hunter=h;e.serial=serial;
    if pending && unsafe{read::<u16>(h,12826)}!=0xffff {e.flags|=SKILL_WINDOW}
    emit(&e);
    let old=DEFENDING.swap(h,Relaxed);
    let prior=GUARDED.swap(0,Relaxed);
    let thrown=THROWN.swap(0,Relaxed);
    #[cfg(feature="world-freeze")]
    let world=if pending && cursor<20 && e.owner==0{
        world_settlement::capture(h,((cursor+19)%20) as u8,serial as u16)
    }else{None};
    #[cfg(feature="world-freeze")] let observe_actor=life.is_some() || world.is_some();
    #[cfg(not(feature="world-freeze"))] let observe_actor=life.is_some();
    let actor=observe_actor.then(||unsafe{Hunter::from_raw(h)}).flatten().filter(|v|v.is_quest());
    #[cfg(feature="world-freeze")]
    let blast_scope=hunter_clock::blast_runtime::begin_hit(h,pending);
    let (before,evade)=actor.map_or((0,0.),|v|unsafe{(read::<i16>(h,5078),v.evade_invulnerability_remaining())});
    let evidence=life.map(|id|independent::capture(&e,id)).unwrap_or_default();
    let native_hit = native_hit_receipt::begin(h,cursor,serial);
    let r=original!(h);
    let after=actor.map_or(0,|_|unsafe{read::<i16>(h,5078)});
    if GUARDED.swap(prior,Relaxed)==h {e.flags|=GUARD}
    if THROWN.swap(thrown,Relaxed)==h {e.flags|=THROWN_FLAG}
    DEFENDING.store(old,Relaxed);
    let (g,s)=unsafe{action::current(h)};
    e.group=g.into();e.slot=s.into();e.result=r;e.phase=AFTER;
    native_hit_receipt::finish(native_hit,&e);
    #[cfg(feature="world-freeze")]
    hunter_clock::blast_runtime::finish_hit(blast_scope,e.flags&GUARD!=0);
    emit(&e);
    #[cfg(feature="world-freeze")]
    if let Some(w)=world {world_settlement::finish(w,before,after,e.flags&GUARD!=0,evade,r);}
    if unsafe{Hunter::from_raw(h)}.is_some_and(|v|v.is_quest() && !unsafe{v.is_alive()}){clear_hunter(h)}else{consume(&e,life,before,after,evade,evidence)}
    r
}
const THROWN_FLAG:u32=api::THROWN;
#[forge::hook(offset=0x2f4a2c)]
unsafe fn power(h:u32)->u32 {
    let r=original!(h);
    if h==DEFENDING.load(Relaxed) {GUARDED.store(h,Relaxed);}
    r
}
#[forge::hook(offset=0x2f22e8)]
unsafe fn recoil(h:u32,yaw:u32,kind:u32,b:u32,c:u32,d:u32)->u32 {
    if h==DEFENDING.load(Relaxed) && matches!(kind,2|4|6|12|13|14|15|18|25|67|80) {THROWN.store(h,Relaxed);}
    let result=original!(h,yaw,kind,b,c,d);
    native_hit_receipt::recoil(h,yaw,kind,result);
    result
}

static API:Api=Api{subscribe,register,accepted,retire,matches,dose,attach,clear,clear_hunter,reduce,candidate};
#[forge::entry]
fn start(){
    if !unsafe{mhgu_sdk::service::publish(NAME,MAGIC,&API)}{return}
    if !unsafe{mhgu_sdk::service::publish(STATE_NAME,STATE_MAGIC,&independent::BUS)}{
        forge::log::prelude::error!("FHR1: state endpoint conflict");
    }
    if !unsafe{mhgu_sdk::service::publish(LIFE_NAME,LIFE_MAGIC,&independent::AUTHORITY)}{
        forge::log::prelude::error!("FHL1 conflict");
    }
    let base=forge::mem::text_addr();
    hunter_clock::install(base);
    independent::publish_effects();
    #[cfg(feature="world-freeze")] world_settlement::install();
    crystal_owner::install();
    forge::install_hook!(base,init_hde);
    forge::install_hook!(base,settle);
    forge::install_hook!(base,power);
    forge::install_hook!(base,recoil);
    native_hit_receipt::publish();
}

