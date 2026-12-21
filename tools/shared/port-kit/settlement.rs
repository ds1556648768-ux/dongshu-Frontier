//! Single primary encounter. Bind once before the first eligible native attack.
use crate::{fhr::*,state_rows::RULES};
use mhgu_sdk::{hunter::Hunter,monster::{context::MonsterContext,hit::HunterHit},sync::Shared};
#[derive(Clone,Copy)]
struct Owner{q:u32,actor:u32,local:u32}
static OWNER:Shared<Option<Owner>>=Shared::new(None);
static LAST:Shared<Option<(Receipt,Protection)>>=Shared::new(None);
#[repr(C)]
pub struct Provider{pub sample:Probe,pub review:Review,pub report:Verdict}
pub(crate) fn provider()->Option<&'static Provider>{
    unsafe{mhgu_sdk::service::find_on_game_thread(c"dongshu::FrontierProtectionV1",u32::from_le_bytes(*b"FHP1"))}
}
extern "C" fn sample(l:&Life,e:&Event,r:&Rule)->Protection{
    provider().map_or_else(Protection::default,|p|(p.sample)(l,e,r))
}
extern "C" fn review(r:&Receipt,s:&Protection)->bool{
    provider().is_some_and(|p|(p.review)(r,s))
}
extern "C" fn report(r:&Receipt,s:&Protection){
    LAST.with(|v|*v=Some((*r,*s)));
    if let Some(p)=provider(){(p.report)(r,s)}
}
pub unsafe extern "C" fn spawn(ctx:&mut MonsterContext){
    begin_with(ctx,|q,actor,api|RULES.iter().all(|r|(api.bind)(q,actor,r,sample,review,report)));
}
/// Single primary owner. A consumer chooses one binding path per encounter.
pub fn begin_with(ctx:&MonsterContext,bind:impl FnOnce(u32,u32,&LifeApi)->bool){
    if !ctx.locally_owned() || !crate::slay_spawn::in_quest() || OWNER.with(|v|v.is_some()){return}
    let actor=ctx.actor_address();
    let (Some(api),Some(states))=(lifecycle(),states()) else{return};
    let q=(api.begin)();
    if q==0{return}
    if !bind(q,actor,api){
        if let Some(bus)=crate::fhr::api(){(bus.retire)(actor)}
        (states.end)(q);return
    }
    OWNER.with(|v|*v=Some(Owner{q,actor,local:0}));
    update(ctx);
}
pub fn destroy(actor:u32){
    let Some(o)=OWNER.with(|v|if v.is_some_and(|x|x.actor==actor){v.take()}else{None}) else{return};
    if let Some(s)=states(){(s.end)(o.q)}
    if let Some(a)=api(){(a.retire)(actor)}
    LAST.with(|v|*v=None);
}
pub fn update(ctx:&MonsterContext){
    let Some(o)=OWNER.with(|v|*v).filter(|o|o.actor==ctx.actor_address()) else{return};
    if !crate::slay_spawn::in_quest(){destroy(o.actor);return}
    let (Some(api),Some(bus))=(lifecycle(),states()) else{return};
    let Some(h)=(unsafe{Hunter::local()}).filter(|x|x.is_quest()) else{return};
    let raw=h.actor_address();
    if o.local!=raw && o.local!=0{
        let old=(api.current)(o.q,o.local);
        if old.actor!=0{(bus.leave)(&old)}
    }
    let id=(api.current)(o.q,raw);
    if !unsafe{h.is_alive()}{
        if id.actor!=0{(bus.leave)(&id)}
        LAST.with(|v|*v=None);
        return
    }
    if id.actor==0 && (api.born)(o.q,raw).actor==0{return}
    OWNER.with(|v|if let Some(owner)=v.as_mut().filter(|x|x.q==o.q){owner.local=raw});
}
pub extern "C" fn hit(ctx:&MonsterContext,hit:&mut HunterHit){
    if !ctx.locally_owned() || !crate::slay_spawn::in_quest(){return}
    let Some(o)=OWNER.with(|v|*v).filter(|o|o.actor==ctx.actor_address() && o.local==hit.hunter().actor_address()) else{return};
    let Some(api)=lifecycle() else{return};
    let life=(api.current)(o.q,o.local);
    if life.actor!=0{settled_hit(life,ctx,hit)}
}
