//! Class2 native pending adapter. Always fail closed if the normal SDK source is absent.
use super::*;
#[path="world_freeze_contract.rs"] pub(super) mod contract;
#[path="freeze_control.rs"] pub(super) mod freeze;

#[derive(Clone,Copy)]
struct Binding{rule:WorldSourceRule,observe:Option<WorldObserve>}
type Tag=(u32,u32,u16,u16,u16);
static RULES:Shared<BTreeMap<Tag,Binding>>=Shared::new(BTreeMap::new());
static LAST:Shared<BTreeMap<u32,(Life,u64)>>=Shared::new(BTreeMap::new());

fn tag(owner:u32,generation:u32,family:u16,row:u16,hts:u16)->Tag{(owner,generation,family,row,hts)}
extern "C" fn bind(rule:&WorldSourceRule,observe:Option<WorldObserve>)->bool{
    if !mhgu_sdk::service::on_game_thread() || rule.quest==0 || rule.owner==0 || rule.owner_epoch==0 ||
       rule.family==0 || !independent::is_current_quest(rule.quest) {return false}
    if match rule.effect{
        0=>rule.mask!=0 || rule.source_parameter!=0 || observe.is_none(),
        ELZ_FREEZE=>rule.family!=166 || rule.mask!=ELZ_FREEZE_SOURCE_MASK ||
            rule.source_parameter==0,
        _=>true,
    }{return false}
    let key=tag(rule.owner,rule.owner_epoch,rule.family,rule.row,rule.hts_group);
    RULES.with(|v|{
        let b=v.entry(key).or_insert(Binding{rule:*rule,observe});
        b.rule==*rule && match (b.observe,observe){
            (Some(x),Some(y))=>core::ptr::fn_addr_eq(x,y),(None,None)=>true,_=>false,
        }
    })
}
fn live_life(h:u32)->Option<Life>{
    let a=unsafe{Hunter::local()}.filter(|a|a.actor_address()==h && a.is_quest() && unsafe{a.is_alive()})?;
    independent::SESSION.with(|s|s.players.get(&a.actor_address()).filter(|p|p.managed).map(|p|p.life))
}
fn world_api()->Option<&'static WorldPendingProvider>{
    unsafe{mhgu_sdk::service::find_on_game_thread(WORLD_PENDING_NAME,WORLD_PENDING_MAGIC)}
}
pub(super) struct Pending{
    ticket:WorldTicket,p:FreezePermit,b:Binding,provider:&'static WorldPendingProvider,
}
pub(super) fn capture(h:u32,slot:u8,serial:u16)->Option<Pending>{
    if !mhgu_sdk::service::on_game_thread() || serial==u16::MAX ||
       !RULES.with(|rows|!rows.is_empty()) {return None}
    let life=live_life(h)?;
    let provider=world_api()?;
    let mut ticket=WorldTicket::default();
    if !(provider.capture)(&life,slot,serial,&mut ticket) || ticket.life!=life ||
       ticket.class!=2 || ticket.source!=2 || ticket.pending_slot!=slot || ticket.serial!=serial ||
       ticket.owner==0 || ticket.owner_epoch==0 || ticket.shell==0 || ticket.attack_epoch==0 ||
       ticket.pending_epoch==0{return None}
    let target=unsafe{Hunter::local()}.filter(|a|a.actor_address()==h)?;
    if target.area()!=ticket.area{return None}
    let b=RULES.with(|v|v.get(&tag(ticket.owner,ticket.owner_epoch,ticket.source_family,ticket.source_row,ticket.hts_group)).copied())?;
    if b.rule.quest!=life.quest{return None}
    let p=if b.rule.effect==ELZ_FREEZE{
        freeze::qualification().map_or_else(FreezePermit::default,|f|(f.before)(&ticket,&b.rule))
    }else{FreezePermit::default()};
    Some(Pending{ticket,p,b,provider})
}
pub(super) fn finish(p:Pending,before:i16,after:i16,guard:bool,evade:f32,native:u32){
    let ticket=p.ticket;
    // Fainted lives still give a verified physical receipt before cleanup.
    if !independent::SESSION.with(|s|s.players.get(&ticket.life.hunter).is_some_and(|x|x.managed && x.life==ticket.life)) ||
       !unsafe{Hunter::local()}.is_some_and(|a|a.actor_address()==ticket.life.hunter && a.is_quest() && a.area()==ticket.area) {
        return
    }
    let key=tag(ticket.owner,ticket.owner_epoch,ticket.source_family,ticket.source_row,ticket.hts_group);
    if !RULES.with(|r|r.get(&key).is_some_and(|b|b.rule==p.b.rule)){return}
    let mut result=WorldResult::default();
    if !(p.provider.conclude)(&ticket,native,&mut result) || result.ticket!=ticket ||
       !contract::observed(result.outcome,before,after,guard,evade,result.non_damage_reason,p.b.rule.non_damage_reason){
        return
    }
    if !LAST.with(|v|{
        let prev=v.get(&ticket.life.hunter).filter(|x|x.0==ticket.life).map_or(0,|x|x.1);
        if !contract::fresh(&ticket,&result.ticket,ticket.pending_epoch,prev){return false}
        v.insert(ticket.life.hunter,(ticket.life,ticket.pending_epoch));true
    }){return}
    let r=WorldReceipt{result,hp_before:before,hp_after:after,native_result:native};
    if p.b.rule.effect==ELZ_FREEZE{freeze::start(&r,&p.b.rule,&p.p);}
    if let Some(f)=p.b.observe{f(&r)}
}
pub(super) fn retire(owner:u32){
    RULES.with(|r|r.retain(|k,_|k.0!=owner));
    freeze::owner_gone(owner);
}
pub(super) fn leave(life:Life){
    LAST.with(|v|if v.get(&life.hunter).is_some_and(|x|x.0==life){v.remove(&life.hunter);});
    freeze::retire(life);
}
pub(super) fn reset(){
    RULES.with(|v|v.clear());
    LAST.with(|v|v.clear());
    freeze::reset();
}
static API:WorldSettlementApi=WorldSettlementApi{bind};
pub(super) fn install(){
    let _=unsafe{mhgu_sdk::service::publish(WORLD_OUTCOME,WORLD_OUTCOME_MAGIC,&API)};
    freeze::install();
}
