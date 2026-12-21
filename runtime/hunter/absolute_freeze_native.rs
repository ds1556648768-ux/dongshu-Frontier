//! Absolute Freeze control and native shatter outcome.
use super::*;

/// The caller owns the original shatter, resistance and life-cycle gates.
pub(crate) fn force_faint(life: Life) -> bool {
    if !mhgu_sdk::service::on_game_thread() || !health_ready(life.hunter)
        || !SESSION.with(|s| s.players.get(&life.hunter)
            .is_some_and(|player| player.managed && player.life == life))
    {
        return false;
    }
    let Some(hunter) = local(life.hunter) else { return false };
    if !unsafe { hunter.is_alive() } {
        return false;
    }
    let hp = unsafe { read::<i16>(life.hunter, 5078) };
    if hp <= 0 {
        return false;
    }
    // 2F0C9C class 1 does not enter the Guts/Moxie branch (class mask 0x25).
    // It still enters the real local faint path when HP reaches zero.
    native_debit(life.hunter, hp as u16) == 1
        && unsafe { read::<i16>(life.hunter, 5078) } == 0
}

use mhgu_sdk::weapon::{controller::{self, ControllerGroup, ExitReason, HunterController},
    style::{Input, input}};

const SLOT: u16 = 0x81c5;
const BASE_MOTION_RATE: u32 = 5296;
// 2A79CC copies the 32-bit sPad positive edges to +5124. 162AA24 maps
// these bits to face/shoulder/directional buttons and both stick directions.
const GAMEPLAY_EDGES: u32 = 0x00ff_fff0;
const NATIVE_POSITIVE_EDGES: u32 = 5124;
static GROUP: ControllerGroup = ControllerGroup::new(u32::from_le_bytes(*b"ABFZ"), 10);
static MODE: HunterController = HunterController {
    slot: SLOT, enter: Some(enter), suspend: Some(suspend), resume: Some(no_resume),
    ..HunterController::new(&GROUP, 1, update, exit)
};
static CONTROL_READY: AtomicBool = AtomicBool::new(false);
static CURRENT: Shared<Option<Control>> = Shared::new(None);
static AIRBORNE: Shared<Option<Airborne>> = Shared::new(None);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hold {
    Absolute,
    Ice,
}

#[derive(Clone, Copy)]
struct Control {
    hold: Hold,
    life: Life,
    area: u8,
    clip: u16,
    frame: f32,
    rate: f32,
    input_edge: bool,
}

#[derive(Clone, Copy)]
struct Airborne {
    life: Life,
    area: u8,
    action: (u16, u16),
    hit_cursor: u8,
}

fn hit_cursor(hunter: u32) -> u8 {
    // 170758 advances this cursor on accepted native contact.
    unsafe { read(hunter, 12776) }
}

fn airborne_reaction(action: (u16, u16)) -> bool {
    matches!(action, (64, 4 | 5 | 8 | 25 | 36 | 139))
}

fn live(life: Life) -> Option<Hunter<'static>> {
    if !mhgu_sdk::service::on_game_thread() || !SESSION.with(|s|
        s.players.get(&life.hunter).is_some_and(|p| p.managed && p.life == life))
    {
        return None;
    }
    local(life.hunter).filter(|a| a.is_quest() && unsafe { a.is_alive() })
}

fn ground(a: &Hunter<'_>) -> bool {
    let c = a.character();
    !a.airborne() && !unsafe { a.is_restrained() || action::forced(a.actor_address()) }
        && c.floor_at(c.position()).is_some_and(f32::is_finite)
}

fn owned(control: Control) -> Option<Hunter<'static>> {
    let a = live(control.life)?;
    (a.area() == control.area && a.current_action() == (16, SLOT)
        && a.character().packed_motion() == control.clip).then_some(a)
}

pub(crate) fn start(life: Life) -> u32 {
    let Some(a) = live(life) else { return EFFECT_REJECTED };
    if held(life) || AIRBORNE.with(|v| v.is_some_and(|state| state.life == life)) {
        return EFFECT_RETAINED;
    }
    if !a.airborne() {
        return start_ground(life, &a, Hold::Absolute);
    }
    if !CONTROL_READY.load(Ordering::Acquire) { return EFFECT_NO_DRIVER; }
    let action = a.current_action();
    let hit_cursor = hit_cursor(life.hunter);
    if !airborne_reaction(action) || hit_cursor >= 20
        || unsafe { action::phase(life.hunter) } != 0 || CURRENT.with(|v| v.is_some())
    {
        return EFFECT_REJECTED;
    }
    AIRBORNE.with(|v| {
        if v.is_some() { return EFFECT_REJECTED; }
        *v = Some(Airborne { life, area: a.area(), action, hit_cursor });
        EFFECT_QUEUED
    })
}

pub(super) fn hold_ice(life: Life) -> u32 {
    let Some(a) = live(life) else { return EFFECT_REJECTED };
    if held_ice(life) { return EFFECT_RETAINED; }
    start_ground(life, &a, Hold::Ice)
}

fn start_ground(life: Life, a: &Hunter<'_>, hold: Hold) -> u32 {
    if CURRENT.with(|v| v.is_some()) || AIRBORNE.with(|v| v.is_some()) || !ground(a) || a.current_action().0 == 16
        || !unsafe { input::commands_enabled(life.hunter) }
    {
        return EFFECT_REJECTED;
    }
    if !CONTROL_READY.load(Ordering::Acquire) { return EFFECT_NO_DRIVER; }
    let frame = a.character().motion_sample();
    let rate = unsafe { read::<f32>(life.hunter, BASE_MOTION_RATE) };
    if !frame.is_finite() || frame < 0.0 || !rate.is_finite() || rate < 0.0 {
        return EFFECT_NO_DRIVER;
    }
    let clip = a.character().packed_motion();
    CURRENT.with(|v| *v = Some(Control { hold, life, area: a.area(), clip, frame, rate, input_edge: false }));
    if unsafe { MODE.start(life.hunter, 1) } && held_by(life, hold) {
        return EFFECT_STARTED;
    }
    release_control(life, hold);
    EFFECT_REJECTED
}

// Observes the original native fall. No custom movement, hit or timer runs
// until GU has actually landed the same hunter in the same area.
pub(crate) fn poll_landing(life: Life) -> u32 {
    let Some(queued) = AIRBORNE.with(|v| *v).filter(|state| state.life == life)
        else { return EFFECT_REJECTED };
    let Some(a) = live(life).filter(|a| a.area() == queued.area
        && hit_cursor(life.hunter) == queued.hit_cursor)
    else {
        release(life);
        return EFFECT_REJECTED;
    };
    let action = a.current_action();
    if a.airborne() && action == queued.action { return EFFECT_QUEUED; }
    if a.airborne() || (action != queued.action && action != (1, 0)) {
        release(life);
        return EFFECT_REJECTED;
    }
    // Let the native landing reaction relinquish forced ownership.
    if !ground(&a) && action == queued.action { return EFFECT_QUEUED; }
    release(life);
    start_ground(life, &a, Hold::Absolute)
}

pub(crate) fn held(life: Life) -> bool {
    held_by(life, Hold::Absolute)
}

pub(super) fn held_ice(life: Life) -> bool {
    held_by(life, Hold::Ice)
}

fn held_by(life: Life, hold: Hold) -> bool {
    CURRENT.with(|v| *v).filter(|r| r.life == life && r.hold == hold).and_then(owned)
        .is_some_and(|a| ground(&a) && unsafe { read::<f32>(life.hunter, BASE_MOTION_RATE) } == 0.0)
}

pub(crate) fn take_input_edge(life: Life) -> bool {
    take_edge(life, Hold::Absolute)
}

pub(super) fn take_ice_input_edge(life: Life) -> bool {
    take_edge(life, Hold::Ice)
}

fn take_edge(life: Life, hold: Hold) -> bool {
    if !held_by(life, hold) { return false; }
    CURRENT.with(|v| {
        let Some(run) = v.as_mut().filter(|r| r.life == life && r.hold == hold) else { return false; };
        core::mem::take(&mut run.input_edge)
    })
}

pub(super) fn gameplay_edge(hunter: u32) -> bool {
    unsafe { input::commands_enabled(hunter) && !input::item_selector_active(hunter)
        && read::<u32>(hunter, NATIVE_POSITIVE_EDGES) & GAMEPLAY_EDGES != 0 }
}

pub(crate) fn reset() {
    AIRBORNE.with(|v| *v = None);
    if let Some(run) = CURRENT.with(|v| *v) {
        release_control(run.life, run.hold);
    }
}

fn restore(run: Control) {
    if owned(run).is_some() && unsafe { read::<f32>(run.life.hunter, BASE_MOTION_RATE) } == 0.0 {
        unsafe { action::set_motion_rate(run.life.hunter, run.rate) };
    }
}

pub(crate) fn release(life: Life) -> bool {
    if !mhgu_sdk::service::on_game_thread() { return false; }
    let waiting = AIRBORNE.with(|v| {
        if v.is_some_and(|state| state.life == life) { v.take().is_some() } else { false }
    });
    release_control(life, Hold::Absolute) || waiting
}

pub(super) fn release_ice(life: Life) -> bool {
    release_control(life, Hold::Ice)
}

fn release_control(life: Life, hold: Hold) -> bool {
    if !mhgu_sdk::service::on_game_thread() { return false; }
    let Some(run) = CURRENT.with(|v| *v).filter(|r| r.life == life && r.hold == hold)
        else { return false };
    restore(run);
    if live(life).is_some() {
        unsafe { MODE.release(life.hunter) };
    }
    CURRENT.with(|v| if v.is_some_and(|r| r.life == life && r.hold == hold) { *v = None });
    true
}

// 539F4C integrates these native vectors independently of the animation.
unsafe fn stop_ground_movement(hunter: u32) {
    unsafe {
        ((hunter + 4112) as *mut [f32; 3]).write([0.0; 3]);
        ((hunter + 4128) as *mut [f32; 3]).write([0.0; 3]);
    }
}

// 16919C retires motion-bound contacts when the owner's motion changes.
// Absolute Freeze replays that motion. Retire its live player body contacts
// without touching independent contacts, launched shells or other owners.
unsafe fn clear_motion_contacts(hunter: u32) {
    let manager = unsafe { read::<u32>(forge::mem::text_addr(), 0x1857830) };
    if manager == 0 { return; }
    let mut next = unsafe { read::<u32>(manager, 8224) };
    while let Some(contact) = unsafe { mhgu_sdk::combat::collision::Contact::from_raw(next) } {
        let motion_bound_body = unsafe { read::<u8>(next, 16) == 0 && read::<u8>(next, 49) & 1 != 0 };
        if motion_bound_body && contact.owner_address() == hunter {
            contact.disable();
        }
        next = unsafe { read::<u32>(next, 44) };
    }
}

unsafe extern "C" fn enter(hunter: u32, peer: bool, value: u16) -> bool {
    let Some(run) = CURRENT.with(|v| *v)
        .filter(|r| r.life.hunter == hunter && !peer && value == 1)
        else { return false };
    let Some(a) = live(run.life).filter(|a| a.area() == run.area && ground(a))
        else { return false };
    let request = u32::from(run.clip >> 8) * 1000 + u32::from(run.clip & 255);
    if unsafe { action::play_motion(hunter, request, run.frame, 0.0) } != Some(run.clip)
        || a.character().packed_motion() != run.clip
    {
        return false;
    }
    unsafe {
        action::set_motion_rate(hunter, 0.0);
        stop_ground_movement(hunter);
        clear_motion_contacts(hunter);
    }
    true
}

unsafe extern "C" fn update(hunter: u32, _: &Input) -> u32 {
    let Some(run) = CURRENT.with(|v| *v).filter(|r| r.life.hunter == hunter)
        else { return controller::FINISH };
    if !owned(run).is_some_and(|a| ground(&a)) {
        return controller::FINISH;
    }
    unsafe {
        action::set_motion_rate(hunter, 0.0);
        stop_ground_movement(hunter);
    }
    if gameplay_edge(hunter) {
        CURRENT.with(|v| if let Some(control) = v.as_mut().filter(|r| r.life == run.life) {
            control.input_edge = true;
        });
    }
    0
}

unsafe extern "C" fn exit(hunter: u32, reason: ExitReason) {
    let previous = CURRENT.with(|v| if v.is_some_and(|r| r.life.hunter == hunter) {
        v.take()
    } else { None });
    if reason != ExitReason::Retired && let Some(run) = previous { restore(run); }
}

unsafe extern "C" fn suspend(hunter: u32) {
    unsafe { exit(hunter, ExitReason::Interrupted) };
}

unsafe extern "C" fn no_resume(_: u32, _: bool, _: u16) -> bool { false }

extern "C" fn register() {
    CONTROL_READY.store(unsafe { MODE.register() }, Ordering::Release);
}

pub(crate) fn install() {
    controller::when_ready(register);
}
