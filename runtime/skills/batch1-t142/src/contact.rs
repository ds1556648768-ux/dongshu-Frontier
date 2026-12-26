//! Confirm overlap only on the path where GU would normally skip the hunter.
//! No secondary damage dispatch, no change to guard or invulnerability decisions.
use super::*;
use alloc::vec::Vec;

#[derive(Clone, Copy)]
struct Before { hunter:u32, serial:u32, hp:i16, action:(u16,u16) }
#[derive(Clone,Copy)]
struct Dive {hunter:u32,phase:u8,paid:bool}
static DIVE:Shared<Option<Dive>>=Shared::new(None);

// Same native 2F0670 success later confirmed by the FHR settlement.
#[derive(Clone,Copy)]
struct GuardReturn {hunter:u32,cursor:u8,serial:u16,precise:bool,no_chip:bool}
static GUARD_RETURN:Shared<Option<GuardReturn>>=Shared::new(None);

#[derive(Clone,Copy,PartialEq,Eq)]
enum GuardPoint {Ordinary,Precise}
#[derive(Clone,Copy,PartialEq,Eq)]
struct Protection {hunter:u32,equip:u32,area:u8,action:(u16,u16)}
static GUARD_PROTECTION:Shared<Option<Protection>>=Shared::new(None);

#[derive(Clone,Copy)]
struct MagnetEvade {source:Protection,frame:f32,remaining:f32,paid:bool}
static MAGNET_EVADE:Shared<Option<MagnetEvade>>=Shared::new(None);

unsafe fn magnet_evade_transition(h:u32,weapon:Option<batch1::Weapon>,current:(u16,u16))->bool {
    use mhgu_sdk::weapon::style::action::custom_id;
    let prior=MAGNET_EVADE.with(|p|p.take());
    if weapon!=Some(batch1::Weapon::Custom(16)) {return false;}
    let now=protection(h,current);
    let action=custom_id(current.0,current.1);
    if matches!(action,Some(116|117|158)) {
        if mhgu_sdk::weapon::style::action::waiting_to_start(h) {return false;}
        let motion=mhgu_sdk::motion::MotionFrame::sample(h);
        let frame=motion.frame;
        if !frame.is_finite() || frame<0. {return false;}
        let (paid,remaining)=prior.filter(|p|p.source==now && frame>=p.frame)
            .map_or((false,(14.-frame).max(0.)),|p|(p.paid,p.remaining));
        MAGNET_EVADE.with(|p|*p=Some(MagnetEvade{source:now,frame,remaining,paid}));
        return false;
    }
    // The installed FMSA branch table has no other route to these
    // destinations. Condition 12 requires the weapon's confirmed overlap.
    prior.is_some_and(|prior|!prior.paid && prior.source.hunter==h && prior.source.equip==now.equip &&
        prior.source.area==now.area && matches!((custom_id(prior.source.action.0,prior.source.action.1),action),
            (Some(116),Some(160))|(Some(117),Some(159))|(Some(158),Some(162))))
}

fn magnet_sphere_evade(scene:&mhgu_sdk::combat::collision::attack::AttackScene<'_>,position:[f32;3],evading:bool)->bool {
    let elapsed=scene.frames();
    MAGNET_EVADE.with(|p|{
        let Some(evade)=p.as_mut().filter(|evade|!evade.paid && elapsed>0.) else {return false;};
        let open=elapsed<=evade.remaining;
        evade.remaining=batch1::decay(evade.remaining,elapsed);
        // Installed FMSA event 42 opens for seven source ticks. MSHT family
        // 121 selector 11 uses the 250-unit sphere at the hunter's root.
        let hit=open && evading && scene.overlaps_monster_attack(position,250.);
        evade.paid=hit;
        hit
    })
}

unsafe fn award_evade(h:u32,equipped:Option<batch1::Weapon>,allow_lion:bool,confirmed:bool) {
    let Some((restore,equip))=STATE.with(|s|{
        if s.actor!=h || (s.evaded && !confirmed) ||
            !(s.active(DODGE)||s.active(FLOW)||s.active(CHARGE)||(allow_lion && s.active(points::LION_INDEX))) {return None;}
        s.evaded=true;s.evades=s.evades.wrapping_add(1);
        if s.active(DODGE) {s.boost=batch1::dodge_duration(equipped);}
        s.charge(15.);
        Some((s.active(FLOW),s.equip))
    }) else {return;};
    if allow_lion && snapshot().active(points::LION_INDEX) {lion::defend(h,equip);}
    if restore && let Some(amount)=batch1::flow(equipped) && read::<i32>(h,10104)>0 {
        hunter::restore_sharpness(h,amount);
    }
}

unsafe fn protection(h:u32,action:(u16,u16))->Protection {
    Protection{hunter:h,equip:read(h,5060),area:hunter::area(h),action}
}

fn guard_point(weapon:Option<batch1::Weapon>,source:(u16,u16))->Option<GuardPoint> {
    use batch1::Weapon;
    use mhgu_sdk::weapon::style::{action,selected};
    match (weapon,action::custom_id(source.0,source.1)) {
        // Each policy rejects outside its guard window. A successful
        // SDK InPlace settlement keeps this slot and sets chip to zero.
        (Some(Weapon::Native(9)),Some(3|37|38|47|49)) if selected(9)==Some(15)=>Some(GuardPoint::Ordinary),
        (Some(Weapon::Custom(16)),Some(14|112))=>Some(GuardPoint::Precise),
        (Some(Weapon::Custom(17)),Some(2|14|15|16|44|48|52|53|60|71|74|82))=>Some(GuardPoint::Ordinary),
        _=>None,
    }
}

fn protected_attack(weapon:Option<batch1::Weapon>,current:(u16,u16))->bool {
    use batch1::Weapon;
    use mhgu_sdk::weapon::style::action::custom_id;
    matches!((weapon,custom_id(current.0,current.1)),
        (Some(Weapon::Custom(16)),Some(57|76|77|99|105|113..=115|157|159|160|162))|
        (Some(Weapon::Custom(17)),Some(1|34))|
        (Some(Weapon::Custom(18)),Some(18)))
}

#[derive(Clone,Copy)]
struct FollowGuard {
    hunter:u32, equip:u32, area:u8, weapon:u8, style:u32, source:(u16,u16),
    ordinary_paid:bool, paid:bool, remaining:f32, reflection:Option<reflection::Incoming>,
}
static FOLLOW_GUARD:Shared<Option<FollowGuard>>=Shared::new(None);

fn guard_route(h:u32,source:(u16,u16),ordinary_paid:bool)->Option<FollowGuard> {
    use mhgu_sdk::weapon::style::{action,selected};
    let Some(batch1::Weapon::Native(weapon))=weapon(h) else {return None;};
    let style=selected(weapon)?;
    match (weapon,style,source,action::custom_id(source.0,source.1)) {
        (0,10,(32,0|1|9|12|14),_)|(7,12,_,Some(78))|(8,13,_,Some(89|91))=>{},
        _=>return None,
    }
    unsafe {
        let equip=read::<u32>(h,5060);
        let state=snapshot();
        (equip!=0 && state.actor==h && state.equip==equip &&
            (state.active(points::LION_INDEX) || (style==10 &&
                (state.active(BLOCK) || state.active(REFLECTION) || onslaught::ready(h,equip)))))
            .then_some(FollowGuard{hunter:h,equip,area:hunter::area(h),weapon,style,
                source,ordinary_paid,paid:false,remaining:12.,reflection:None})
    }
}

unsafe fn guard_followup(h:u32)->bool {
    use mhgu_sdk::weapon::style::{action,selected};
    let Some(mut follow)=FOLLOW_GUARD.with(|p|p.take()) else {return false;};
    if follow.hunter!=h || follow.equip!=read::<u32>(h,5060) ||
        follow.area!=hunter::area(h) || !hunter::is_alive(h) ||
        weapon(h)!=Some(batch1::Weapon::Native(follow.weapon)) ||
        selected(follow.weapon)!=Some(follow.style) {return false;}
    let current=action::current(h);
    // These public actions are entered only by each style's accepted
    // on_block followup. No SDK or weapon result is read or consumed.
    let success=match (follow.style,action::custom_id(follow.source.0,follow.source.1)) {
        (10,_)=>matches!(action::custom_id(current.0,current.1),Some(66|72)),
        (12,Some(78))=>matches!(action::custom_id(current.0,current.1),Some(79|80)),
        (13,Some(89))=>matches!(action::custom_id(current.0,current.1),Some(58|90)),
        (13,Some(91))=>matches!(action::custom_id(current.0,current.1),Some(59|92)),
        _=>false,
    };
    if success && !follow.paid {
        if follow.style==10 {
            // Great Sword explicitly closes the precise-guard window in
            // guard_policy. The others contribute only to Lion's defense gate.
            STATE.with(|s|if s.actor==h && s.equip==follow.equip && s.active(BLOCK) {
                s.blocked=batch1::guard_add(s.blocked,!follow.ordinary_paid);
            });
            if !follow.ordinary_paid {onslaught::guard(h);}
            if let Some(entry)=follow.reflection.take() {entry.reflect(h);}
        }
        lion::defend(h,follow.equip);
        follow.paid=true;
    }
    if success {
        FOLLOW_GUARD.with(|p|*p=Some(follow));
        return true;
    }
    if !follow.paid && current==follow.source {
        follow.remaining=batch1::decay(follow.remaining,mhgu_sdk::combat::collision::scene_frames());
        if follow.remaining>0. {
            FOLLOW_GUARD.with(|p|*p=Some(follow));
            return true;
        }
    }
    false
}
static HP_BEFORE:Shared<Vec<Before>>=Shared::new(Vec::new());

// The registry distinguishes custom weapons from their native carriers.
// Previous skills still work without an extension registry for native arms.
pub(crate) fn weapon(h:u32)->Option<batch1::Weapon> {
    use mhgu_sdk::weapon::{EquippedWeapon, registry::WeaponRegistry};
    if let Some(id)=WeaponRegistry::current().and_then(|r|r.equipped()) {
        return Some(match id {
            EquippedWeapon::Native(kind)=>batch1::Weapon::Native(kind.gu_id()),
            EquippedWeapon::Custom(kind)=>batch1::Weapon::Custom(kind.get()),
        });
    }
    unsafe {hunter::equipped_weapon(h)}.map(batch1::Weapon::Native)
}
static MANAGER:AtomicU32=AtomicU32::new(0);
#[forge::hook(offset=0x16ab18)]
unsafe fn collision_frame(manager:u32)->u32 {
    static READY:AtomicU32=AtomicU32::new(0);
    if READY.load(Relaxed)==0 && let Some(bus)=crate::fhr::api(){
        (bus.subscribe)(settled);
        READY.store(1,Relaxed);
    }
    let h=local();
    assault::begin_pass();
    if h==0 {
        public_api::clear_quest();
        STATE.with(|s|*s=EMPTY);
        status_pursuit::clear();
        breakthrough::clear();
        reflection::clear();
        ice_field::clear();
        provocation::clear();
        cheer::clear();
        lion::clear();
        GUARD_RETURN.with(|p|*p=None);
        GUARD_PROTECTION.with(|p|*p=None);
        MAGNET_EVADE.with(|p|*p=None);
        FOLLOW_GUARD.with(|p|*p=None);
        DIVE.with(|d|*d=None);
        bow_consumption::clear();
    }
    let old=MANAGER.swap(manager,Relaxed);
    let r=original!(manager);
    MANAGER.store(old,Relaxed);
    r
}

// First call in 16B15C, after GU expanded attacks in 16ABAC.
#[forge::hook(offset=0x17260c)]
unsafe fn pass(arg:u32)->u32 {
    let r=original!(arg);
    let m=MANAGER.load(Relaxed);
    let h=local();
    if m==0 || h==0 {return r;}
    update(h);
    let follow_protection=guard_followup(h);
    let current=mhgu_sdk::weapon::style::action::current(h);
    let equipped=weapon(h);
    if magnet_evade_transition(h,equipped,current) {award_evade(h,equipped,true,true);}
    if equipped==Some(batch1::Weapon::Custom(16)) &&
        MAGNET_EVADE.with(|p|p.is_some()) &&
        let Some(scene)=mhgu_sdk::combat::collision::attack::AttackScene::from_raw(m,h) &&
        magnet_sphere_evade(&scene,read(h,64),read::<f32>(h,11072)>0. && read::<u8>(h,10058)&1==0) {
        award_evade(h,equipped,true,true);
        return r;
    }
    if MAGNET_EVADE.with(|p|p.is_some_and(|evade|evade.paid)) {return r;}
    let point_protection=GUARD_PROTECTION.with(|p|{
        if p.is_some_and(|expected|expected!=protection(h,current)) {*p=None;}
        p.is_some()
    });
    if point_protection || protected_attack(equipped,current) {return r;}
    let s=snapshot();
    if s.actor!=h {return r;}
    let emergency=mhgu_sdk::weapon::style::action::current(h)==(1,36);
    let unpaid=DIVE.with(|d|{
        if !emergency {*d=None;return false;}
        let phase=read::<u8>(h,5);
        if d.is_none_or(|prior|prior.hunter!=h || phase<prior.phase) {
            *d=Some(Dive{hunter:h,phase,paid:false});
        }
        let dive=d.as_mut().unwrap();
        dive.phase=phase;
        !dive.paid
    });
    let special_inv=read::<u8>(h,10058)&1!=0;
    if s.inv<=0. || if emergency {
        !(unpaid && special_inv && s.active(FLOW))
    } else {
        s.evaded || special_inv || !(s.active(DODGE)||s.active(FLOW)||s.active(CHARGE)||(!follow_protection && s.active(points::LION_INDEX)))
    } {return r;}
    let Some(scene)=mhgu_sdk::combat::collision::attack::AttackScene::from_raw(m,h) else {return r;};
    let mut overlaps=false;
    let custom=matches!(equipped,Some(batch1::Weapon::Custom(16..=18)));
    scene.visit_body_hits(|_,power|overlaps|=!custom || power>0);
    if !overlaps {return r;}
    if emergency {
        if batch1::flow(weapon(h)).is_some() && read::<i32>(h,10104)>0 {
            DIVE.with(|d|if let Some(dive)=d.as_mut(){dive.paid=true;});
            STATE.with(|state|state.evades=state.evades.wrapping_add(1));
            hunter::restore_sharpness(h,2);
        }
        return r;
    }
    MAGNET_EVADE.with(|p|if let Some(evade)=p.as_mut() {evade.paid=true;});
    award_evade(h,equipped,!follow_protection,false);
    r
}

extern "C" fn settled(e:&crate::fhr::Event) {
    use crate::fhr::*;
    let h=e.hunter;
    if h==0 || !unsafe {hunter::local()}.is_some_and(|id|id==h) {return;}
    if e.phase==crate::fhr::BEFORE {
        reflection::before(h,e.serial);
        let hp=unsafe {read::<i16>(h,5078)};
        let action=unsafe {mhgu_sdk::weapon::style::action::current(h)};
        HP_BEFORE.with(|stack|stack.push(Before{hunter:h,serial:e.serial,hp,action}));
        return;
    }
    if e.phase!=AFTER {return;}
    let before=HP_BEFORE.with(|stack|match stack.pop() {
        Some(b) if b.hunter==h && b.serial==e.serial=>Some(b),
        _=>{stack.clear();None},
    });
    let lost=before.is_some_and(|b|(unsafe {read::<i16>(h,5078)})<b.hp);
    let native=GUARD_RETURN.with(|p|p.take()).filter(|guard|
        guard.hunter==h && e.serial==u32::from(guard.serial) &&
        unsafe {read::<u8>(h,12776)==guard.cursor});
    let equipped=weapon(h);
    let knocked=e.flags&THROWN!=0;
    let r=e.result;
    let point=if !lost && native.is_some_and(|guard|!guard.precise && guard.no_chip) {
        before.filter(|b|(u32::from(b.action.0),u32::from(b.action.1))==(e.group,e.slot))
            .and_then(|b|guard_point(equipped,b.action))
    } else {None};
    let precise=native.is_some_and(|guard|guard.precise) || point==Some(GuardPoint::Precise);
    let guarded=e.flags&GUARD!=0 || precise || point.is_some();
    // FHR marks power callbacks too. Accel Axe's InPlace armor reduces
    // damage through that callback, but the weapon has no shield.
    let successful_guard=e.flags&SKILL_WINDOW!=0 && guarded && r==1 && !knocked && batch1::ordinary_guard(equipped);
    STATE.with(|s|{
        if s.actor!=h {return;}
        if lost {
            s.blood=0;
            s.heal_pending=0;
        }
        if e.flags&SKILL_WINDOW==0 {return;}
        if successful_guard {
            s.guards=s.guards.wrapping_add(1);
            if s.active(BLOCK) {s.blocked=batch1::guard_add(s.blocked,precise);}
        } else if knocked {s.knockback();}
    });
    if lost || knocked {
        FOLLOW_GUARD.with(|p|*p=None);
        GUARD_PROTECTION.with(|p|*p=None);
        MAGNET_EVADE.with(|p|*p=None);
    }
    if successful_guard && point.is_some() && let Some(b)=before {
        GUARD_PROTECTION.with(|p|*p=Some(unsafe {protection(h,b.action)}));
    }
    if lost && knocked {lion::knockdown(h);}
    let reflect=reflection::after(h,e.serial,successful_guard);
    if !precise && native.is_some() && !lost && !knocked && r==1 && e.flags&SKILL_WINDOW!=0 &&
        let Some(b)=before && let Some(mut follow)=guard_route(h,b.action,successful_guard) {
        if follow.style==10 {follow.reflection=reflect;}
        FOLLOW_GUARD.with(|p|{
            if let Some(prior)=*p && !prior.paid && prior.hunter==h && prior.equip==follow.equip &&
                prior.style==follow.style && prior.source==follow.source {
                follow.ordinary_paid|=prior.ordinary_paid;
                // The weapon can merge two receipts into one success action.
                // Reflect only when a unique original contact remains known.
                follow.reflection=follow.reflection.filter(|entry|
                    prior.reflection.is_some_and(|old|entry.same_contact(&old)));
            }
            *p=Some(follow);
        });
    }
    unsafe {cheer::settled(h,e);}
    if successful_guard {
        onslaught::guard(h);
        if precise {lion::defend(h,unsafe {read(h,5060)});}
    }
}
#[forge::hook(offset=0x48c4f0)]
unsafe fn projectile_spawn(manager:u32,shot:u32,flags:u32)->u32 {
    let launch=reflection::projectile_launch(shot);
    let source=bow_consumption::spawning(shot,||original!(manager,shot,flags));
    if let Some(launch)=launch {
        reflection::projectile_created(source,launch);
    }
    source
}

#[forge::hook(offset=0x4a18b4)]
unsafe fn projectile_release(source:u32,a:u32,b:u32)->u32 {
    if mhgu_sdk::service::on_game_thread() {
        bow_consumption::release(source);
        reflection::projectile_release(source);
    }
    original!(source,a,b)
}
// Keep the original guard provider's 2F0670 entry. Its special output is
// written only when native Adept Guard has accepted the guard transition.
unsafe extern "C" fn defense_return(h:u32,damage:*mut i32,result:u32,special:u32)->u32 {
    if h!=0 && mhgu_sdk::service::on_game_thread() && local()==h {
        let cursor=read::<u8>(h,12776);
        GUARD_RETURN.with(|p|*p=if result==1 && cursor<20 && read::<u8>(h,12768)!=0 {
            Some(GuardReturn{hunter:h,cursor,serial:read::<u16>(h,12778+2*u32::from((cursor+19)%20)),
                precise:special==1,no_chip:!damage.is_null() && damage.read()==0 && read::<u32>(h,5068)&1!=0})
        }else{None});
        provocation::reduce(h,damage);
    }
    addr(if result==1 {0x2ee5b8}else{0x2ee6e8})
}

#[unsafe(naked)]
unsafe extern "C" fn defense_site() {
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "mov r2,r0","mov r0,sb","add r1,sp,#0x74","ldrb r3,[sp,#0x73]",
        "bl {finish}","mov ip,r0","vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "cmp r0,#1","bx ip",finish=sym defense_return
    );
}

pub fn install(base:u32) {
    unsafe {
        forge::sys::hook::forge_hook_create((base+0x2ee5b0) as _,defense_site as _,core::ptr::null_mut());
    }
    forge::install_hook!(base,projectile_spawn);
    forge::install_hook!(base,projectile_release);
    forge::install_hook!(base,collision_frame);
    forge::install_hook!(base,pass);
}
