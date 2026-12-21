//! Opt-in independent states. Only the private native settlement path can commit.
use super::*;
use alloc::collections::BTreeSet;

#[path="../../status_guard.rs"]
pub(crate) mod status_guard;
use crate::hunter_clock::zenith_venom;
#[path="../../effects.rs"]
pub(super) mod fx;
#[path="../../native_rules.rs"]
mod native_rules;
#[path="../../element_resistance.rs"]
mod element_resistance;
#[path="../../zenith_venom_protection.rs"]
mod venom_protection;
pub(super) fn publish_effects(){fx::publish();native_rules::publish();}
#[cfg(feature="world-freeze")]
pub(super) fn is_current_quest(q:u32)->bool{SESSION.with(|s|s.quest==q && !s.ended)}

type Guard = (Probe, Review, Verdict);
fn same_guard(a:Option<Guard>, b:Option<Guard>)->bool {
    match (a,b) {
        (Some((p0,r0,v0)),Some((p1,r1,v1))) => core::ptr::fn_addr_eq(p0,p1)
            && core::ptr::fn_addr_eq(r0,r1) && core::ptr::fn_addr_eq(v0,v1),
        (None,None) => true,
        _ => false,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Binding {
    rule:Rule, eligible:Eligible, report:Report, guard:Option<Guard>,
}
pub(super) struct Player {
    pub(super) managed:bool,
    pub(super) clock:hunter_clock::Clock,
    pub(super) life:Life,
    pub(super) active:BTreeMap<u32,Receipt>,
    seen:BTreeMap<(u32,u32),u32>, // owner + live attack address -> generation
    pub(super) effect_seen:BTreeMap<(u32,u32,u32),u32>, // owner, effect, origin -> producer sequence
}
pub(super) struct Session {
    quest:u32,
    ended:bool,
    pub(super) players:BTreeMap<u32,Player>,
    retired:BTreeSet<(u32,u32)>,
}
pub(super) static SESSION:Shared<Session>=Shared::new(Session{
    quest:0,ended:false,players:BTreeMap::new(),retired:BTreeSet::new()
});

// Scope all independent registrations to one hunt. Keep legacy owners intact.
fn reset_bindings(){
    #[cfg(feature="world-freeze")] crate::world_settlement::reset();
    #[cfg(feature="world-freeze")] hunter_clock::absolute_freeze_runtime::reset();
    #[cfg(feature="world-freeze")] hunter_clock::zenith_ice_runtime::reset();
    #[cfg(feature="world-freeze")] hunter_clock::zenith_thunder_runtime::reset();
    #[cfg(feature="world-freeze")] hunter_clock::magnetism_runtime::reset();
    fx::reset();
    OWNERS.with(|all|for o in all.values_mut(){
        for ((row,effect),_) in core::mem::take(&mut o.independent){
            if let Some(r)=o.rows.get_mut(&row){
                r.remove(&effect);
                if r.is_empty(){o.rows.remove(&row);}
            }
        }
        o.rows.retain(|_,r|{r.remove(&fx::TRACK);!r.is_empty()});
        o.live.retain(|_,(_,row,_,_,_)|o.rows.contains_key(row));
    });
    PENDING.with(|q|q.retain(|_,(_,life)|life.is_none()));
}

extern "C" fn bind(quest:u32,owner:u32,r:&Rule,eligible:Eligible,report:Report)->bool {
    bind_rule(quest,owner,r,eligible,report,None)
}
fn bind_rule(quest:u32,owner:u32,r:&Rule,eligible:Eligible,report:Report,guard:Option<Guard>)->bool {
    if quest==0 || owner==0 || r.row>u16::MAX as u32 || r.effect==0 || r.mask==0 ||
        !matches!(r.kind,BODY|GROUND|PROJECTILE) ||
        !status_guard::permits(r.effect,r.mask,guard.is_some()){return false}
    let (valid,new_quest)=SESSION.with(|s|{
        if quest<=s.quest{return (quest==s.quest && !s.ended,false)}
        s.players.clear();s.retired.clear();s.quest=quest;s.ended=false;
        (true,true)
    });
    if !valid{return false}
    if new_quest{reset_bindings()}
    OWNERS.with(|all|{
        let o=all.entry(owner).or_default();
        if o.handlers.contains_key(&r.effect){return false}
        let key=(r.row,r.effect);
        if let Some(b)=o.independent.get(&key){
            return b.rule==*r && core::ptr::fn_addr_eq(b.eligible,eligible)
                && core::ptr::fn_addr_eq(b.report,report) && same_guard(b.guard,guard)
        }
        let row=o.rows.entry(r.row).or_default();
        if row.contains_key(&r.effect){return false}
        row.insert(r.effect,r.mask);
        o.independent.insert(key,Binding{rule:*r,eligible,report,guard});
        true
    })
}

extern "C" fn hit(id:&Life,owner:u32,serial:u32){
    if id.quest==0 || id.actor==0 || id.hunter==0 || owner==0 || serial>65535{return}
    let ok=SESSION.with(|s|{
        if id.quest!=s.quest{return false}
        if s.ended || s.retired.contains(&(id.hunter,id.actor)){return false}
        if let Some(p)=s.players.get(&id.hunter){
            if p.managed && p.life!=*id{return false}
            if p.life.actor>id.actor{return false}
            if p.life==*id{return true}
        }
        s.players.insert(id.hunter,Player{clock:Default::default(),managed:false,life:*id,active:BTreeMap::new(),seen:BTreeMap::new(),effect_seen:BTreeMap::new()});
        true
    });
    if ok {queue(owner,id.hunter,serial,Some(*id))}
}

extern "C" fn active(id:&Life,effect:u32)->bool {
    #[cfg(feature="world-freeze")]
    if effect==ELZ_FREEZE{return crate::world_settlement::freeze::active(id)}
    SESSION.with(|s|s.players.get(&id.hunter).is_some_and(|p|p.life==*id && p.active.contains_key(&effect)))
}
pub(super) extern "C" fn remove(id:&Life,effect:u32)->bool {
    #[cfg(feature="world-freeze")]
    if effect==ELZ_FREEZE{return crate::world_settlement::freeze::remove(id)}
    #[cfg(feature="world-freeze")]
    if effect==ENHANCED_BLAST{return hunter_clock::blast_runtime::remove(*id)}
    if effect==FROSTBITE{return hunter_clock::frost_runtime::remove(*id)}
    #[cfg(feature="world-freeze")]
    if effect==MAGNETISM{return hunter_clock::magnetism_runtime::remove(*id)}
    if matches!(effect,ABSOLUTE_FREEZE|ZENITH_ICE|ZENITH_THUNDER){return false}
    if effect==DARKNESS{hunter_clock::darkness::clear(*id)}
    if effect==HEAVY_SLEEP{
        let had=active(id,effect);
        hunter_clock::heavy_sleep::retire(*id);
        return had
    }
    SESSION.with(|s|s.players.get_mut(&id.hunter).is_some_and(|p|{
        if p.life!=*id{return false}
        if effect==hunter_clock::POISON{p.clock.poison=None}
        if effect==ZENITH_VENOM{p.clock.zenith=None}
        if effect==ZENITH_WATER{p.clock.water=None}
        if effect==ZENITH_FIRE{p.clock.fire=None}
        if effect==ZENITH_DRAGON{p.clock.dragon=None}
        let pending=effect==ZENITH_CRYSTAL_PARALYSIS && p.clock.residual.take().is_some();
        p.active.remove(&effect).is_some()||pending
    }))
}
extern "C" fn leave(id:&Life){
    #[cfg(feature="world-freeze")] hunter_clock::magnetism_runtime::retire(*id);
    #[cfg(feature="world-freeze")] hunter_clock::absolute_freeze_runtime::retire(*id);
    #[cfg(feature="world-freeze")] hunter_clock::zenith_ice_runtime::retire(*id);
    #[cfg(feature="world-freeze")] hunter_clock::zenith_thunder_runtime::retire(*id);
    #[cfg(feature="world-freeze")] crate::world_settlement::leave(*id);
    hunter_clock::darkness::clear(*id);
    hunter_clock::heavy_sleep::retire(*id);
    crate::crystal_owner::retire(*id);
    hunter_clock::zenith_residual::retire(*id);
    SESSION.with(|s|{
        if id.quest==s.quest && !s.ended{
            s.retired.insert((id.hunter,id.actor));
            if s.players.get(&id.hunter).is_some_and(|p|p.life==*id){s.players.remove(&id.hunter);}
        }
    });
    PENDING.with(|q|if q.get(&id.hunter).is_some_and(|(_,life)|life==&Some(*id)){q.remove(&id.hunter);});
}
pub(super) fn death(h:u32){
    if let Some(id)=SESSION.with(|s|s.players.get(&h).map(|p|p.life)){leave(&id)}
}
extern "C" fn end(quest:u32){
    #[cfg(feature="world-freeze")] hunter_clock::absolute_freeze_runtime::end(quest);
    #[cfg(feature="world-freeze")] hunter_clock::zenith_ice_runtime::end(quest);
    #[cfg(feature="world-freeze")] hunter_clock::zenith_thunder_runtime::end(quest);
    hunter_clock::darkness::end(quest);
    hunter_clock::heavy_sleep::end(quest);
    crate::crystal_owner::end(quest);
    hunter_clock::zenith_residual::end(quest);
    if SESSION.with(|s|{
        if quest!=s.quest || s.ended{return false}
        s.players.clear();s.retired.clear();s.ended=true;
        true
    }){reset_bindings()}
}
pub(super) fn retire_source(owner:u32){
    #[cfg(feature="world-freeze")] hunter_clock::magnetism_runtime::retire_source(owner);
    #[cfg(feature="world-freeze")] crate::world_settlement::retire(owner);
    fx::retire(owner);
    SESSION.with(|s|for p in s.players.values_mut(){
        p.seen.retain(|&(o,_),_|o!=owner);
        p.effect_seen.retain(|&(o,_,_),_|o!=owner);
    });
}

fn commit_poison(p:&mut Player,r:&mut Receipt)->u32{
    if let alloc::collections::btree_map::Entry::Vacant(v)=p.active.entry(BAD_POISON){
        r.event.phase=APPLIED;v.insert(*r);
        p.clock.damage_frames=0.;p.clock.poison=Some(0);p.clock.last=None;
    }else{r.event.phase=RETAINED}
    r.event.phase
}
fn commit_zenith(p:&mut Player, r:&mut Receipt, profile:zenith_venom::Profile, driver:zenith_venom::Driver)->u32{
    if p.clock.zenith_ward!=0{return REJECTED}
    if p.clock.zenith.is_some_and(|z| z.tier!=profile.tier){return REJECTED}
    r.event.phase=if p.active.contains_key(&ZENITH_VENOM){RETAINED}else{APPLIED};
    p.clock.zenith=zenith_venom::apply(p.clock.zenith,*r,profile,driver);
    if p.clock.zenith.is_none(){
        p.active.remove(&ZENITH_VENOM);r.event.phase=REJECTED;
    }else{
        p.clock.zenith_frames=0.;p.clock.last=None;
        p.active.insert(ZENITH_VENOM,*r);
    }
    r.event.phase
}
pub(super) fn settle(e:&Event,id:Life,before:i16,after:i16,evade:f32,rules:Evidence){
    if current(id.quest,id.hunter)!=id || (rules.is_empty() && !fx::tracked(e)){return}
    let physical=e.flags&GUARD==0 && evade.is_finite() && evade<=0. && before>after && after>0;
    let fresh=SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&id.hunter).filter(|p|p.life==id) else{return false};
        physical && p.seen.insert((e.owner,e.raw),e.generation)!=Some(e.generation)
    });
    let mut bad_poison_route=false;
    for (b,state) in rules{
        bad_poison_route |= b.rule.effect==BAD_POISON;
        let mut receipt=Receipt{life:id,rule:b.rule,hp_before:before,hp_after:after,
            event:Event{phase:CANDIDATE,effect:b.rule.effect,input:b.rule.mask,..*e}};
        let poison=b.rule.effect==hunter_clock::POISON;
        let zenith=b.rule.effect==ZENITH_VENOM;
        let venom=if zenith { b.guard.and_then(|(probe,_,_)| {
            let profile=zenith_venom::profile(id,&state)?;
            (state.effect_timer==0 && hunter_clock::health_ready(id.hunter)).then_some((profile,probe))
        }) } else { None };
        let allowed=fresh && (!poison || (hunter_clock::ready(id.hunter) && b.guard.is_some() && state.resistance==0))
            && (!zenith || venom.is_some()) && match b.guard{
            Some((_,check,_))=>state.confirmed==1 && state.life==id && state.blocked==0
                && state.slot_available==1 && check(&receipt,&state),
            None=>(b.eligible)(&receipt),
        };
        receipt.event.phase=REJECTED;
        if allowed{
            SESSION.with(|s|{
                if let Some(p)=s.players.get_mut(&id.hunter).filter(|p|p.life==id){
                    if let Some((profile,probe))=venom {
                        commit_zenith(p,&mut receipt,profile,zenith_venom::Driver::Fhl(probe));
                    } else if poison {commit_poison(p,&mut receipt);
                    } else if let alloc::collections::btree_map::Entry::Vacant(v)=p.active.entry(b.rule.effect){
                        receipt.event.phase=APPLIED;
                        v.insert(receipt);
                    }else{receipt.event.phase=RETAINED}
                }
            });
        }
        if current(id.quest,id.hunter)!=id{return}
        if let Some((_,_,v))=b.guard{v(&receipt,&state)}else{(b.report)(&receipt)}
    }
    if fresh && current(id.quest,id.hunter)==id{fx::native(e,id,before,after,bad_poison_route);}
}
pub(super) static BUS:StateApi=StateApi{bind,hit,active,remove,leave,end};

static NEXT:AtomicU32=AtomicU32::new(0);
extern "C" fn begin()->u32{
    if !mhgu_sdk::service::on_game_thread(){return 0}
    let q=SESSION.with(|s|{
        if s.quest!=0 && !s.ended{return 0}
        let Some(q)=s.quest.checked_add(1) else{return 0};
        s.quest=q;s.ended=false;s.players.clear();s.retired.clear();q
    });
    if q!=0{reset_bindings()}
    q
}
extern "C" fn current(q:u32,h:u32)->Life{
    SESSION.with(|s|s.players.get(&h).filter(|p|p.life.quest==q).map(|p|p.life).unwrap_or_default())
}
extern "C" fn born(q:u32,h:u32)->Life{
    if q==0 || h==0 || !mhgu_sdk::service::on_game_thread() ||
        !unsafe{Hunter::from_raw(h)}.is_some_and(|v|v.is_quest() && unsafe{v.is_alive()}){return Life::default()}
    let previous=current(q,h);
    #[cfg(feature="world-freeze")] if previous.actor!=0{
        crate::world_settlement::leave(previous);
        hunter_clock::absolute_freeze_runtime::retire(previous);
        hunter_clock::zenith_ice_runtime::retire(previous);
    }
    if previous.actor!=0{hunter_clock::darkness::clear(previous);hunter_clock::heavy_sleep::retire(previous);crate::crystal_owner::retire(previous);hunter_clock::zenith_residual::retire(previous)}
    let life=SESSION.with(|s|{
        if s.ended || s.quest!=q{return Life::default()}
        let Ok(n)=NEXT.try_update(Relaxed,Relaxed,|v|v.checked_add(1)) else{return Life::default()};
        let life=Life{quest:q,hunter:h,actor:n+1};
        if let Some(old)=s.players.insert(h,Player{clock:Default::default(),life,active:BTreeMap::new(),seen:BTreeMap::new(),effect_seen:BTreeMap::new(),managed:true}){
            s.retired.insert((h,old.life.actor));
        }
        life
    });
    if life.actor!=0{hunter_clock::bind_cure_items(&life)}
    life
}
extern "C" fn deny(_: &Receipt)->bool{false}
extern "C" fn ignore(_: &Receipt){}
extern "C" fn protected(q:u32,o:u32,r:&Rule,f:Probe,g:Review,v:Verdict)->bool{
    if !mhgu_sdk::service::on_game_thread() || !SESSION.with(|s|s.quest==q && !s.ended){
        return false;
    }
    // Shared effects are installed with the final probe/review/verdict in one
    // registration, not as an unprotected row subsequently upgraded by a caller.
    bind_rule(q,o,r,deny,ignore,Some((f,g,v)))
}
pub(super) type Evidence=Vec<(Binding,Protection)>;
pub(super) fn capture(e:&Event,id:Life)->Evidence{
    let managed=SESSION.with(|s|s.players.get(&id.hunter).filter(|p|p.life==id).map(|p|p.managed));
    if managed.is_none(){return Vec::new()}
    let rules=OWNERS.with(|all|all.get(&e.owner).filter(|o|o.live.get(&e.raw)==Some(&(e.serial,e.row,e.generation,e.hde,e.hts)))
        .map(|o|o.independent.range((e.row,0)..=(e.row,u32::MAX)).map(|(_,b)|*b).collect::<Vec<_>>())).unwrap_or_default();
    rules.into_iter().filter_map(|b|{
        let state=if let Some((f,_,_))=b.guard{
            if managed!=Some(true){return None}
            f(&id,e,&b.rule)
        }else{Protection::default()};
        Some((b,state))
    }).collect()
}
pub(super) static AUTHORITY:LifeApi=LifeApi{begin,born,current,bind:protected};
