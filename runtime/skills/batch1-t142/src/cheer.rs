//! Native signed Cheer tree, with two independent receiver timers.
use super::*;

const DURATION:f32=120.*60.;
#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Color {Red,Blue}

#[derive(Clone,Copy)]
struct Timers {actor:u32,red:f32,blue:f32}
const EMPTY:Timers=Timers{actor:0,red:0.,blue:0.};
static TIMERS:Shared<Timers>=Shared::new(EMPTY);
#[derive(Clone,Copy)]
struct Friendly {receiver:u32,cursor:u8,serial:u16,color:Color}
static INCOMING:Shared<Option<Friendly>>=Shared::new(None);
static PARALYSIS_ENTRY:Shared<Option<(u32,u16)>>=Shared::new(None);

unsafe fn paralysis_slot(actor:u32)->Option<u16> {
    let slot=read::<u16>(actor,9482);
    (read::<u16>(actor,9478)==64 && matches!(slot,30..=32|113..=114)).then_some(slot)
}

// 2BD938 initializes this clock on entry and naturally leaves paralysis at
// zero. Keep the native recovery animation and status cleanup intact.
unsafe fn expire_paralysis(actor:u32) {
    ((actor+10420) as *mut f32).write(0.);
}

unsafe fn cure_defense_down(actor:u32) {
    let vt=read::<u32>(actor,0);
    if read::<u32>(vt,1536)!=addr(0x302000) || read::<f32>(actor,10252)<=0. {return;}
    // E2F50 multiplies by the active armor-down factor only while flag 128
    // is raised. GU's expiry invokes this vtable entry to clear the pair.
    let status:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(read::<u32>(vt,604));
    if status(actor,128)==1 {
        let recover:unsafe extern "C" fn(u32)->u32=core::mem::transmute(addr(0x302000));
        recover(actor);
    }
}

unsafe fn cure_paralysis(actor:u32) {
    let Some(slot)=paralysis_slot(actor) else {return;};
    match read::<u8>(actor,5) {
        0=>PARALYSIS_ENTRY.with(|pending|*pending=Some((actor,slot))),
        1|2=>expire_paralysis(actor),
        _=>{},
    }
}

#[forge::hook(offset=0x2bd938)]
unsafe fn paralysis_update(actor:u32,variant:u32)->u32 {
    let r=original!(actor,variant);
    if mhgu_sdk::service::on_game_thread() && local()==actor {
        let pending=PARALYSIS_ENTRY.with(|p|p.take());
        if pending.is_some() && pending==paralysis_slot(actor).map(|slot|(actor,slot)) &&
            matches!(read::<u8>(actor,5),1|2) {
            expire_paralysis(actor);
        }
    }
    r
}

pub fn public_timers(h:u32)->(f32,f32) {
    TIMERS.with(|t|if t.actor==h {(t.red,t.blue)}else{(0.,0.)})
}

pub fn clear() {
    TIMERS.with(|t|*t=EMPTY);
    INCOMING.with(|p|*p=None);
    PARALYSIS_ENTRY.with(|p|*p=None);
}

pub unsafe fn color(calc:u32)->Option<Color> {
    if !points::has(calc,points::CHEER_EFFECT) {return None;}
    match points::total_for(calc,points::CHEER_TREE) {
        10.. =>Some(Color::Red),
        ..=-10 =>Some(Color::Blue),
        _=>None,
    }
}

unsafe fn local_buff(actor:u32,kind:Color)->bool {
    actor!=0 && mhgu_sdk::service::on_game_thread() && local()==actor &&
        TIMERS.with(|t|t.actor==actor && match kind {Color::Red=>t.red>0.,Color::Blue=>t.blue>0.})
}

#[forge::hook(offset=0xe23c8)]
unsafe fn final_attack(calc:u32,actor:u32,ammo:u32,profile:u32)->u32 {
    let base=original!(calc,actor,ammo,profile);
    let add=i16::from(color(calc)==Some(Color::Red))*10+i16::from(local_buff(actor,Color::Red))*15;
    if add>0 {
        let value=read::<i16>(calc,826).saturating_add(add).min(1600);
        ((calc+826) as *mut i16).write_unaligned(value);
        let grade=if i32::from(value)>base as i32 {1}else if i32::from(value)<base as i32 {2}else{0};
        ((calc+944) as *mut u32).write_unaligned(grade);
    }
    base
}

#[forge::hook(offset=0xe2f50)]
unsafe fn final_defense(calc:u32,actor:u32,ammo:u32,profile:u32)->u32 {
    let base=original!(calc,actor,ammo,profile);
    let add=i16::from(color(calc)==Some(Color::Blue))*30+i16::from(local_buff(actor,Color::Blue))*60;
    if add>0 {
        let value=read::<i16>(calc,838).saturating_add(add);
        ((calc+838) as *mut i16).write_unaligned(value);
        let grade=if i32::from(value)>base as i32 {1}else if i32::from(value)<base as i32 {2}else{0};
        ((calc+968) as *mut u32).write_unaligned(grade);
    }
    base
}

unsafe fn sender(receiver:u32,hit:u32)->Option<Color> {
    if read::<u8>(hit,109)!=1 {return None;}
    let actor=match read::<u8>(hit,16) {
        0=>{
            let a=read::<u32>(hit,12);
            if !matches!(hit.wrapping_sub(a),12320|12504) ||
                read::<u32>(hit,48)&0x8008020!=0x20 {return None;}
            a
        }
        2 if read::<u8>(hit,110)==0=>{
            let a=read::<u32>(hit,112);
            let (_,shot)=status_pursuit::direct_projectile(a,hit)?;
            if !matches!(read::<u32>(shot,4),42|52) {return None;}
            a
        }
        _=>return None,
    };
    if actor==0 || actor==receiver {return None;}
    let party=read::<u32>(addr(0x1885b58),0);
    let get:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0x276748));
    if party==0 || !(0..4).any(|slot|get(party,slot)==actor) || !hunter::is_alive(actor) ||
        hunter::area(actor)!=hunter::area(receiver) {return None;}
    let eq=read::<u32>(actor,5060);
    if eq==0 {return None;}
    color(eq+4)
}

pub unsafe fn queued(receiver:u32,hit:u32,cursor:u8,serial:u16) {
    INCOMING.with(|p|*p=sender(receiver,hit).map(|color|Friendly{receiver,cursor,serial,color}));
}

pub unsafe fn settled(h:u32,e:&fhr::Event) {
    let Some(hit)=INCOMING.with(|p|p.take()) else {return;};
    if hit.receiver!=h || u32::from(hit.serial)!=e.serial || read::<u8>(h,12776)!=hit.cursor ||
        e.result!=1 || e.flags&fhr::SKILL_WINDOW==0 || e.flags&fhr::GUARD!=0 {return;}
    let first=TIMERS.with(|t|{
        if t.actor!=h {*t=Timers{actor:h,..EMPTY};}
        let remain=match hit.color {Color::Red=>&mut t.red,Color::Blue=>&mut t.blue};
        let first=*remain==0.;
        *remain=DURATION;
        first
    });
    if hit.color==Color::Blue {
        if read::<u32>(read(h,0),0x5a0)==addr(0x2f51d8) {
            let antidote:unsafe extern "C" fn(u32)->u32=core::mem::transmute(addr(0x2f51d8));
            antidote(h);
        }
        cure_paralysis(h);
        cure_defense_down(h);
    }
    let eq=read::<u32>(h,5060);
    if first && eq!=0 {dominance::refresh(h,eq);}
}

pub unsafe fn tick(h:u32,eq:u32,frames:f32) {
    PARALYSIS_ENTRY.with(|p|{
        if p.is_some_and(|(actor,slot)|actor!=h || paralysis_slot(h)!=Some(slot)) {*p=None;}
    });
    let expired=TIMERS.with(|t|{
        if t.actor!=h {return false;}
        let red=batch1::decay(t.red,frames);
        let blue=batch1::decay(t.blue,frames);
        let due=(t.red>0. && red==0.) || (t.blue>0. && blue==0.);
        t.red=red;t.blue=blue;
        due
    });
    if expired {dominance::refresh(h,eq);}
}

pub fn install(base:u32) {
    forge::install_hook!(base,final_attack);
    forge::install_hook!(base,final_defense);
    forge::install_hook!(base,paralysis_update);
}
