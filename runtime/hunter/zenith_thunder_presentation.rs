//! Original Thunder XL joint spark 3016:1 and common cue 81.
use crate::api::Life;
use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use mhgu_sdk::{archive, hunter::Hunter, particle::{self, Anchor, Bank}, sound, sync::Shared};

static FX: Bank = Bank::new(cr"effect\fz_zthr\particles", include_bytes!("assets/zenith_thunder_fx.routes.bin"));
static SOUND: sound::Bank = sound::Bank::new(cr"sound\se\fz_zthr\thunder");
static BANK: archive::Route = archive::Route {
    namespace: c"fz_zthr", archive: cr"arc\dongshu\zenith_thunder_fx", dependency: None,
};
static READY: AtomicBool = AtomicBool::new(false);
static UNITS: Shared<BTreeMap<u32, Life>> = Shared::new(BTreeMap::new());

extern "C" fn released(unit: u32) {
    UNITS.with(|live| { live.remove(&unit); });
}

pub(super) fn step(life: Life, frame: u16) {
    if frame % 10 != 0 { return; }
    let Some(hunter) = (unsafe { Hunter::local() }).filter(|h|
        h.actor_address() == life.hunter && h.in_displayed_area() && unsafe { h.is_alive() })
        else { return; };
    if !READY.load(Relaxed) {
        if !archive::bind(BANK) || !particle::observe_release(released) { return; }
        unsafe { FX.preload(); SOUND.preload(); }
        READY.store(true, Relaxed);
    }
    if frame % 20 == 0 { SOUND.play_hunter(hunter, 81); }
    if let Some(parent) = hunter.character().particle_parent() {
        unsafe { FX.emit_tracked(0, Anchor::Joint { parent, joint: 0, offset: None },
            |unit| UNITS.with(|units| { units.insert(unit, life); })); }
    }
}

pub(super) fn clear(life: Life) {
    let units: alloc::vec::Vec<_> = UNITS.with(|live| live.extract_if(.., |_, owner| *owner == life)
        .map(|(unit, _)| unit).collect());
    for unit in units { unsafe { particle::stop_unit(unit); } }
}

pub(super) fn reset() {
    let units = UNITS.with(core::mem::take);
    for (unit, _) in units { unsafe { particle::stop_unit(unit); } }
}
