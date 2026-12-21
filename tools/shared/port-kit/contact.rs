use crate::contact_api::*;
use alloc::vec::Vec;
use mhgu_sdk::{service,monster::context::MonsterContext,sync::Shared};
struct Entry{life:Life,seq:u64,listener:Option<Listener>}
static ENTRIES:Shared<(u32,bool,Vec<Entry>)>=Shared::new((0,false,Vec::new()));
extern "C" fn bind(id:Life,f:Listener)->bool{
 if !service::on_game_thread() || id.quest_epoch==0 || id.actor_epoch==0 || id.actor_key==0{return false}
 ENTRIES.with(|(q,closed,list)|{
   // Only HQC1.start can open a quest. A stale or speculative bind must
   // never release another actor's live subscription.
   if *closed || id.quest_epoch!=*q{return false}
   let next=Entry{life:id,seq:0,listener:Some(f)};
   if let Some(x)=list.iter_mut().find(|x|x.life.actor_key==id.actor_key){
     if x.listener.is_some() || id.actor_epoch<=x.life.actor_epoch{return false}
     *x=next;
   }else{list.push(next)}
   true
 })
}
extern "C" fn retire(id:Life)->bool{
 service::on_game_thread() && ENTRIES.with(|(_,_,v)|v.iter_mut().find(|x|x.life==id).and_then(|x|x.listener.take()).is_some())
}
extern "C" fn end(epoch:u32)->bool{
 service::on_game_thread() && ENTRIES.with(|(q,closed,v)|{
  if *q!=epoch || *closed || epoch==0{return false}
  v.clear();*closed=true;true
 })
}
static API:Api=Api{bind,retire,end};

extern "C" fn start(quest:u32)->u32{
 if !service::on_game_thread() || quest==0 || !matches!(mhgu_sdk::scene::Scene::current(),Some(mhgu_sdk::scene::Scene::Quest(q)) if q.number()==quest){return 0}
 ENTRIES.with(|(q,closed,list)|{
    if *q!=0 && !*closed{return 0}
    let Some(epoch)=q.checked_add(1) else{return 0};
    list.clear();*q=epoch;*closed=false;epoch
 })
}
static COORDINATOR:Coordinator=Coordinator{start};
pub fn publish(){
 if !unsafe{service::publish(NAME,MAGIC,&API)} || !unsafe{service::publish(COORD,COORD_MAGIC,&COORDINATOR)}{
    forge::log::prelude::error!("HCM1/HQC1 conflict")
 }
}
// Same GU 1.4 roster lookup as MonsterContext::hunter_positions.
// Never dereference an owner pointer taken from an unverified collision.
fn roster_slot(owner:u32)->Option<u8>{
 if owner==0{return None}
 let base=forge::mem::text_addr();
 let mgr=unsafe{((base+0x1885b58) as *const u32).read()};
 if mgr==0{return None}
 let at:unsafe extern "C" fn(u32,u32)->u32=unsafe{core::mem::transmute(base+0x276748)};
 (0u8..4).find(|&slot|unsafe{at(mgr,slot.into())==owner && mhgu_sdk::hunter::is_quest(owner)})
}
pub fn capture(actor:u32,part:u32,hit:u32,shape:u32,p:u32,e:u32)->Option<Contact>{
 if !service::on_game_thread(){return None}
 let life=ENTRIES.with(|(_,_,v)|v.iter().find(|x|x.life.actor_key==actor && x.listener.is_some()).map(|x|x.life))?;
 if unsafe{MonsterContext::from_raw(actor)}?.kind().0!=life.gu_species{return None}
 let mut c=Contact{life,contact_seq:0,accepted_queue_amount:0,gu_part:part,hunter_slot:255,source_category:0,
 element_channel:u16::MAX,physical:f32::NAN,elemental:f32::NAN,outcome:0};
 if hit==0 || shape==0 || part>255{return Some(c)}
 let h=hit as *const u8;
 let word=|i:usize|unsafe{h.add(i).cast::<u32>().read_unaligned()};
 let owner=match unsafe{h.add(16).read()}{0=>word(12),2=>word(112),_=>return Some(c)};
 let Some(slot)=roster_slot(owner) else{return Some(c)};
 if owner==0 || unsafe{h.add(109).read()!=1 || h.add(58).read()==0x1d ||
    (shape as *const u8).add(8).read()!=part as u8} || word(72)&0x208000!=0{return Some(c)}
 c.source_category=if unsafe{h.add(16).read()}==0 && owner==word(12) && word(48)&0x18021==0x20{
    crate::origin::DIRECT
 }else if let Some(kind)=unsafe{crate::origin::projectile(owner,hit)}{kind}else{return Some(c)};
 c.hunter_slot=slot;
 let (a,b)=(f32::from_bits(p),f32::from_bits(e));
 if a.is_finite() && a>=0.{c.physical=a}
 if b.is_finite() && b>=0.{c.elemental=b}
 let channel=word(72)&0x2f0;
 if matches!(channel,16|32|64|128|512) || channel==0 && b==0.{
   c.element_channel=channel as u16;
   if c.physical.is_finite() && c.elemental.is_finite(){c.outcome=1}
 }
 Some(c)
}
pub fn deliver(mut c:Contact,ret:i32){
 if ret<=0{return}
 let callback=ENTRIES.with(|(_,_,v)|{
   let x=v.iter_mut().find(|x|x.life==c.life)?;
   let f=x.listener?;
   x.seq=x.seq.checked_add(1)?;
   c.contact_seq=x.seq;c.accepted_queue_amount=ret as u32;
   Some(f)
 });
 if let Some(f)=callback{f(c)}
}
