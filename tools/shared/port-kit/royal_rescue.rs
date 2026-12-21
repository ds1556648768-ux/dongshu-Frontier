//! m89 is registered once by the ordinary plugin for both royal quests.
pub(super) fn word(a:u32)->u32 { unsafe { (a as *const u32).read_volatile() } }
pub(super) fn byte(a:u32)->u8 { unsafe { (a as *const u8).read_volatile() } }
pub(super) fn royal_quest(base:u32)->u32 {
    let q=word(base+0x188ad90);
    if q==0 {return 0}
    let desc=word(q+164);
    if desc!=0 && byte(desc+16)==89 && matches!(word(desc+8),11900132|11023649) {q} else {0}
}
fn cart(base:u32)->Option<(u32,u32,u32)> {
    let stage=word(base+0x18977a0);
    let scene=word(base+0x188ca48);
    if stage==0 || scene==0 || word(stage+420)&14!=14 || byte(scene+73)!=1 ||
        word(stage+908)==0 {return None}
    let q=royal_quest(base);
    (q!=0).then_some((q,scene,stage))
}

use crate::{royal_aid::{Aid,Target},royal_net as net,royal_ball,royal_down};
use mhgu_sdk::{hunter::Hunter,sync::Shared,weapon::style::{remote::Roster,input::{Pad,PadButton}}};
use alloc::vec::Vec;
const WAIT_SECONDS:u32=20;
const EARLY_SECONDS:u32=4;
const MEDICINE:u32=34016;
fn doses(actor:u32)->u32{
    let count:unsafe extern "C" fn(u32,u32)->u32=unsafe{core::mem::transmute(forge::mem::text_addr()+0x28813c)};
    unsafe{count(actor,MEDICINE)}
}
fn consume(actor:u32)->bool{
    let before=doses(actor);
    if before==0{return false}
    let debit:unsafe extern "C" fn(u32,u32,i32,u32)->u32=unsafe{core::mem::transmute(forge::mem::text_addr()+0x28806c)};
    unsafe{debit(actor,MEDICINE,-1,0);}
    doses(actor)==before-1
}


#[derive(Clone,Copy,Default)]
struct Peer {actor:u32, episode:u8, down:Option<[f32;3]>, closed:bool}
#[derive(Default)]
struct Rescue {
    quest:u32, actor:u32, peers:[Peer;4], episode:u8, waiting:bool, arena:bool,
    elapsed:u32, pause:[u32;4], pressing:Option<(u8,u8,u32)>, request:bool, returning:bool, announce:Option<(u8,u8,u32)>,
}
static RESCUE:Shared<Option<Rescue>>=Shared::new(None);
fn hz(base:u32)->u32{
    let system=word(base+0x2126764);
    if system!=0 && f32::from_bits(word(system+56))==60. {60} else {30}
}
fn penalize(q:u32,rate:u32){
    let left=word(q+28).saturating_sub(60*rate);
    unsafe{((q+28) as *mut u32).write_volatile(left);}
}
use crate::royal_hud::{self,Snapshot,Wait,Help,Notice};
pub fn clear(){
    royal_hud::clear();
    net::clear_fx();
    RESCUE.with(|s|*s=None);
    Aid::default().clear();
    royal_down::clear();
    crate::royal_aid::reset_pose();
    royal_ball::clear();
    net::drain();
}
pub(super) fn peer_waiting(actor:u32)->bool {
    RESCUE.try_with(|s|s.as_ref().is_some_and(|r|
        r.peers.iter().any(|p|p.actor==actor && p.down.is_some()))).unwrap_or(false)
}
fn targets(r:&Rescue)->impl Iterator<Item=Target>+'_ {
    r.peers.iter().enumerate().filter_map(|(i,p)|Some(Target{
        slot:i as u8,actor:p.actor,episode:p.episode as u32,position:p.down?,
    }))
}
// Test the actual flight segment above each prone hunter. Use the same
// horizontal reach as aid for the trigger and the shell radius for the blast.
pub(crate) fn overhead(start:[f32;3],end:[f32;3],radius:f32)->Option<[f32;3]>{
    let [x,y,z]=start;
    let dx=end[0]-x;let dy=end[1]-y;let dz=end[2]-z;
    let len=dx*dx+dz*dz;
    if len<0.001{return None}
    RESCUE.with(|s|{
        let mut hit=None;
        let mut first=2.;
        for target in targets(s.as_ref()?){
            let [a,b,c]=target.position;
            let t=((a-x)*dx+(c-z)*dz)/len;
            if !(0.0..=1.0).contains(&t) || t>=first {continue}
            let p=[x+t*dx,y+t*dy,z+t*dz];
            let h=p[1]-b;
            let r2=(p[0]-a)*(p[0]-a)+(p[2]-c)*(p[2]-c);
            if h>=0. && r2<=crate::royal_aid::RADIUS*crate::royal_aid::RADIUS && h*h+r2<=radius*radius {
                hit=Some(p);first=t;
            }
        }
        hit
    })
}
pub(crate) fn ball_exploded(thrower:u32,center:[f32;3],radius:f32){
    if !(radius.is_finite() && radius>0.) || royal_quest(forge::mem::text_addr())==0{return}
    let Some(roster)=(unsafe{Roster::current()}) else{return};
    if roster.local()!=thrower{return}
    net::blast(thrower,center);
    let hits=RESCUE.with(|s|{
        let mut hits=[None;4];
        if let Some(r)=s.as_ref().filter(|r|r.actor==thrower && !r.waiting){
            for t in targets(r){
                let [x,y,z]=t.position;
                let [a,b,c]=center;
                if (x-a)*(x-a)+(y-b)*(y-b)+(z-c)*(z-c)<=radius*radius
                    && roster.peer(t.slot as usize)==Some(t.actor) {
                    hits[t.slot as usize]=Some(t.episode as u8);
                }
            }
        }
        hits
    });
    for (slot,ep) in hits.into_iter().enumerate(){
        if let Some(ep)=ep {net::send(thrower,net::BALL+slot as u8,ep);}
    }
}

fn next_episode(r:&mut Rescue){
    r.episode=r.episode.wrapping_add(1).max(1);
    r.elapsed=0;r.pause=[0;4];r.request=false;r.returning=false;r.announce=None;
}
pub fn observe(area:u8){
    let base=forge::mem::text_addr();
    let q=royal_quest(base);
    if q==0 {clear();return}
    let scene=word(base+0x188ca48);
    if scene==0 || byte(q+80)!=2 || byte(q+85)!=0 || byte(scene+74)!=255 {
        royal_hud::tick(Snapshot::default());
        Aid::default().clear();return
    }
    let Some(roster)=(unsafe{Roster::current()}) else{return};
    let actor=roster.local();
    let Some(local)=(unsafe{Hunter::from_raw(actor)}) else{return};
    let rate=hz(base);
    let slot=net::local_slot(actor);
    let in_arena=area==1 && local.area()==1;
    if !in_arena {royal_ball::clear();net::clear_fx();}
    else {
        if RESCUE.with(|s|s.as_ref().is_none_or(|r|!r.arena || r.quest!=q || r.actor!=actor)){
            royal_ball::preload();
        }
        net::drain_fx();
    }
    let down=in_arena && royal_down::active(actor);
    let forced_return=down && royal_down::must_return(actor);
    let early=down && unsafe{Pad::sample(actor)}.pressed(PadButton::A);
    let events=net::drain();
    crate::royal_aid::peers(&roster,&events,rate);
    let mut notice=None;
    let mut announcements=None;
    let mut candidates=Vec::new();
    let mut assist=false;
    let mut leave=false;
    RESCUE.with(|s|{
        let r=s.get_or_insert_with(Rescue::default);
        if r.quest!=q {*r=Rescue{quest:q,..Default::default()};}
        r.actor=actor;
        r.arena=in_arena;
        for (i,p) in r.peers.iter_mut().enumerate(){
            if Some(p.actor)!=roster.peer(i) {*p=Peer::default();}
        }
        if down && !r.waiting && !r.returning {
            next_episode(r);
            r.waiting=true;
        }
        for e in events.into_iter().flatten(){
            if roster.peer(e.slot)!=Some(e.actor){continue}
            let peer=&mut r.peers[e.slot];
            if e.kind<=net::RETURN {
                if peer.episode!=e.episode {
                    if peer.episode!=0 && e.episode.wrapping_sub(peer.episode)>127 {continue}
                    *peer=Peer{actor:e.actor,episode:e.episode,..Default::default()};
                }
                if peer.closed {continue}
                if e.kind==net::DOWN {
                    // Refresh the point after a falling hunter lands.
                    peer.down=Some(e.pos);
                } else {
                    notice=Some(if e.kind==net::RETURN {Notice::PeerReturned}else{Notice::PeerWoke});
                    peer.down=None;peer.closed=true;
                    if e.kind==net::RETURN {penalize(q,rate);}
                }
            } else if down && r.waiting && e.episode==r.episode && e.kind==net::STOP {
                r.pause[e.slot]=0;
            } else if down && r.waiting && e.episode==r.episode && !r.returning
                && slot.is_some_and(|id|e.kind==net::AID+id || e.kind==net::BALL+id || e.kind==net::PRESS+id)
                && let Some(helper)=unsafe{Hunter::from_raw(e.actor)}
                && helper.is_quest() && helper.area()==1 && unsafe{helper.is_alive()} {
                if e.kind>=net::PRESS {r.pause[e.slot]=rate/3;}
                else {r.request=true;}
            }
        }
        if down && r.waiting && !r.returning {
            if r.elapsed%(rate/2)==0 && r.pause.iter().all(|&n|n==0) {announcements=Some((net::DOWN,r.episode));}
            let paused=r.pause.iter().any(|&n|n>0);
            for n in &mut r.pause {*n=n.saturating_sub(1);}
            if !paused {r.elapsed+=1;}
            assist=r.request && !forced_return;
            leave=forced_return || r.elapsed>=rate*WAIT_SECONDS || (early && r.elapsed>=EARLY_SECONDS*rate);
        } else if !down && !r.returning {
            if r.waiting {
                r.waiting=false;
                r.announce=Some((net::WOKE,r.episode,rate));
            }
            if in_arena {
                for target in targets(r) {
                    if let Some(h)=unsafe{Hunter::from_raw(target.actor)}
                        && h.is_quest() && h.area()==1 {candidates.push(target);}
                }
            }
        }
        if let Some((kind,ep,n))=r.announce {
            if n%(rate/2)==0 {announcements=Some((kind,ep));}
            r.announce=if n>1 {Some((kind,ep,n-1))} else {None};
        }
    });
    if let Some((kind,ep))=announcements {net::send(actor,kind,ep);}
    let mut pressing=None;
    let medicine=!down && in_arena && !candidates.is_empty() && doses(actor)>0;
    if !medicine {
        Aid::default().clear();
    } else if let Some(t)=unsafe{Aid::default().update(local,&candidates)}{
        if consume(actor) {net::send(actor,net::AID+t.slot,t.episode as u8);}
    } else {
        pressing=Aid::pressing(local);
    }
    // Send heartbeats only during the native action. A dropped stop or a
    // disconnected rescuer cannot freeze the casualty's clock indefinitely.
    let heartbeat=RESCUE.with(|s|{
        let r=s.as_mut()?;
        if let Some(t)=pressing {
            let id=t.slot;
            let ep=t.episode as u8;
            let n=r.pressing.filter(|&(i,e,_)|i==id && ep==e).map_or(0,|(_,_,n)|n);
            r.pressing=Some((id,ep,(n+1)%(rate/6)));
            (n==0).then_some((net::PRESS+id,ep))
        } else {
            r.pressing.take().map(|(_,ep,_)|(net::STOP,ep))
        }
    });
    if let Some((kind,ep))=heartbeat {net::send(actor,kind,ep);}
    if assist && royal_down::wake(actor){
        let episode=RESCUE.with(|s|s.as_mut().map(|r|{
            r.waiting=false;r.request=false;r.announce=Some((net::WOKE,r.episode,rate));
            r.episode
        }));
        if let Some(ep)=episode{net::send(actor,net::WOKE,ep);}
    } else if leave {
        RESCUE.with(|s|if let Some(r)=s {r.returning=true;});
        if !royal_down::return_to_arena(actor){
            RESCUE.with(|s|if let Some(r)=s {r.returning=false;});
        }
    }
    let mut ui=Snapshot::default();
    RESCUE.with(|s|if let Some(r)=s {
        if r.waiting && down && !r.returning {
            let left=(rate*WAIT_SECONDS).saturating_sub(r.elapsed);
            ui.wait=Some(Wait{
                seconds:left.div_ceil(rate) as u8,
                percent:(left*100/(rate*WAIT_SECONDS)) as u8,
                can_return:r.elapsed>=EARLY_SECONDS*rate,
                assisted:r.pause.iter().any(|&n|n>0),
            });
        }
        ui.peers=r.peers.iter().filter(|p|p.down.is_some()).count() as u8;
        if let Some((kind,_,n))=r.announce && n==rate-1 {
            notice=Some(if kind==net::RETURN {Notice::Returned}else{Notice::Woke});
        }
    });
    ui.notice=notice;
    if in_arena && !down {
        if candidates.iter().any(|t|t.in_reach(local.character().position())) {
            ui.nearby_medicine=Some(medicine);
        }
        ui.help=crate::royal_aid::progress(actor).map(|presses|Help{presses,required:100});
    }
    royal_hud::tick(ui);
}

/// Preserve the native faint presentation and its UI callbacks, using the
/// native first-hit no-cart branch for each royal hunt faint. Install once
/// per plugin, through the owning plugin's startup.
#[forge::hook(offset = 0x3a9934)]
unsafe fn royal_faint(quest: u32, hunter: u32, mode: u32) -> u32 {
    let base = forge::mem::text_addr();
    let active = royal_quest(base);
    if quest != 0 && quest == active {
            // sub_3A9934 tests +93 for the native first-hit exemption.
            // Restore the prior latch after the original completes so other
            // native logic retains its own state.
            let latch = (quest + 93) as *mut u8;
            let prior = unsafe { latch.read_volatile() };
            unsafe { latch.write_volatile(0); }
            let result = original!(quest, hunter, 1);
            unsafe { latch.write_volatile(prior); }
            return result;
    }
    original!(quest, hunter, mode)
}


// 69F9FC sets next=0 on cart, then submits the transition here. The
// second call from 69FB68 sees next=1, so it cannot debit the clock again.
// Farcaster flags 0x06 and ordinary moves 0x02 never enter this path.
#[forge::hook(offset = 0x561124)]
unsafe fn submit(owner:u32, dest:u32, from:u32) {
    if dest==0 && from==1 {
        let base=forge::mem::text_addr();
        if let Some((q,scene,_))=cart(base) {
            if byte(scene+74)==0 {
                let rate=hz(base);
                let event=RESCUE.with(|s|s.as_mut().filter(|r|r.quest==q).map(|r|{
                    if !r.waiting {next_episode(r);}
                    r.waiting=false;r.returning=false;r.request=false;
                    r.announce=Some((net::RETURN,r.episode,rate));
                    (r.actor,r.episode)
                }));
                unsafe {((scene+74) as *mut u8).write_volatile(1);}
                penalize(q,rate);
                if let Some((actor,ep))=event {net::send(actor,net::RETURN,ep);}
                return original!(owner,1,from);
            }
        }
    }
    original!(owner,dest,from)
}

// 6A0BCC always looks up camp for a faint. Override its final local
// placement using the arena's default SIS without owning the 50049C hook.
#[forge::hook(offset = 0x6a0bcc)]
unsafe fn place()->u32 {
    let base=forge::mem::text_addr();
    let roster=word(base+0x1885b58);
    if roster!=0 {
        if let Some((_,scene,stage))=cart(base) {
            if byte(scene+74)==1 && byte(scene+75)==1 {
                #[repr(C,align(16))]
                struct Point([f32;4]);
                let lookup:unsafe extern "C" fn(u32,u32,u32,*mut Point,*mut u32)->u32=
                    unsafe {core::mem::transmute(base+0x500420)};
                let commit:unsafe extern "C" fn(u32,*mut Point,u32,u32)->u32=
                    unsafe {core::mem::transmute(base+0x2778cc)};
                let mut point=Point([0.;4]);
                let mut heading=0;
                unsafe {
                    lookup(stage,1,0,&mut point,&mut heading);
                    let result=commit(roster,&mut point,heading,1);
                    royal_down::clear();
                    return result;
                }
            }
        }
    }
    original!()
}

pub fn install(){
    let base=forge::mem::text_addr();
    forge::install_hook!(base, royal_faint);
    forge::install_hook!(base, submit);
    forge::install_hook!(base, place);
    net::install();
    crate::royal_aid::install();
    royal_ball::install();
    royal_down::install();
}
