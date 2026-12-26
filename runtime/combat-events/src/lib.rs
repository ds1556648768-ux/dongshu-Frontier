#![no_std]

use core::cell::UnsafeCell;
use mhgu_sdk::{combat::damage::{self,HunterDamage}, hunter::Hunter,
    combat::collision::attack::AttackScene, scene::Scene, service, weapon::{EquippedWeapon,registry::WeaponRegistry,style::{action,selected}}};

const NAME: &core::ffi::CStr = c"dongshu::CombatEventsV1";
const MAGIC: u32 = u32::from_le_bytes(*b"CBE1");
static COLLISION:core::sync::atomic::AtomicBool=core::sync::atomic::AtomicBool::new(false);
const UNKNOWN: u32 = u32::MAX;
const NATIVE_SERIAL:u32=0x8000_0000;
static GUARD_SITE:core::sync::atomic::AtomicBool=core::sync::atomic::AtomicBool::new(false);
static mut GUARD_ORIGINAL:*const core::ffi::c_void=core::ptr::null();
const CAPACITY: usize = 128;
const DAMAGE: u32 = 1;
const DEFENSE: u32 = 2;
const HURT: u32 = 3;
const DRAW: u32 = 4;
const SHEATHE: u32 = 5;
const PRECISE: u32 = 6;
const COUNTER: u32 = 7;
const EVADE: u32 = 8;
const NATIVE: u32 = 1;
const REPORTED: u32 = 2;
const SDK_TAGGED: u32 = 3;
const EXCLUSIVE_ACTION: u32 = 4;
const EXPANDED_CONTACT: u32 = 5;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Event {
    seq: u32, scope: u32, kind: u32, evidence: u32,
    source: u32, source_kind: u32, serial: u32, amount: u32,
    species: u32, part: u32, hunter_slot: u32, weapon: u32, style: u32, area: u32,
}
#[repr(C)]
pub struct Report { scope: u32, kind: u32, source: u32, source_kind: u32, serial: u32 }
#[repr(C)]
pub struct Snapshot { scope: u32, newest: u32, oldest: u32, capabilities: u32 }
#[repr(C)]
struct Api {
    size: u32, version: u32,
    snapshot: extern "C" fn(&mut Snapshot) -> i32,
    next: extern "C" fn(u32,u32,&mut Event) -> i32,
    report: extern "C" fn(&Report) -> i32,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct Context { actor:u32, equip:u32, quest:u32, area:u32, weapon:u32, style:u32 }
#[derive(Clone, Copy)]
struct Before { context:Context, serial:u32, hp:i16, flags:u32, action:(u16,u16) }
#[derive(Clone, Copy)]
struct GuardResult { serial:u32,cursor:u8,special:bool,no_chip:bool }
#[derive(Clone, Copy)]
struct Follow { serial:u32, source:u8, style:u32, remaining:f32 }
#[derive(Clone, Copy)]
struct EvadeWindow { action:(u16,u16), phase:u8, previous:f32, remaining:f32, paid:bool }
const EMPTY:Event=Event {seq:0, scope:0, kind:0, evidence:0, source:0, source_kind:0,
    serial:UNKNOWN, amount:0, species:UNKNOWN, part:UNKNOWN, hunter_slot:UNKNOWN,
    weapon:UNKNOWN, style:UNKNOWN, area:UNKNOWN};

struct State {
    context:Option<Context>, scope:u32, newest:u32, count:usize, drawn:bool,
    ring:[Event;CAPACITY], before:[Option<Before>;8], depth:usize, skipped:usize,
    capabilities:u32, follow:Option<Follow>, evade:Option<EvadeWindow>, action:Option<(u16,u16)>, guard:Option<GuardResult>,
}
struct GameState(UnsafeCell<State>);
// All access is serialized on the SDK-identified game thread.
unsafe impl Sync for GameState {}
static STATE:GameState=GameState(UnsafeCell::new(State {
    context:None,scope:0,newest:0,count:0,drawn:false,ring:[EMPTY;CAPACITY],
    before:[None;8],depth:0,skipped:0,capabilities:0,follow:None,evade:None,action:None,guard:None
}));
fn with<R>(f:impl FnOnce(&mut State)->R)->R { f(unsafe {&mut *STATE.0.get()}) }

impl State {
    fn oldest(&self)->u32 {
        if self.count==0 {0} else {self.newest+1-self.count as u32}
    }
    fn reset(&mut self) {
        self.scope=self.scope.wrapping_add(1).max(1);
        self.newest=0;
        self.count=0;
        self.depth=0;
        self.skipped=0;
        self.follow=None;
        self.evade=None;
        self.action=None;
        self.guard=None;
    }
    fn native_seen(&self,kind:u32,serial:u32)->bool {
        if serial==UNKNOWN {return false;}
        (self.oldest()..=self.newest).filter(|seq|*seq!=0).any(|seq|{
            let event=self.ring[(seq as usize-1)%CAPACITY];
            event.kind==kind && event.serial==serial &&
                (event.evidence==NATIVE || event.evidence==REPORTED && event.source_kind&NATIVE_SERIAL!=0)
        })
    }
    fn push(&mut self,mut event:Event) {
        if matches!(event.kind,PRECISE|COUNTER|EVADE) &&
            (event.evidence==NATIVE || event.evidence==REPORTED && event.source_kind&NATIVE_SERIAL!=0) &&
            self.native_seen(event.kind,event.serial) {return;}
        let Some(c)=self.context else{return};
        if self.newest==u32::MAX-1 {self.reset();}
        self.newest+=1;
        event.seq=self.newest;
        event.scope=self.scope;
        event.weapon=c.weapon;
        event.style=c.style;
        event.area=c.area;
        self.ring[(self.newest as usize-1)%CAPACITY]=event;
        self.count=(self.count+1).min(CAPACITY);
    }
}
fn context()->Option<(Context,bool)> {
    let Scene::Quest(quest)=Scene::current()? else{return None};
    let hunter=unsafe {Hunter::local()}?;
    if !hunter.is_quest() {return None;}
    let actor=hunter.actor_address();
    let weapon=match WeaponRegistry::current().and_then(|registry|registry.equipped()) {
        Some(EquippedWeapon::Native(kind))=>u32::from(kind.gu_id()),
        Some(EquippedWeapon::Custom(kind))=>u32::from(kind.get()),
        None=>u32::from(hunter.equipped_weapon()?),
    };
    let equip=unsafe {((actor+5060) as *const u32).read()};
    if equip==0 {return None;}
    let style=u8::try_from(weapon).ok().and_then(selected).or_else(||{
        let native=unsafe {((equip+581) as *const u8).read()};
        (weapon<16 && native<=5).then_some(u32::from(native))
    }).unwrap_or(UNKNOWN);
    Some((Context {actor,equip,quest:quest.number(),area:u32::from(hunter.area()),
        weapon,style},
        unsafe {action::weapon_drawn(actor)}))
}
fn refresh()->Option<Context> {
    let live=context();
    with(|s|{
        let current=live.map(|(c,_)|c);
        if s.context!=current {
            s.reset();
            s.context=current;
            s.drawn=live.is_some_and(|(_,drawn)|drawn);
        } else if let Some((_,drawn))=live.filter(|(_,drawn)|*drawn!=s.drawn) {
            s.drawn=drawn;
            s.push(Event {kind:if drawn {DRAW}else{SHEATHE},evidence:NATIVE,..EMPTY});
        }
        current
    })
}
extern "C" fn snapshot(out:&mut Snapshot)->i32 {
    if !service::on_game_thread(){return -1;}
    ready();
    refresh();
    with(|s|{
        *out=Snapshot {scope:if s.context.is_some(){s.scope}else{0},newest:s.newest,
            oldest:s.oldest(),capabilities:s.capabilities};
    });
    1
}
extern "C" fn next(scope:u32,after:u32,out:&mut Event)->i32 {
    if !service::on_game_thread(){return -1;}
    refresh();
    with(|s|{
        if scope==0 || s.context.is_none() || scope!=s.scope{return -2;}
        if after>=s.newest{return 0;}
        let seq=after+1;
        if seq<s.oldest(){return -3;}
        *out=s.ring[(seq as usize-1)%CAPACITY];
        1
    })
}
extern "C" fn report(r:&Report)->i32 {
    if !service::on_game_thread(){return -1;}
    if r.source==0 || r.source_kind&!NATIVE_SERIAL==0 ||
        (r.source_kind&NATIVE_SERIAL!=0 && r.serial>u32::from(u16::MAX)) || !matches!(r.kind,PRECISE|COUNTER|EVADE){return -4;}
    let Some(c)=refresh() else{return -2;};
    if !unsafe {mhgu_sdk::hunter::is_alive(c.actor)} {return -2;}
    with(|s|{
        if r.scope==0 || s.context.is_none() || s.scope!=r.scope{return -2;}
        if r.source_kind&NATIVE_SERIAL!=0 && s.native_seen(r.kind,r.serial){return 0;}
        if (s.oldest()..=s.newest).filter(|seq|*seq!=0).any(|seq|{
            let e=s.ring[(seq as usize-1)%CAPACITY];
            e.evidence==REPORTED && (e.kind,e.source,e.source_kind,e.serial)==
                (r.kind,r.source,r.source_kind,r.serial)
        }){return 0;}
        s.push(Event {kind:r.kind,evidence:REPORTED,source:r.source,source_kind:r.source_kind,
            serial:r.serial,..EMPTY});
        1
    })
}
extern "C" fn on_damage(hit:&HunterDamage) {
    if !service::on_game_thread() || !hit.local || hit.amount==0 || refresh().is_none(){return;}
    with(|s|s.push(Event {kind:DAMAGE,evidence:if hit.source.is_none(){NATIVE}else{SDK_TAGGED},
        source:hit.source.namespace,source_kind:hit.source.kind,amount:hit.amount,
        species:u32::from(hit.kind.0),part:u32::from(hit.part),hunter_slot:u32::from(hit.hunter_slot),
        ..EMPTY}));
}

#[repr(C)]
struct Hit {
    phase:u32,hunter:u32,owner:u32,serial:u32,result:u32,flags:u32,group:u32,slot:u32,
    raw:u32,hde:u32,hts:u32,row:u32,generation:u32,effect:u32,input:u32,
}
#[repr(C)]
struct HunterBus { subscribe:extern "C" fn(extern "C" fn(&Hit)) }
unsafe fn hp(actor:u32)->i16 {unsafe {((actor+5078) as *const i16).read()}}
extern "C" fn on_hit(e:&Hit) {
    if !service::on_game_thread() || !matches!(e.phase,2|3){return;}
    let Some(c)=refresh().filter(|c|c.actor==e.hunter) else{return};
    if e.phase==2 {
        let before=Before {context:c,serial:e.serial,hp:unsafe {hp(c.actor)},flags:e.flags,action:unsafe {action::current(c.actor)}};
        with(|s|{
            if s.depth==s.before.len(){s.skipped+=1;return;}
            s.before[s.depth]=Some(before);
            s.depth+=1;
        });
        return;
    }
    let before=with(|s|{
        if s.skipped!=0{s.skipped-=1;return None;}
        if s.depth==0{return None;}
        s.depth-=1;
        s.before[s.depth].take().filter(|b|b.context==c && b.serial==e.serial)
    });
    let Some(before)=before else{return};
    let loss=i32::from(before.hp)-i32::from(unsafe {hp(c.actor)});
    with(|s|{
        if loss>0 || e.flags&2!=0 {s.follow=None;}
        let native=s.guard.take().filter(|g| g.serial==e.serial &&
            g.cursor==unsafe {((c.actor+12776) as *const u8).read()});
        let point=native.filter(|g|!g.special && g.no_chip && loss==0 &&
            before.action==(e.group as u16,e.slot as u16))
            .and_then(|_|guard_point(c,before.action));
        let accepted=e.serial!=UNKNOWN && before.flags&4!=0 && e.flags&2==0 && e.result==1;
        let precise=accepted && (native.is_some_and(|g|g.special) || point==Some(PRECISE));
        if precise {
            s.push(Event {kind:PRECISE,evidence:NATIVE,serial:e.serial,..EMPTY});
        }
        if loss==0 && accepted && !precise {
            let source=action::custom_id(before.action.0,before.action.1);
            let follow=match (c.weapon,c.style,before.action,source) {
                (0,10,(32,0|1|9|12|14),_)=>Some(0),
                (7,12,_,Some(78))=>Some(78),
                (8,13,_,Some(id @ (89|91)))=>Some(id),
                _=>None,
            };
            if let Some(source)=follow {
                s.follow=Some(Follow {serial:e.serial,source,style:c.style,remaining:12.});
            }
        }
        if loss>0 {
            s.push(Event {kind:HURT,evidence:NATIVE,serial:e.serial,amount:loss as u32,..EMPTY});
        }
        // FHR marks other power callbacks too. Limit ordinary guard to
        // demonstrated shield/guard-capable classes and successful settlement.
        if accepted && (e.flags&1!=0 || precise || point.is_some()) &&
            matches!(c.weapon,0|1|3|9|14|16|17) {
            s.push(Event {kind:DEFENSE,evidence:NATIVE,serial:e.serial,..EMPTY});
        }
    });
}
extern "C" fn ready() {
    if !service::on_game_thread(){return;}
    let previous=with(|s|s.capabilities);
    if previous&3==3{return;}
    let damage=previous&1!=0 || damage::observe_hunter_damage(on_damage);
    let bus=unsafe{service::find_on_game_thread::<HunterBus>(
        c"dongshu::FrontierHunterV1",u32::from_le_bytes(*b"FHR1"))};
    if let Some(bus)=bus.filter(|_|previous&2==0) {(bus.subscribe)(on_hit);}
    let collision=COLLISION.load(core::sync::atomic::Ordering::Relaxed);
    let guard=GUARD_SITE.load(core::sync::atomic::Ordering::Relaxed);
    with(|s|s.capabilities=(u32::from(guard)<<4)|(u32::from(collision)<<3)|
        4|u32::from(damage)|(u32::from(bus.is_some())<<1));
}


fn guard_point(c:Context,source:(u16,u16))->Option<u32> {
    match (c.weapon,c.style,action::custom_id(source.0,source.1)) {
        (9,15,Some(3|37|38|47|49))=>Some(DEFENSE),
        (16,_,Some(14|112))=>Some(PRECISE),
        (17,_,Some(2|14|15|16|44|48|52|53|60|71|74|82))=>Some(DEFENSE),
        _=>None,
    }
}

// Taken only on the successful 2F0670 path. GU's original stack still holds
// the special-result byte and candidate chip. Read without moving either.
unsafe extern "C" fn observe_guard(h:u32,chip:i32,special:u32)->*const core::ffi::c_void {
    if service::on_game_thread() {
        if let Some(c)=refresh().filter(|c|c.actor==h) {
            let cursor=unsafe {((h+12776) as *const u8).read()};
            let pending=unsafe {((h+12768) as *const u8).read()};
            if cursor<20 && pending!=0 {
                let serial=unsafe {((h+12778+2*u32::from((cursor+19)%20)) as *const u16).read()};
                let no_chip=chip==0 && unsafe {((h+5068) as *const u32).read()}&1!=0;
                let guard=GuardResult {serial:u32::from(serial),cursor,special:special==1,no_chip};
                let current=unsafe {action::current(h)};
                let point=no_chip.then(||guard_point(c,current)).flatten();
                with(|s|{
                    if s.capabilities&2!=0 {
                        s.guard=Some(guard);
                    } else {
                        let point=point.filter(|_|s.action==Some(current));
                        if guard.special || point==Some(PRECISE) {
                            s.push(Event {kind:PRECISE,evidence:NATIVE,serial:guard.serial,..EMPTY});
                        }
                        if point.is_some() || guard.special {
                            s.push(Event {kind:DEFENSE,evidence:NATIVE,serial:guard.serial,..EMPTY});
                        }
                    }
                });
            }
        }
    }
    unsafe {GUARD_ORIGINAL}
}

#[unsafe(naked)]
unsafe extern "C" fn guard_site() {
    core::arch::naked_asm!(
        "sub sp,sp,#4","push {{r0-r4,ip,lr}}","vpush {{d0-d7}}",
        "mov r0,r9","ldr r1,[sp,#124]","ldrb r2,[sp,#123]",
        "bl {observe}","str r0,[sp,#92]",
        "vpop {{d0-d7}}","pop {{r0-r4,ip,lr}}","pop {{pc}}",observe=sym observe_guard
    );
}

fn observe_collision(manager:u32) {
    if !service::on_game_thread(){return;}
    let Some(c)=refresh() else{return};
    let Some(scene)=(unsafe {AttackScene::from_raw(manager,c.actor)}) else{return};
    let hunter=scene.hunter();
    if !unsafe {hunter.is_alive()} {
        with(|s|{s.follow=None;s.action=None;s.evade=None;});
        return;
    }
    let elapsed=scene.frames();
    if !elapsed.is_finite() || elapsed<=0. {return;}
    let current=unsafe {action::current(c.actor)};
    let custom=action::custom_id(current.0,current.1);
    let prior=with(|s|s.action.replace(current));
    let previous=unsafe {action::previous(c.actor)};
    with(|s|{
        if s.capabilities&2==0 && prior==Some(previous) && previous!=current {
            let previous_id=action::custom_id(previous.0,previous.1);
            // These paths are exclusive to the weapon's accepted on_block.
            // Without FHR, provide branch evidence without a contact serial.
            let kind=match (c.weapon,c.style,previous,previous_id,custom) {
                (0,10,(32,0|1|9|12|14),_,Some(66|72))=>PRECISE,
                (7,12,_,Some(78),Some(79|80))|
                (8,13,_,Some(89),Some(58|90))|
                (8,13,_,Some(91),Some(59|92))=>COUNTER,
                _=>0,
            };
            if kind!=0 {s.push(Event {kind,evidence:EXCLUSIVE_ACTION,..EMPTY});}
        }
        if let Some(mut follow)=s.follow.take() {
            let accepted=matches!((follow.style,follow.source,custom),
                (10,0,Some(66|72))|(12,78,Some(79|80))|
                (13,89,Some(58|90))|(13,91,Some(59|92)));
            if accepted {
                let kind=if follow.style==10 {PRECISE}else{COUNTER};
                s.push(Event {kind,evidence:NATIVE,serial:follow.serial,..EMPTY});
            } else {
                follow.remaining-=elapsed;
                if follow.remaining>0. {s.follow=Some(follow);}
            }
        }
    });
    let prior_magnet=with(|s|s.evade);
    if c.weapon==16 && prior==Some(previous) && previous!=current &&
        matches!((action::custom_id(previous.0,previous.1),custom),
            (Some(116),Some(160))|(Some(117),Some(159))|(Some(158),Some(162))) &&
        !prior_magnet.is_some_and(|w|w.action==previous && w.paid) {
        with(|s|s.push(Event {kind:EVADE,evidence:EXCLUSIVE_ACTION,..EMPTY}));
    }
    let inv=unsafe {hunter.evade_invulnerability_remaining()};
    let phase=unsafe {action::phase(c.actor)};
    let special=unsafe {((c.actor+10058) as *const u8).read()}&1!=0;
    // Nonstandard weapon protection is not ordinary invulnerability.
    let dive=current==(1,36);
    let magnet=c.weapon==16 && matches!(custom,Some(116|117|158)) &&
        !unsafe {action::waiting_to_start(c.actor)};
    let ordinary=c.weapon<16 && !special && current.0!=32 &&
        !(c.style>=10 && custom.is_some());
    if !inv.is_finite() || inv<=0. || !(dive && special || magnet && !special || ordinary) {
        if !magnet {with(|s|s.evade=None);}
        return;
    }
    let sample=if magnet {
        unsafe {mhgu_sdk::motion::MotionFrame::sample(c.actor)}.frame
    } else {inv};
    if !sample.is_finite() || sample<0. {return;}
    let (unpaid,expanded)=with(|s|{
        let fresh=s.evade.is_none_or(|w|w.action!=current || phase<w.phase ||
            (magnet && sample<w.previous) || (!dive && !magnet && sample>w.previous));
        if fresh {
            s.evade=Some(EvadeWindow {action:current,phase,previous:sample,
                remaining:if magnet {(14.-sample).max(0.)}else{0.},paid:false});
        }
        let w=s.evade.as_mut().unwrap();
        w.phase=phase;
        w.previous=sample;
        let expanded=w.remaining>=elapsed;
        w.remaining=(w.remaining-elapsed).max(0.);
        (!w.paid,expanded)
    });
    if !unpaid {return;}
    let mut contact=None;
    scene.visit_body_hits(|serial,power|{if power>0 && contact.is_none(){contact=Some(serial);}});
    let sphere=magnet && expanded &&
        scene.overlaps_monster_attack(unsafe {((c.actor+64) as *const [f32;3]).read()},250.);
    if contact.is_some() || sphere {
        with(|s|{
            if let Some(window)=s.evade.as_mut(){window.paid=true;}
            s.push(Event {kind:EVADE,evidence:if contact.is_some(){NATIVE}else{EXPANDED_CONTACT},
                serial:contact.map_or(UNKNOWN,u32::from),..EMPTY});
        });
    }
}

// GU expands attack volumes before this caller; its first inner call remains
// owned by the skill package. Keep the normal collision pass intact.
#[forge::hook(offset=0x16b15c)]
unsafe fn collision_pass(manager:u32)->u32 {
    observe_collision(manager);
    original!(manager)
}

static API:Api=Api {size:core::mem::size_of::<Api>() as u32,version:1,snapshot,next,report};
#[forge::entry]
fn start(){
    if unsafe {service::publish(NAME,MAGIC,&API)} {
        let base=forge::mem::text_addr();
        let entry=(base+0x16b15c) as *const [u32;4];
        if unsafe {entry.read()}==[0xe92d4ff0,0xe24dd00c,0xe1a04000,0xeb001d27] {
            forge::install_hook!(base,collision_pass);
            COLLISION.store(true,core::sync::atomic::Ordering::Relaxed);
        }
        let guard=(base+0x2ee60c) as *const [u32;4];
        if unsafe {guard.read()}==[0xe30103c4,0xe3a05001,0xe7990000,0xe5d004d4] {
            let hook=unsafe {forge::sys::hook::forge_hook_create(guard.cast(),guard_site as _,
                core::ptr::addr_of_mut!(GUARD_ORIGINAL))};
            GUARD_SITE.store(!hook.original.is_null(),core::sync::atomic::Ordering::Relaxed);
        }
        mhgu_sdk::scene::when_ready(ready);
    }
}
