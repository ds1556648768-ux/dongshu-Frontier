//! Source 1167 particles from em145 HD, converted to native GU PEL/EFL.
use crate::api::Life;
use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{archive, hunter::Hunter, particle::{self, Anchor, Bank}, sync::Shared};

static BANK: Bank = Bank::new(
    cr"effect\fz_absice\particles",
    include_bytes!("assets/absolute_freeze_fx.routes.bin"),
);
static READY: AtomicBool = AtomicBool::new(false);
static ACTIVE: Shared<Option<Presentation>> = Shared::new(None);
static UNITS: Shared<BTreeMap<u32, u8>> = Shared::new(BTreeMap::new());

// Original nodes 2, 4, 7, 11, 13, 17 mapped by mhfz-weapon-port's hunter::BONES.
const JOINTS: [i16; 6] = [0, 15, 18, 5, 7, 11];
const ROOT: i16 = 0;
const FROST: usize = 0; // 1167:32
const CRYSTAL: usize = 1; // 1167:33
const SHARD: usize = 2; // 1167:34
const ROOT_ICE: usize = 3; // 1167:37
const INPUT: usize = 4; // 1167:43
const ROOT_MIST: usize = 5; // 1167:47
const ROOT_BREAK: usize = 6; // 1167:48
const TRANSIENT: u8 = 8;

#[derive(Clone, Copy)]
struct Presentation {
    life: Life,
    area: u8,
    segments: u8,
    grounded: bool,
    step: u16,
}

fn hunter(life: Life) -> Option<Hunter<'static>> {
    unsafe { Hunter::local() }
        .filter(|hunter| hunter.actor_address() == life.hunter && hunter.is_quest())
}

extern "C" fn released(unit: u32) {
    UNITS.with(|units| units.remove(&unit));
}

fn ready() -> bool {
    if !READY.load(Relaxed) {
        let bound = archive::bind(archive::Route {
            namespace: c"fz_absice",
            archive: cr"arc\dongshu\absolute_freeze_fx",
            dependency: None,
        });
        if !bound || !particle::observe_release(released) {
            return false;
        }
        unsafe { BANK.preload() };
        READY.store(true, Relaxed);
    }
    unsafe { BANK.resource() != 0 }
}

fn track(route: usize, anchor: Anchor, tag: u8) {
    unsafe {
        BANK.emit_tracked(route, anchor, |unit| {
            UNITS.with(|units| units.insert(unit, tag));
        });
    }
}

fn hold(run: Presentation, hunter: Hunter<'_>, input: bool) {
    if !ready() {
        return;
    }
    let Some(parent) = hunter.character().particle_parent() else { return };
    let joint = |joint| Anchor::Joint { parent, joint, offset: None };
    let attached = JOINTS[..usize::from(run.segments)].iter().copied().map(|j| (CRYSTAL, j));
    let root = [(ROOT_ICE, ROOT), (ROOT_MIST, ROOT)];
    for (tag, (route, node)) in attached.enumerate().map(|(i, item)| (i as u8, item))
        .chain(root.into_iter().filter(|_| run.grounded).enumerate().map(|(i, item)| (i as u8 + 6, item)))
    {
        if !UNITS.with(|units| units.values().any(|&id| id == tag)) {
            track(route, joint(node), tag);
        }
    }
    if run.step != 0 && run.step % 12 == 0 {
        track(FROST, joint(ROOT), TRANSIENT);
    }
    if input {
        track(INPUT, joint(ROOT), TRANSIENT);
    }
}

pub(super) fn enter(life: Life, segments: u8, grounded: bool) {
    let Some(hunter) = hunter(life) else { return };
    let run = Presentation {
        life,
        area: hunter.area(),
        segments: segments.min(JOINTS.len() as u8),
        grounded,
        step: 0,
    };
    if !ACTIVE.with(|active| {
        if active.is_some() { return false; }
        *active = Some(run);
        true
    }) {
        return;
    }
    hold(run, hunter, false);
}

pub(super) fn land(life: Life) {
    let Some(run) = ACTIVE.with(|active| {
        let run = active.as_mut().filter(|run| run.life == life && !run.grounded)?;
        run.grounded = true;
        Some(*run)
    }) else { return };
    if let Some(hunter) = hunter(life).filter(|hunter| hunter.area() == run.area) {
        hold(run, hunter, false);
    }
}

pub(super) fn held_step(life: Life, input: bool) {
    let Some(run) = ACTIVE.with(|active| {
        let run = active.as_mut().filter(|run| run.life == life)?;
        run.step += u16::from(run.grounded);
        Some(*run)
    }) else { return };
    if let Some(hunter) = hunter(life).filter(|hunter| hunter.area() == run.area) {
        hold(run, hunter, input && run.grounded);
    } else {
        release(life, false);
    }
}

fn stop() {
    let units = UNITS.with(core::mem::take);
    for (unit, _) in units {
        unsafe { particle::stop_unit(unit) };
    }
}

pub(super) fn release(life: Life, shatter: bool) {
    let Some(run) = ACTIVE.with(|active| active.take_if(|run| run.life == life)) else { return };
    stop();
    if !shatter || !ready() {
        return;
    }
    let Some(hunter) = hunter(life).filter(|hunter| hunter.area() == run.area) else { return };
    let character = hunter.character();
    for &joint in &JOINTS[..usize::from(run.segments)] {
        if let Some(position) = character.joint_position(joint as u16) {
            unsafe { BANK.emit(SHARD, Anchor::World(position, character.model_yaw())) };
        }
    }
    unsafe { BANK.emit(ROOT_BREAK, Anchor::World(character.position(), character.model_yaw())) };
}

pub(super) fn reset() {
    ACTIVE.with(|active| *active = None);
    stop();
}
