//! Grow native threat only through accepted monster hits and reduce only
//! damage from the resulting, currently engaged native target.
use super::*;
use mhgu_sdk::{combat::collision::hurt::{HurtScene,MonsterSpawn},monster::context::MonsterContext};

const RANGE:f32=1800.;
const WINDOW:f32=6.*60.;
const COOLDOWN:f32=30.*60.;
const BONUS_THREAT:i32=1000;

#[derive(Clone,Copy)]
struct Target {spawn:MonsterSpawn,hits:u8,window:f32,holding:bool}
#[derive(Clone,Copy)]
struct State {actor:u32,equip:u32,target:Option<Target>,cooldown:f32}
const EMPTY:State=State{actor:0,equip:0,target:None,cooldown:0.};
static STATE:Shared<State>=Shared::new(EMPTY);
static INCOMING:Shared<Option<(u32,u8,u16,MonsterSpawn)>>=Shared::new(None);

pub fn clear() {
    STATE.with(|s|*s=EMPTY);
    INCOMING.with(|p|*p=None);
}

pub unsafe fn enabled(h:u32)->bool {
    let eq=read::<u32>(h,5060);
    eq!=0 && points::has(eq+4,points::PROVOCATION_EFFECT)
}

unsafe fn context(h:u32,spawn:MonsterSpawn)->Option<MonsterContext<'static>> {
    let scene=HurtScene::from_raw(h)?;
    let owner=scene.find_spawn(spawn).filter(|m|m.locally_owned())?;
    let raw=owner.character().actor_address();
    let context=MonsterContext::from_raw(raw)?;
    let status=read::<u32>(raw,5160);
    if status==0 || read::<u8>(status,562)!=0 || !context.in_battle() {return None;}
    let pos=read::<[f32;3]>(h,64);
    let mob=read::<[f32;3]>(raw,64);
    let distance=(0..3).map(|i|{let d=pos[i]-mob[i];d*d}).sum::<f32>();
    (distance<=RANGE*RANGE).then_some(context)
}

unsafe fn holding(h:u32,spawn:MonsterSpawn)->bool {
    context(h,spawn).and_then(|m|m.primary_hunter_actor().map(|actor|actor.actor_address()))==Some(h)
}

pub unsafe fn landed(h:u32,equip:u32,target:u32) {
    let Some(spawn)=MonsterSpawn::from_owned_damage_target(h,target) else {return;};
    let slot=read::<u8>(h,4177);
    if slot>=4 {return;}
    let Some(mut monster)=context(h,spawn) else {return;};
    if monster.detected_hunters()&(1<<slot)==0 {return;}
    let add=STATE.with(|s|{
        if s.actor!=h || s.equip!=equip || s.cooldown>0. {return false;}
        if s.target.is_none() {s.target=Some(Target{spawn,hits:0,window:WINDOW,holding:false});}
        let target=s.target.as_mut().unwrap();
        if target.spawn!=spawn {return false;}
        target.hits=target.hits.saturating_add(1).min(3);
        if target.hits>=3 && !target.holding {target.window=WINDOW;}
        target.hits>=3
    });
    if add {monster.add_hunter_threat(slot,BONUS_THREAT);}
}

pub unsafe fn tick(h:u32,equip:u32,frames:f32) {
    if !enabled(h) {clear();return;}
    let target=STATE.with(|s|{
        if s.actor!=h || s.equip!=equip { *s=State{actor:h,equip,..EMPTY}; }
        s.cooldown=batch1::decay(s.cooldown,frames);
        s.target
    });
    let Some(target)=target else {return;};
    let attached=target.hits>=3 && holding(h,target.spawn);
    STATE.with(|s|{
        if target.holding && !attached {
            s.cooldown=COOLDOWN;
            s.target=None;
        }else if let Some(active)=s.target.as_mut() {
            active.holding=attached;
            if !attached {
                active.window=batch1::decay(active.window,frames);
                if active.window==0. {s.target=None;}
            }
        }
    });
}

pub unsafe fn public_progress(h:u32,eq:u32,target:u32)->(u8,f32,f32,bool) {
    let state=STATE.with(|s|*s);
    if (state.actor,state.equip)!=(h,eq) {return (0,0.,0.,false);}
    let active=state.target.filter(|t|target==0 || context(h,t.spawn).is_some_and(|m|m.actor_address()==target));
    active.map_or((0,0.,state.cooldown,false),|t|(t.hits,t.window,state.cooldown,t.holding && holding(h,t.spawn)))
}

pub fn queued(h:u32,cursor:u8,serial:u16,source:Option<MonsterSpawn>) {
    INCOMING.with(|p|*p=source.map(|spawn|(h,cursor,serial,spawn)));
}

pub unsafe fn reduce(h:u32,damage:*mut i32) {
    if h==0 || damage.is_null() || !mhgu_sdk::service::on_game_thread() || local()!=h {return;}
    let Some((actor,cursor,serial,spawn))=INCOMING.with(|p|p.take()) else {return;};
    if actor!=h || cursor>=20 || read::<u8>(h,12776)!=cursor ||
        read::<u16>(h,12778+2*u32::from((cursor+19)%20))!=serial || !enabled(h) {return;}
    if *damage>0 && STATE.with(|s|s.actor==h && s.equip==read(h,5060) &&
        s.target.is_some_and(|target|target.holding && target.spawn==spawn)) && holding(h,spawn) {
        *damage=(*damage*9/10).max(1);
    }
}
