//! Track original motion points independently for each accepted monster part.
use super::*;
use alloc::{collections::BTreeMap,vec::Vec};
use mhgu_sdk::combat::{collision::hurt::MonsterSpawn,melee::BLADE_CONTACT_OFFSETS};

#[derive(Clone,Copy)]
struct Motion {
    hunter:u32,
    source:u32,
    serial:u16,
    points:u16,
}
static MOTIONS:Shared<BTreeMap<u32,Motion>>=Shared::new(BTreeMap::new());

struct Part {
    spawn:MonsterSpawn,
    part:u8,
    points:u16,
    remaining:f32,
}
static PARTS:Shared<(u32,u32,Vec<Part>)>=Shared::new((0,0,Vec::new()));

pub fn forget(hit:u32){
    if mhgu_sdk::service::on_game_thread() {MOTIONS.with(|motions|{motions.remove(&hit);});}
}

pub fn clear(){
    PARTS.with(|state|{state.0=0;state.1=0;state.2.clear();});
    MOTIONS.with(|motions|motions.clear());
}

pub fn tick(h:u32,eq:u32,frames:f32){
    PARTS.with(|state|{
        if (state.0,state.1)!=(h,eq) || unsafe {!points::has(eq+4,points::BREAKTHROUGH_EFFECT)} {
            state.0=h;state.1=eq;state.2.clear();
        }
        state.2.retain_mut(|part|{
            part.remaining=batch1::decay(part.remaining,frames);
            part.remaining>0.
        });
    });
}

unsafe fn motion(h:u32,hit:u32,source:u32,row:u32){
    if h==0 || row==0 || local()!=h {return;}
    let points=read::<i16>(row,4);
    forget(hit);
    if points<=0 {return;}
    let value=Motion{hunter:h,source,serial:read(hit,52),points:points as u16};
    MOTIONS.with(|motions|{motions.insert(hit,value);});
}

// HDP and HDS use their original signed motion points before the weapon,
// gauge, true attack, and ammunition/coating multipliers touch hit+56.
#[forge::hook(offset=0x168960)]
unsafe fn hdp(hit:u32,owner_kind:u32,h:u32,row:u32,shape:u32,group:u32,mode:u32,kind:u32)->u32 {
    let result=original!(hit,owner_kind,h,row,shape,group,mode,kind);
    if owner_kind==0 && BLADE_CONTACT_OFFSETS.contains(&hit.wrapping_sub(h)) &&
        mhgu_sdk::service::on_game_thread() {motion(h,hit,h,row);}
    result
}

#[forge::hook(offset=0x168e98)]
unsafe fn hds(hit:u32,owner_kind:u32,source:u32,row:u32,shape:u32,group:u32,mode:u32,kind:u32)->u32 {
    let result=original!(hit,owner_kind,source,row,shape,group,mode,kind);
    if owner_kind==2 && source!=0 && matches!(hit.wrapping_sub(source),5032|5216) &&
        mhgu_sdk::service::on_game_thread() {
        let shot=read::<u32>(source,4972);
        if shot!=0 && matches!(read::<u32>(shot,4),42|52) {motion(read(shot,12),hit,source,row);}
    }
    result
}

pub unsafe fn finalize_projectile(hit:u32,source:u32){
    MOTIONS.with(|motions|{
        if let Some(entry)=motions.get_mut(&hit).filter(|entry|entry.source==source) {
            entry.serial=read(hit,52);
        }
    });
}

pub unsafe fn points_for_hit(h:u32,hit:u32)->Option<u16>{
    MOTIONS.with(|motions|motions.get(&hit).copied()).filter(|row|
        row.hunter==h && row.source==read::<u32>(hit,12) && row.serial==read::<u16>(hit,52))
        .map(|row|row.points)
}

pub unsafe fn landed(h:u32,eq:u32,hit:u32,target:u32,part:u8){
    if part>=8 {return;}
    let Some(motion)=points_for_hit(h,hit) else {return;};
    let Some(spawn)=MonsterSpawn::from_damage_target(h,target) else {return;};
    PARTS.with(|state|{
        if (state.0,state.1)!=(h,eq) {state.0=h;state.1=eq;state.2.clear();}
        if let Some(active)=state.2.iter_mut().find(|entry|entry.spawn==spawn && entry.part==part) {
            active.points=active.points.saturating_add(motion).min(150);
            active.remaining=480.;
        } else {
            state.2.push(Part{spawn,part,points:motion.min(150),remaining:480.});
        }
    });
}

pub unsafe fn bonus(h:u32,eq:u32,target:u32,part:u8)->u8 {
    let Some(spawn)=MonsterSpawn::from_damage_target(h,target) else {return 0;};
    PARTS.with(|state|if (state.0,state.1)==(h,eq) &&
        state.2.iter().any(|entry|entry.spawn==spawn && entry.part==part && entry.points>=150)
        {5}else{0})
}

pub unsafe fn public_progress(h:u32,eq:u32,target:u32,part:u32)->Option<(u16,f32)> {
    if target==0 || part>=8 {return None;}
    let scene=mhgu_sdk::combat::collision::hurt::HurtScene::from_raw(h)?;
    let spawn=scene.monsters().find(|m|m.character().actor_address()==target)?.spawn();
    PARTS.with(|state|{
        if (state.0,state.1)!=(h,eq) {return None;}
        state.2.iter().find(|p|p.spawn==spawn && u32::from(p.part)==part).map(|p|(p.points,p.remaining))
    })
}

pub fn install(base:u32){
    forge::install_hook!(base,hdp);
    forge::install_hook!(base,hds);
}
