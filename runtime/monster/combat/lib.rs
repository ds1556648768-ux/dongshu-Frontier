#![no_std]
extern crate alloc;
#[allow(unused_imports,dead_code)]
#[path="../../dongshu-Frontier-SDK/src/mod.rs"] mod bindings;
mod crystal;
mod receipt;
mod session;
mod map_host;
use bindings::{runtime::{Api,Actor,Shot,MAGIC,NAME,VERSION},crystal::Policy,hunter,performance::Loop};
use mhgu_sdk::{service,particle,sync::Shared,geometry::{world_offset,Angle},scene::Scene,
    monster::{context::MonsterContext,world::WorldAttack,network}};
use alloc::{collections::BTreeMap,vec::Vec};
use core::sync::atomic::{AtomicU32,Ordering};
static API:Api=Api{version:VERSION,size:core::mem::size_of::<Api>() as u32,
    spawn,keep,cancel,step,steps,distance,inside,exposure,watch,stop,pose,fx_begin,fx_claim,fx_alive,fx_drop,fx_retire,fx_pose,music,loop_cue,cue_due,audio_window,send,credit,sequence,issue,accept,forget,hit,retire,settle,ready,probe,review,report,clear,update,
    observe:session::observe,finish:session::finish,transfer:session::transfer,
};
#[used]
#[unsafe(no_mangle)]
pub static DONGSHU_RUNTIME_MARK:&str="GU-Mod-Provenance:v1|frontier-combat-runtime|1.4.2|冻树|FRT1";
#[forge::entry]
fn start(){
    if !unsafe{service::publish(NAME,MAGIC,&API)}{
        forge::log::prelude::error!("FRT1 duplicate provider");
    }else{map_host::install();bindings::runtime::finish_startup();forge::log::prelude::info!("FRT1 ready 1.4.2");}
}

extern "C" fn spawn(actor:Actor,a:&WorldAttack,pitch:u16)->u32{
    let Some(mut c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return 0};
    
    c.spawn_world_attack_with_pitch(a,pitch).unwrap_or(0)
}
extern "C" fn keep(actor:Actor,id:u32,p:&[f32;3],swept:bool)->bool{
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return false};
    
    if id==0||!p.iter().all(|v|v.is_finite()){return false}
    if swept{c.sustain_world_attack_swept(id,*p)}else{c.sustain_world_attack(id,*p);true}
}
extern "C" fn cancel(actor:Actor,id:u32){
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return};
    if id!=0{c.cancel_world_attack(id)}}
extern "C" fn steps(elapsed:&mut f32,dt:f32)->u32{
    if !dt.is_finite()||dt<=0.{return 0}
    *elapsed+=dt;
    let n=(*elapsed/2.) as u32;*elapsed%=2.;n
}
extern "C" fn step(c:Actor,s:&mut Shot,n:u32){
    if s.id==0||s.life==0{return}
    let expire=n>=s.life;
    for _ in 0..n.min(s.life-1){
        s.at=world_offset(s.at,Angle::from_units(s.yaw),[0.,0.,s.speed]);
        s.speed*=s.multiplier;s.life-=1;
        if !keep(c,s.id,&s.at,false){break}
    }
    if expire || !s.at.iter().all(|v|v.is_finite()){cancel(c,s.id);s.id=0;}
}
extern "C" fn distance(t:f32,v:f32,a:f32)->f32{t*(v+0.5*a*(t-1.).max(0.))}
extern "C" fn inside(at:&[f32;3],p:&[f32;3],radius:f32,height:f32)->bool{
    let [x,y,z]=core::array::from_fn(|i|p[i]-at[i]);
    y.abs()<=height && x*x+z*z<=radius*radius
}
extern "C" fn exposure(elapsed:&mut f32,span:f32,period:f32,empty:bool)->i32{
    if !period.is_finite()||period<=0.||!span.is_finite(){return 0}
    if span>0.{*elapsed+=span}else{*elapsed=0.}
    let ticks=(*elapsed/period) as i32;
    *elapsed-=ticks as f32*period;
    if empty{*elapsed=0.}
    ticks
}

// The team owns the native release hook. Our registry never holds its lock during GU calls.
static LIVE:Shared<BTreeMap<u32,(u32,u32,u32)>>=Shared::new(BTreeMap::new());
static NEXT:AtomicU32=AtomicU32::new(1);
fn token()->u32{loop{let t=NEXT.fetch_add(1,Ordering::Relaxed);if t!=0{return t}}}
extern "C" fn release(u:u32){LIVE.with(|m|m.remove(&u));}
extern "C" fn watch(cb:particle::OnRelease)->bool{particle::observe_release(cb)}
unsafe extern "C" fn stop(u:u32){if u!=0{unsafe{particle::stop_unit(u)}}}
unsafe extern "C" fn pose(u:u32,p:&[f32;3],a:&[u16;3]){if u!=0{unsafe{particle::pose_world_unit(u,*p,*a)}}}
extern "C" fn fx_begin()->u32{if watch(release){token()}else{0}}
unsafe extern "C" fn fx_claim(u:u32,client:u32,actor:u32,id:u32){
    if u!=0 && id!=0{LIVE.with(|m|m.insert(u,(client,actor,id)));}
}
extern "C" fn fx_alive(u:u32,id:u32)->bool{LIVE.with(|m|m.get(&u).is_some_and(|v|v.2==id))}
extern "C" fn fx_drop(u:u32,id:u32){
    if LIVE.with(|m|m.get(&u).is_some_and(|v|v.2==id)&&m.remove(&u).is_some()){unsafe{stop(u)}}
}
extern "C" fn fx_retire(client:u32,actor:u32){
    let victims:Vec<_>=LIVE.with(|m|m.iter().filter(|(_,v)|v.0==client && (actor==0||v.1==actor))
        .map(|(&u,v)|(u,v.2)).collect());
    for (u,id) in victims{fx_drop(u,id)}
}
extern "C" fn fx_pose(u:u32,id:u32,p:&[f32;3],a:&[u16;3]){
    if fx_alive(u,id){unsafe{pose(u,p,a)}}
}

extern "C" fn music(old:u32,requested:u32,base:u32,last:u32,bridge:u32,final_phase:bool)->u32{
    if !final_phase{base}else if old==bridge || (old==base && requested==base){bridge}else{last}
}
unsafe extern "C" fn loop_cue(ptr:*const Loop,n:u32,room:u8,phase:u8,committed:bool,cinematic:bool)->u32{
    if cinematic||ptr.is_null(){return u32::MAX}
    unsafe{core::slice::from_raw_parts(ptr,n as usize)}.iter()
        .find(|v|v.room==room && v.phase==phase && (!v.committed_only||committed))
        .map_or(u32::MAX,|v|v.cue.into())
}
extern "C" fn cue_due(t:f32,start:f32,end:f32,active:bool)->bool{
    active && start.is_finite() && end.is_finite() && start<=t && t<end
}
extern "C" fn audio_window(area:u8,clip:u16,playing:u16,frame:f32,end:u32,last:&mut f32)->u8{
    if playing!=clip || !(0. ..end as f32).contains(&frame) || frame<=*last{return 0}
    *last=frame;
    if Scene::active_area()==Some(area){2}else{1}
}

static ORDERS:Shared<BTreeMap<u32,network::ActionSequence>>=Shared::new(BTreeMap::new());
extern "C" fn sequence()->u32{
    let id=token();ORDERS.with(|m|m.insert(id,Default::default()));id
}
extern "C" fn issue(id:u32)->u16{ORDERS.with(|m|m.get_mut(&id).map_or(0,|v|v.issue()))}
extern "C" fn accept(id:u32,actor:Actor,serial:u16)->bool{
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return false};
    
    !c.locally_owned() && c.health().0!=0 && ORDERS.with(|m|m.get_mut(&id).is_some_and(|v|v.accept(&c,serial)))
}
extern "C" fn forget(id:u32){ORDERS.with(|m|m.remove(&id));}
extern "C" fn send(actor:Actor,w:&[u32;4])->bool{
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return false};
    
    c.locally_owned() && c.health().0!=0 && c.network_controller().is_some() && network::send(&c,w)
}
extern "C" fn credit(actor:Actor,slot:u8)->bool{
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return false};
    c.locally_owned() && slot<4}
extern "C" fn hit(actor:u32,hunter:u32,serial:u16){
    if let Some(api)=hunter::api(){receipt::accepted(actor,hunter,serial,api)}
}
extern "C" fn retire(actor:u32,out:&mut [u32;2]){*out=receipt::retire(actor).into()}
extern "C" fn settle(owner:u32,h:u32,serial:u16,e:&hunter::Event,unique:bool,allowed:bool)->u8{
    if e.phase!=hunter::AFTER||e.hunter!=h||e.serial!=serial as u32{return 0}
    if owner==0||h==0||(e.owner!=owner && !(unique && e.owner==0))||e.flags&hunter::GUARD!=0||!allowed{1}else{2}
}
extern "C" fn ready()->bool{crystal::ready()}
extern "C" fn probe(l:&hunter::Life,e:&hunter::Event,r:&hunter::Rule,p:&Policy)->hunter::Protection{crystal::probe(l,e,r,p)}
extern "C" fn review(r:&hunter::Receipt,s:&hunter::Protection,p:&Policy)->bool{crystal::review(r,s,p)}
extern "C" fn report(r:&hunter::Receipt,s:&hunter::Protection){crystal::report(r,s)}
extern "C" fn clear(l:hunter::Life){crystal::clear(l)}
extern "C" fn update(s:&hunter::HunterStep,p:&Policy,original:bool,out:&mut hunter::CrystalCompletion)->bool{
    let mut done=false;
    crystal::update(s,p,original,|r|{*out=*r;done=true;});done
}
