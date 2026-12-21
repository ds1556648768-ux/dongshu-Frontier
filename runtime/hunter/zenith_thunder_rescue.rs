//! Opt-in, source-slot-qualified HCM1 cardiac rescue.
use super::*;
use mhgu_sdk::weapon::{controller::{self, ControllerGroup, ExitReason, HunterController},
    style::{Input, input::{self, Pad, PadButton}, remote::{PLAYER_COUNT, Roster}}};
use forge::{imgui, sys::imgui::ImVec2};

const HELLO_SLOT: u16 = 0x81c7;
const VICTIM_SLOT: u16 = 0x81c8;
const ASSIST_SLOT: u16 = 0x81c9;
const TOKEN: u16 = 0x0115;
const TICKET_MASK: u16 = 0x0fff;
const COMPLETE: u16 = 0x4000;
const HELD: u16 = 0x8000;
const ASSIST_STEPS: u16 = 180;
const DISTANCE_SQUARED: f32 = 80.0 * 80.0;
const FALL: u32 = 1024;
const HOLD: u32 = 1010;
const RISE: u32 = 1007;
// Isolated motion playback never enters the item action or its inventory logic.
const FIRST_AID: u32 = 2005;

static GROUP: ControllerGroup = ControllerGroup::new(u32::from_le_bytes(*b"ZCPR"), 11);
static HELLO: HunterController = HunterController {
    slot: HELLO_SLOT, packet_group: 0x91c7, enter: Some(enter_hello), receive: Some(receive_hello),
    ..HunterController::new(&GROUP, 1, update_hello, exit_hello)
};
static VICTIM: HunterController = HunterController {
    slot: VICTIM_SLOT, packet_group: 0x91c8, enter: Some(enter_victim), receive: Some(receive_victim),
    ..HunterController::new(&GROUP, 2, update_victim, exit_victim)
};
static ASSIST: HunterController = HunterController {
    slot: ASSIST_SLOT, packet_group: 0x91c9, enter: Some(enter_assist), receive: Some(receive_assist),
    ..HunterController::new(&GROUP, 3, update_assist, exit_assist)
};
static REGISTERED: AtomicBool = AtomicBool::new(false);
static HELLO_REQUEST: AtomicBool = AtomicBool::new(false);
static UI_READY: AtomicBool = AtomicBool::new(false);
static PROMPT: Shared<Option<[f32; 2]>> = Shared::new(None);

#[derive(Clone, Copy, Default)]
struct Peer {
    actor: u32,
    ready: Option<u16>,
    downed: u16,
}
#[derive(Clone, Copy)]
struct Victim {
    actor: u32,
    ticket: u16,
    age: u16,
    clip: u16,
    stage: Stage,
    helper: Option<(u32, u16)>,
    cap: i16,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage { Falling, Held, Rescued, Rising }

#[derive(Clone, Copy)]
struct Assist {
    actor: u32,
    target: u32,
    value: u16,
    clip: u16,
    age: u16,
    sent: bool,
}

struct Room {
    life: Option<Life>,
    area: u8,
    now: u16,
    hello_started: Option<u16>,
    local_ready: Option<u16>,
    peers: [Peer; PLAYER_COUNT],
    victim: Option<Victim>,
    assist: Option<Assist>,
    next_ticket: u16,
}

static ROOM: Shared<Room> = Shared::new(Room {
    life: None, area: 0, now: 0, hello_started: None, local_ready: None,
    peers: [Peer { actor: 0, ready: None, downed: 0 }; PLAYER_COUNT],
    victim: None, assist: None, next_ticket: 0,
});

fn live(actor: u32) -> Option<Hunter<'static>> {
    unsafe { Hunter::from_raw(actor) }.filter(|a| a.is_quest() && unsafe { a.is_alive() })
}

fn public_room() -> Option<(Life, u8)> {
    let (life, area) = ROOM.with(|r| (r.life, r.area));
    let life = life?;
    let actor = local(life.hunter)?;
    (actor.in_displayed_area() && actor.area() == area && unsafe { actor.is_alive() })
        .then_some((life, area))
}

fn peer(actor: u32, area: u8) -> Option<usize> {
    let roster = unsafe { Roster::current() }?;
    let index = roster.peer_index(actor)?;
    (live(actor)?.area() == area).then_some(index)
}

fn slot(actor: u32) -> Option<u16> {
    let manager = unsafe { read::<u32>(forge::mem::text_addr(), 0x1885b58) };
    if manager == 0 { return None; }
    (0..PLAYER_COUNT as u16).find(|index|
        unsafe { read::<u32>(manager, 28 + u32::from(*index)*4) } == actor)
}

fn near(a: u32, b: u32, area: u8) -> bool {
    let (Some(a), Some(b)) = (live(a), live(b)) else { return false; };
    if a.area() != area || b.area() != area { return false; }
    let a = a.character().position();
    let b = b.character().position();
    let d = (0..3).map(|i| (a[i]-b[i])*(a[i]-b[i])).sum::<f32>();
    d.is_finite() && d <= DISTANCE_SQUARED
}

fn fresh(now: u16, since: Option<u16>, duration: u16) -> bool {
    since.is_some_and(|t| now.wrapping_sub(t) < duration)
}

fn enabled(r: &Room) -> bool { r.local_ready.is_some() }

fn eligible_peer(p: &Peer, index: usize, area: u8) -> bool {
    p.ready.is_some() && p.downed == 0 && peer(p.actor, area) == Some(index)
}

pub(super) fn available(life: Life) -> bool {
    if !REGISTERED.load(Ordering::Acquire) || !zenith_thunder_hit_guard::ready()
        || public_room().map(|v| v.0) != Some(life) { return false; }
    ROOM.with(|r| enabled(r) && r.peers.iter().enumerate()
        .any(|(slot,p)| eligible_peer(p, slot, r.area)))
}

fn motion(actor: u32, request: u32) -> Option<u16> {
    unsafe { action::play_motion(actor, request, 0.0, 0.0) }.filter(|&clip| clip != u16::MAX)
}
fn finished(actor: u32, clip: u16) -> bool {
    live(actor).is_some_and(|a| a.character().packed_motion() == clip
        && unsafe { read::<u8>(actor, 1206) } & 4 != 0)
}
fn owns(actor: u32, slot: u16, clip: u16) -> bool {
    live(actor).is_some_and(|a| a.current_action() == (16, slot)
        && a.character().packed_motion() == clip)
}

pub(super) fn start(life: Life) -> bool {
    if !available(life) { return false; }
    let actor = life.hunter;
    let Some(a) = local(actor).filter(|a| !a.airborne() && a.current_action().0 != 16
        && !unsafe { a.is_restrained() || action::forced(actor) }) else { return false; };
    let cap = unsafe { read::<i16>(actor, 5080) };
    if cap <= 0 || a.area() != ROOM.with(|r| r.area) { return false; }
    let ticket = ROOM.with(|r| {
        r.next_ticket = r.next_ticket % TICKET_MASK + 1;
        let ticket = r.next_ticket;
        r.victim = Some(Victim { actor, ticket, age: r.now, clip: u16::MAX,
            stage: Stage::Falling, helper: None, cap });
        ticket
    });
    if unsafe { VICTIM.start(actor, ticket) }
        && ROOM.with(|r| r.victim.is_some_and(|v| owns(actor, VICTIM_SLOT, v.clip))) {
        return true;
    }
    clear(life);
    false
}

pub(super) fn protected(actor: u32) -> bool {
    ROOM.with(|r| r.victim.is_some_and(|v| v.actor == actor
        && matches!(v.stage, Stage::Held | Stage::Rescued) && owns(actor, VICTIM_SLOT, v.clip)
        && r.life.is_some_and(|life| life.hunter == actor)
        && local(actor).is_some_and(|a| a.area() == r.area && a.in_displayed_area())))
}

pub(super) enum Outcome { Retain, End, Faint }

pub(super) fn victim_step(life: Life, frame: u16) -> Outcome {
    let Some(v) = ROOM.with(|r| r.victim).filter(|v| v.actor == life.hunter
        && owns(v.actor, VICTIM_SLOT, v.clip)) else { return Outcome::End; };
    let actor = v.actor;
    if v.stage == Stage::Rising {
        return if finished(actor, v.clip) { Outcome::End } else { Outcome::Retain };
    }
    if v.stage == Stage::Rescued {
        let Some(clip) = recovery(actor) else { return Outcome::End; };
        ROOM.with(|r| if let Some(v) = r.victim.as_mut() { v.clip = clip; v.stage = Stage::Rising; });
        unsafe { VICTIM.sync(actor, COMPLETE | v.ticket); }
        return Outcome::Retain;
    }
    if !available(life) { return Outcome::End; }
    if v.stage == Stage::Falling {
        if ROOM.with(|r| r.now.wrapping_sub(v.age) >= ASSIST_STEPS) { return Outcome::End; }
        if finished(actor, v.clip) {
            let Some(clip) = motion(actor, HOLD) else { return Outcome::End; };
            ROOM.with(|r| if let Some(v) = r.victim.as_mut() { v.clip = clip; v.stage = Stage::Held; });
            if !unsafe { VICTIM.sync(actor, HELD | v.ticket) } { return Outcome::End; }
        }
        return Outcome::Retain;
    }

    let cap = ROOM.with(|r| {
        let area = r.area;
        let now = r.now;
        let v = r.victim.as_mut()?;
        if let Some((helper, since)) = v.helper && (now.wrapping_sub(since) >= ASSIST_STEPS
            || !near(actor, helper, area) || !live(helper).is_some_and(|h| h.current_action() == (16, ASSIST_SLOT))) {
            v.helper = None;
        }
        if v.helper.is_none() && frame.is_multiple_of(30) {
            v.cap = (v.cap - 10).max(0);
        }
        Some(v.cap)
    });
    let Some(cap) = cap else { return Outcome::End; };
    if cap == 0 { return Outcome::Faint; }
    let hp = unsafe { read::<i16>(actor, 5078) };
    if hp > cap { native_debit(actor, (hp - cap) as u16); }
    Outcome::Retain
}

pub(super) fn clear(life: Life) {
    let victim = ROOM.with(|r| {
        if r.life != Some(life) { return None; }
        r.victim.take()
    });
    if victim.is_some() && live(life.hunter).is_some() {
        unsafe { VICTIM.release(life.hunter); }
    }
}

pub(super) fn retire(life: Life) {
    clear(life);
    if ROOM.with(|r| r.life == Some(life)) {
        ROOM.with(|r| {
            r.life=None;
            r.local_ready=None;
            r.hello_started=None;
            r.assist=None;
            r.peers=[Peer::default();PLAYER_COUNT];
        });
        if live(life.hunter).is_some() {
            unsafe { ASSIST.release(life.hunter); HELLO.release(life.hunter); }
        }
        HELLO_REQUEST.store(false, Ordering::Relaxed);
        UI_READY.store(false, Ordering::Relaxed);
        PROMPT.with(|p| *p = None);
    }
}

pub(super) fn reset() {
    if let Some(life) = ROOM.with(|r| r.life) { retire(life); }
    HELLO_REQUEST.store(false, Ordering::Relaxed);
}

pub(super) fn room_step(life: Life, frame: u16) {
    let Some(a) = local(life.hunter).filter(|a| a.in_displayed_area() && unsafe { a.is_alive() })
        else { retire(life); return; };
    if let Some(old) = ROOM.with(|r| r.life.filter(|id| *id != life || r.area != a.area())) {
        retire(old);
    }
    let roster = unsafe { Roster::current() };
    ROOM.with(|r| {
        r.life=Some(life); r.area=a.area(); r.now=frame;
        for (index,p) in r.peers.iter_mut().enumerate() {
            if roster.as_ref().and_then(|s| s.peer(index)) != Some(p.actor)
                || live(p.actor).is_none_or(|a| a.area()!=r.area) {
                *p=Peer::default();
            }
        }
    });
    if HELLO_REQUEST.load(Ordering::Relaxed) && REGISTERED.load(Ordering::Acquire)
        && a.current_action().0 != 16 && !a.airborne() && !unsafe { action::weapon_drawn(life.hunter) }
        && a.current_action() == (1, 0) && roster.as_ref().is_some_and(|s|
            (0..PLAYER_COUNT).any(|i| s.peer(i).is_some())) {
        HELLO_REQUEST.store(false, Ordering::Relaxed);
        if unsafe { HELLO.start(life.hunter, TOKEN) } {
            ROOM.with(|r| { r.local_ready=Some(frame); r.hello_started=Some(frame); });
        }
    }
    UI_READY.store(ROOM.with(|r| enabled(r)), Ordering::Relaxed);
    if let Some(assist) = ROOM.with(|r| r.assist) { aid_step(a.area(),frame,assist); }
}

pub(super) fn sample(life: Life) {
    let actor = life.hunter;
    let Some((_,area)) = public_room().filter(|(l,_)| *l == life) else { return; };
    let Some(a) = local(actor) else { return; };
    let candidate = ROOM.with(|r| {
        if !enabled(r) || r.assist.is_some() { return None; }
        r.peers.iter().enumerate().find_map(|(index,p)|
            (p.downed != 0 && peer(p.actor,area)==Some(index) && near(actor,p.actor,area))
                .then_some((index, p.actor, p.downed, r.now)))
    });
    let Some((index,target,ticket,now)) = candidate.filter(|_| !a.airborne()
        && a.current_action().0 != 16 && !unsafe { action::weapon_drawn(actor) || action::forced(actor) }) else {
        PROMPT.with(|p| *p=None);return;
    };
    let projected = live(target).and_then(|a| {
        let [x,y,z]=a.character().position();
        unsafe { mhgu_sdk::scene::camera::hud_projection([x,y+40.0,z]) }
    });
    PROMPT.with(|p| *p=projected);
    if !unsafe { Pad::sample(actor).pressed(PadButton::A) && input::commands_enabled(actor) } { return; }
    let value = (index as u16) << 12 | ticket;
    ROOM.with(|r| r.assist=Some(Assist { actor,target,value,clip:u16::MAX,age:now,sent:false }));
    if !unsafe { ASSIST.start(actor,value) } { ROOM.with(|r| r.assist=None); }
}

fn recovery(actor:u32)->Option<u16> {
    super::zenith_thunder_motion::recovery(actor).or_else(|| motion(actor, RISE))
}

fn aid_step(area: u8, now: u16, aid: Assist) {
    let valid = near(aid.actor,aid.target,area) && ROOM.with(|r|
        r.peers.iter().any(|p| p.actor==aid.target && p.downed==aid.value&TICKET_MASK));
    if !valid || !owns(aid.actor,ASSIST_SLOT,aid.clip)
        || now.wrapping_sub(aid.age) >= if aid.sent { 12 } else { ASSIST_STEPS } {
        unsafe { ASSIST.release(aid.actor); }
        ROOM.with(|r| r.assist=None);
        return;
    }
    if !aid.sent && finished(aid.actor,aid.clip) && unsafe { ASSIST.sync(aid.actor,aid.value|COMPLETE) } {
        ROOM.with(|r| if let Some(a)=r.assist.as_mut(){ a.sent=true; a.age=now; });
    }
}

unsafe extern "C" fn enter_hello(actor:u32,remote:bool,value:u16)->bool {
    if value!=TOKEN { return false; }
    if remote { unsafe { receive_hello(actor,value); } }
    true
}
unsafe extern "C" fn receive_hello(actor:u32,value:u16) {
    let Some((_,area))=public_room() else{return};
    let Some(i)=peer(actor,area) else{return};
    if value==TOKEN { ROOM.with(|r| r.peers[i]=Peer{actor,ready:Some(r.now),downed:0}); }
}
unsafe extern "C" fn update_hello(_:u32,_:&Input)->u32 {
    if ROOM.with(|r| !fresh(r.now,r.hello_started,7)) {controller::FINISH} else {0}
}
unsafe extern "C" fn exit_hello(_:u32,_:ExitReason) {}

unsafe extern "C" fn enter_victim(actor:u32,remote:bool,value:u16)->bool {
    if value&TICKET_MASK==0 {return false;}
    if remote {
        let Some((_, area)) = public_room() else { return false; };
        let Some(index) = peer(actor, area) else { return false; };
        if !ROOM.with(|r| r.peers[index].actor == actor && r.peers[index].ready.is_some()) { return false; }
        unsafe { receive_victim(actor,value); }
        return true;
    }
    let Some(clip)=motion(actor,FALL) else{return false;};
    ROOM.with(|r| {let Some(v)=r.victim.as_mut().filter(|v|v.actor==actor) else{return false;};v.clip=clip;true})
}
unsafe extern "C" fn receive_victim(actor:u32,value:u16) {
    let Some((_,area))=public_room() else{return};
    let Some(i)=peer(actor,area) else{return};
    let ticket=value&TICKET_MASK;
    if ticket==0{return;}
    let request=if value&COMPLETE!=0 {RISE} else if value&HELD!=0 {HOLD} else {FALL};
    if (if request == RISE { recovery(actor) } else { motion(actor,request) }).is_some() {
        ROOM.with(|r| {
            let p=&mut r.peers[i];
            if p.actor!=actor {*p=Peer{actor,ready:None,downed:0};}
            p.downed=if request==HOLD {ticket} else {0};
        });
    }
}
unsafe extern "C" fn update_victim(actor:u32,_:&Input)->u32 {
    if ROOM.with(|r| r.victim.is_some_and(|v|v.actor==actor)) {0} else {controller::FINISH}
}
unsafe extern "C" fn exit_victim(actor:u32,_:ExitReason) {
    ROOM.with(|r| {
        if r.victim.is_some_and(|v|v.actor==actor){r.victim=None;}
        for p in &mut r.peers {if p.actor==actor{p.downed=0;}}
    });
}

unsafe extern "C" fn enter_assist(actor:u32,remote:bool,value:u16)->bool {
    if value&(HELD|COMPLETE)!=0 || value&TICKET_MASK==0 {return false;}
    let Some(clip)=motion(actor,FIRST_AID) else{return false;};
    if remote { unsafe { receive_assist(actor,value); }return true; }
    ROOM.with(|r| {let Some(a)=r.assist.as_mut().filter(|a|a.actor==actor) else{return false;};a.clip=clip;true})
}
unsafe extern "C" fn receive_assist(actor:u32,value:u16) {
    let Some((life,area))=public_room() else{return};
    let Some(i)=peer(actor,area) else{return};
    if value&HELD!=0 || slot(life.hunter)!=Some((value>>12)&3)
        || !near(actor,life.hunter,area) || unsafe { action::weapon_drawn(actor) } {return;}
    ROOM.with(|r| {
        if !eligible_peer(&r.peers[i],i,area) {return;}
        let Some(v)=r.victim.as_mut().filter(|v|v.stage==Stage::Held && v.ticket==value&TICKET_MASK)
            else{return;};
        if value&COMPLETE!=0 {
            if v.helper.is_some_and(|(h,t)|h==actor && fresh(r.now,Some(t),ASSIST_STEPS)) {
                v.stage=Stage::Rescued;
            }
        } else if v.helper.is_none() {
            v.helper=Some((actor,r.now));
        }
    });
}
unsafe extern "C" fn update_assist(actor:u32,_:&Input)->u32 {
    if ROOM.with(|r|r.assist.is_some_and(|a|a.actor==actor)){0}else{controller::FINISH}
}
unsafe extern "C" fn exit_assist(actor:u32,_:ExitReason) {
    ROOM.with(|r| {
        if r.assist.is_some_and(|a|a.actor==actor){r.assist=None;}
        if let Some(v)=r.victim.as_mut().filter(|v|v.stage==Stage::Held)
            && v.helper.is_some_and(|(h,_)|h==actor){v.helper=None;}
    });
}

extern "C" fn register() {
    REGISTERED.store(unsafe { HELLO.register() && VICTIM.register() && ASSIST.register() },Ordering::Release);
}
pub(super) fn install(){controller::when_ready(register);}

#[forge::imgui_render]
fn settings() {
    let ready = UI_READY.load(Ordering::Relaxed);
    imgui::text(if ready {"Cardiac rescue ready in this area"} else {"Cardiac rescue inactive"});
    if imgui::button(c"Announce rescue ready (same-version party)",ImVec2::new(0.0,0.0)){
        HELLO_REQUEST.store(true,Ordering::Relaxed);
    }
}

pub(crate) fn prompt() {
    let Some([x,y])=PROMPT.with(|p|*p) else{return;};
    imgui::DrawList::foreground().add_text(ImVec2::new(x,y),0xffff_ffff,"A  First aid");
}
