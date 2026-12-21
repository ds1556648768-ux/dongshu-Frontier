//! Original magnetic marks, field sparks, oriented pulse particles and cue 97.
#[path = "magnetism_overlay.rs"]
mod overlay;

use crate::api::Life;
use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{
    archive, geometry::Bearing, hunter::Hunter, particle::{self, Anchor, Bank}, sound, sync::Shared,
};

static RUKO: Bank = Bank::new(cr"effect\fz_magn_r\particles", include_bytes!("assets/magnetism_rukodiora.routes.bin"));
static LEVI: Bank = Bank::new(cr"effect\fz_magn_l\particles", include_bytes!("assets/magnetism_leviore.routes.bin"));
static GOU: Bank = Bank::new(cr"effect\fz_magn_g\particles", include_bytes!("assets/magnetism_gougarf.routes.bin"));
static IMPULSE: Bank = Bank::new(cr"effect\fz_magn_p\particles", include_bytes!("assets/magnetism_type19.routes.bin"));
static SOUND: sound::Bank = sound::Bank::new(cr"sound\se\fz_magn_s\mark");

const ARCHIVES: [archive::Route; 5] = [
    archive::Route { namespace: c"fz_magn_r", archive: cr"arc\dongshu\magnetism_rukodiora", dependency: None },
    archive::Route { namespace: c"fz_magn_l", archive: cr"arc\dongshu\magnetism_leviore", dependency: None },
    archive::Route { namespace: c"fz_magn_g", archive: cr"arc\dongshu\magnetism_gougarf", dependency: None },
    archive::Route { namespace: c"fz_magn_p", archive: cr"arc\dongshu\magnetism_type19", dependency: None },
    archive::Route { namespace: c"fz_magn_s", archive: cr"arc\dongshu\magnetism_sound", dependency: None },
];
static READY: AtomicBool = AtomicBool::new(false);
static OWNER: Shared<Option<Life>> = Shared::new(None);
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Mark,
    Field,
    Pulse,
}

static UNITS: Shared<BTreeMap<u32, Unit>> = Shared::new(BTreeMap::new());

// The source particle chooses any of the hunter's 21 numbered nodes.
// Source 0/1 are reference roots; 2–20 use the existing hunter retarget map.
const JOINTS: [u16; 21] = [0, 0, 0, 14, 15, 16, 17, 18, 19, 1, 2, 5, 6, 7, 8, 9, 10, 11, 12, 3, 4];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Rukodiora,
    Levidiora,
    Gougarf,
}

#[derive(Clone, Copy)]
pub(crate) struct Pulse {
    pub anchor: [f32; 2],
    pub pull: bool,
    pub speed: f32,
}

fn hunter(life: Life) -> Option<Hunter<'static>> {
    unsafe { Hunter::local() }
        .filter(|hunter| hunter.actor_address() == life.hunter && hunter.is_quest() && unsafe { hunter.is_alive() })
}

extern "C" fn released(unit: u32) {
    UNITS.with(|units| units.remove(&unit));
    super::magnetism_type19::released(unit);
}

fn bind() -> bool {
    if !READY.load(Relaxed) {
        if !ARCHIVES.into_iter().all(archive::bind) || !particle::observe_release(released) {
            return false;
        }
        unsafe {
            RUKO.preload();
            LEVI.preload();
            GOU.preload();
            IMPULSE.preload();
            SOUND.preload();
        }
        READY.store(true, Relaxed);
    }
    true
}

fn claim(life: Life) {
    if OWNER.with(|owner| owner.replace(life) != Some(life)) {
        overlay::clear();
        stop(|_| true);
    }
}

fn emit(bank: &Bank, route: usize, anchor: Anchor, kind: Unit) {
    unsafe {
        bank.emit_tracked(route, anchor, |unit| {
            UNITS.with(|units| units.insert(unit, kind));
        });
    }
}

pub(crate) fn mark(life: Life, style: Style, fresh: bool) {
    if !fresh { return; }
    let Some(hunter) = hunter(life) else { return };
    if !bind() { return; }
    claim(life);
    let body = hunter.character();
    SOUND.play_hunter(hunter, 97);
    let Some(parent) = body.particle_parent() else { return };
    let (bank, route) = match style {
        Style::Rukodiora => (&RUKO, 1),  // 1006:14
        Style::Levidiora => (&LEVI, 0),  // 1006:14
        Style::Gougarf => (&GOU, 0),     // 1080:10
    };
    emit(bank, route, Anchor::Joint { parent, joint: 0, offset: None }, Unit::Mark);
}

pub(crate) fn step(life: Life, style: Style, source_frame: u16, marked: bool, pulse: Option<Pulse>, field: bool) {
    let sparks = marked && if field { source_frame % 10 == 0 } else { source_frame % 30 == 0 };
    let pulse = pulse.filter(|p| p.speed > 0.0 && source_frame % 4 == 0);
    if !sparks && pulse.is_none() { return; }
    let Some(hunter) = hunter(life) else { return };
    if !bind() { return; }
    claim(life);
    let body = hunter.character();

    if sparks {
        let (bank, route) = if field {
            (&RUKO, 0) // 342:6 belongs to the same-area Rukodiora field.
        } else {
            match style {
                Style::Rukodiora => (&RUKO, 2), // 1006:15
                Style::Levidiora => (&LEVI, 1), // 1006:15
                Style::Gougarf => (&GOU, 0),    // 1080:10
            }
        };
        let pick = unsafe { particle::random_u32() } as usize % JOINTS.len();
        if let Some(position) = body.joint_position(JOINTS[pick]) {
            emit(bank, route, Anchor::World(position, 0), if field { Unit::Field } else { Unit::Mark });
        }
    }

    if let Some(pulse) = pulse {
        if let Some(position) = body.joint_position(0) {
            // Both signs call the original procedural effect 19. The pull
            // branch also emits the directional asset toward the source.
            super::magnetism_type19::emit(life, source_frame, position, body.model_yaw(), pulse.speed, &IMPULSE);
            if pulse.pull {
                let (bank, route) = match style {
                    Style::Rukodiora => (&RUKO, 3), // 1009:3
                    Style::Levidiora => (&LEVI, 2), // 1009:3
                    Style::Gougarf => (&GOU, 1),    // 1081:14
                };
                let [x, _, z] = position;
                let yaw = Bearing::between_xz((x, z), (pulse.anchor[0], pulse.anchor[1])).yaw.units();
                emit(bank, route, Anchor::RotatedWorld(position, [0, yaw, 0]), Unit::Pulse);
            }
        }
    }
}

fn stop(accept: impl Fn(Unit) -> bool) {
    let units: BTreeMap<_, _> =
        UNITS.with(|list| list.extract_if(.., |_, kind| accept(*kind)).collect());
    for (unit, _) in units {
        unsafe { particle::stop_unit(unit) };
    }
}

pub(crate) fn field_overlay(life: Life, frame: u16, marked: bool, in_field: bool) {
    if marked {
        claim(life);
    }
    if OWNER.with(|owner| *owner == Some(life)) {
        overlay::step(frame, marked, in_field);
    }
}

pub(crate) fn clear_field(life: Life) {
    if OWNER.with(|owner| *owner == Some(life)) {
        stop(|kind| kind == Unit::Field);
    }
}

pub(crate) fn clear(life: Life) {
    if OWNER.with(|owner| *owner == Some(life)) {
        overlay::clear();
        stop(|kind| kind != Unit::Pulse);
    }
}

pub(crate) fn reset() {
    OWNER.with(|owner| *owner = None);
    overlay::clear();
    stop(|_| true);
}
