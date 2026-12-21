//! Shared magnetic mark, independent source pulses, and collision-safe motion.
use super::*;
use super::magnetism::{self, Run};
use super::magnetism_presentation::{self as fx, Style};
use mhgu_sdk::monster::context::MonsterContext;
use core::sync::atomic::{AtomicPtr, Ordering};

pub(super) struct Entry {
    area: u8,
    run: Run,
    mark_style: Style,
    pulse_style: Style,
    field_visible: bool,
}

pub(crate) fn stock_protection(life: Life) -> Protection {
    Protection { life, confirmed: 1, slot_available: 1, protection_owner: life.hunter,
        ..Protection::default() }
}

fn live_source(life: Life, owner: u32) -> Option<(u8, [f32; 3])> {
    let hunter = local(life.hunter).filter(|h| unsafe { h.is_alive() })?;
    // Same sparse roster and slot order as SDK entity::roster::slot_of.
    // Prove membership before reading an owner pointer from the caller.
    let roster = unsafe { read::<u32>(forge::mem::text_addr(), 0x1851fe0) };
    if roster == 0 || !(0..mhgu_sdk::scene::MONSTER_CAPACITY as u32)
        .any(|slot| unsafe { read::<u32>(roster, 28 + 4 * slot) } == owner) {
        return None;
    }
    let source = unsafe { MonsterContext::from_raw(owner) }?;
    let area = hunter.area();
    (source.character().area() == area && source.health().0 > 0).then(|| (area, source.character().position()))
}

#[derive(Clone, Copy)]
pub(super) struct Source {
    area: u8,
    spec: MagneticSource,
}

extern "C" fn register_source(spec: &MagneticSource) -> bool {
    if !mhgu_sdk::service::on_game_thread() || spec.owner == 0
        || !matches!(spec.source_family, 99 | 108 | 123)
        || (spec.source_family != 99 && spec.field_phase.is_some()) {
        return false;
    }
    if spec.field_phase.is_some() && ITEM_SELECTOR.load(Ordering::Acquire).is_null() {
        return false;
    }
    let Some((area, _)) = live_source(spec.life, spec.owner) else { return false; };
    SESSION.with(|s| {
        let Some(player) = s.players.get_mut(&spec.life.hunter)
            .filter(|p| p.managed && p.life == spec.life) else { return false; };
        player.clock.magnetic_sources.insert(spec.owner, Source { area, spec: *spec });
        true
    })
}

fn style(source: Option<&Source>, area: u8) -> Style {
    match source.filter(|s| s.area == area).map(|s| s.spec.source_family) {
        Some(99) => Style::Rukodiora,
        Some(123) => Style::Gougarf,
        // Source 1006/1009 common routes apply outside the Gougarf branch.
        _ => Style::Levidiora,
    }
}

pub(crate) fn start(mut receipt: Receipt, proof: &Protection, selector: u32) -> u32 {
    let life = receipt.life;
    let Ok(selector) = u16::try_from(selector) else { return EFFECT_REJECTED; };
    let Some((area, _)) = live_source(life, receipt.event.owner) else { return EFFECT_REJECTED; };
    if !cure::magnet_medicine_ready() { return EFFECT_NO_DRIVER; }
    let result = SESSION.with(|s| {
        let Some(player) = s.players.get_mut(&life.hunter).filter(|p| p.life == life && p.managed)
            else { return Err(EFFECT_REJECTED); };
        let mark_style = style(player.clock.magnetic_sources.get(&receipt.event.owner), area);
        let mut entry = player.clock.magnetism.take().filter(|e| e.area == area)
            .unwrap_or(Entry { area, run: Run::new(life), mark_style, pulse_style: mark_style, field_visible: false });
        let refreshed = entry.run.marked();
        let result = entry.run.mark(selector, proof);
        if result != EFFECT_STARTED {
            player.clock.magnetism = entry.run.active().then_some(entry);
            return Err(result);
        }
        receipt.event.phase = APPLIED;
        entry.mark_style = mark_style;
        player.clock.magnetism = Some(entry);
        player.active.insert(MAGNETISM, receipt);
        Ok((mark_style, refreshed))
    });
    match result {
        Ok((mark_style, refreshed)) => {
            fx::mark(life, mark_style, !refreshed);
            if refreshed { EFFECT_REFRESHED } else { EFFECT_STARTED }
        }
        Err(result) => result,
    }
}

extern "C" fn pulse(event: &MagneticPulse) -> u32 {
    register_pulse(event, None)
}

extern "C" fn pulse_3d(event: &MagneticPulse3d) -> u32 {
    register_pulse(&event.contact, Some(event.source_plane_y))
}

fn register_pulse(event: &MagneticPulse, plane_y: Option<f32>) -> u32 {
    let life = event.life;
    if !mhgu_sdk::service::on_game_thread() || event.owner == 0 || event.sequence == 0 ||
        event.flags & !MAGNETIC_REPEL_BONUS != 0 {
        return EFFECT_REJECTED;
    }
    if !SESSION.with(|s| s.players.get(&life.hunter).is_some_and(|p| p.managed && p.life == life)) {
        return EFFECT_REJECTED;
    }
    let Some((area, _)) = live_source(life, event.owner) else { return EFFECT_REJECTED; };
    let contact = StatusApplication { life, owner: event.owner, sequence: event.sequence,
        effect: MAGNETISM, parameter: u32::from(event.selector) };
    let Some(proof) = independent::fx::shared_protection(&contact) else { return EFFECT_NO_DRIVER; };
    SESSION.with(|s| {
        let Some(player) = s.players.get_mut(&life.hunter).filter(|p| p.managed && p.life == life)
            else { return EFFECT_REJECTED; };
        let key = (event.owner, MAGNETISM, MAGNETIC_PULSE_MAGIC);
        if player.effect_seen.get(&key).is_some_and(|&n| n >= event.sequence) {
            return EFFECT_REJECTED;
        }
        let pulse_style = style(player.clock.magnetic_sources.get(&event.owner), area);
        let mut entry = player.clock.magnetism.take().filter(|e| e.area == area)
            .unwrap_or(Entry { area, run: Run::new(life), mark_style: pulse_style, pulse_style, field_visible: false });
        player.effect_seen.insert(key, event.sequence);
        let result = entry.run.pulse(event.selector, event.anchor, plane_y,
            event.flags == MAGNETIC_REPEL_BONUS, &proof);
        if result == EFFECT_STARTED {
            entry.pulse_style = pulse_style;
            if !entry.run.marked() { player.active.remove(&MAGNETISM); }
        }
        player.clock.magnetism = entry.run.active().then_some(entry);
        result
    })
}

pub(crate) fn remove(life: Life) -> bool {
    let removed = SESSION.with(|s| {
        let Some(player) = s.players.get_mut(&life.hunter).filter(|p| p.life == life && p.managed)
            else { return false; };
        let Some(entry) = player.clock.magnetism.as_mut() else { return false; };
        if !entry.run.clear_mark() { return false; }
        player.active.remove(&MAGNETISM);
        if !entry.run.active() { player.clock.magnetism = None; }
        true
    });
    if removed { fx::clear_field(life); fx::clear(life); }
    removed
}

pub(super) fn step(life: Life, source_frame: u16) {
    magnetism_type19::step(life, source_frame);
    let Some(hunter) = local(life.hunter).filter(|h| unsafe { h.is_alive() }) else { return; };
    let position = hunter.character().position();
    let dispatched = SESSION.with(|s| {
        let player = s.players.get_mut(&life.hunter).filter(|p| p.life == life && p.managed)?;
        let entry = player.clock.magnetism.as_mut()?;
        if entry.area != hunter.area() {
            player.active.remove(&MAGNETISM);
            player.clock.magnetism = None;
            return Some(None);
        }
        let step = entry.run.step(position);
        let styles = (entry.mark_style, entry.pulse_style);
        let marked = entry.run.marked();
        let previous_field = entry.field_visible;
        if step.mark_expired { player.active.remove(&MAGNETISM); }
        if !entry.run.active() { player.clock.magnetism = None; }
        Some(Some((step, styles, marked, previous_field)))
    });
    let Some(dispatched) = dispatched else {
        fx::field_overlay(life, source_frame, false, false);
        return;
    };
    let Some((step, (mark_style, pulse_style), marked, previous_field)) = dispatched else {
        fx::reset();
        return;
    };
    if step.mark_expired { fx::clear(life); }
    let source = marked.then(|| field_source(life, position)).flatten();
    let field = source.is_some();
    if field != previous_field {
        if !field { fx::clear_field(life); }
        SESSION.with(|s| {
            if let Some(entry) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
                .and_then(|p| p.clock.magnetism.as_mut()) {
                entry.field_visible = field;
            }
        });
    }
    let pulse = step.pulse.map(|p| fx::Pulse { anchor: p.anchor, pull: p.pull, speed: p.speed });
    fx::field_overlay(life, source_frame, marked, field);
    fx::step(life, mark_style, source_frame, marked, None, field);
    if pulse.is_some() { fx::step(life, pulse_style, source_frame, false, pulse, false); }
    if let Some([x, y, z]) = step.delta {
        if y == 0.0 {
            magnetism_native::move_step(life, [x, z]);
        } else {
            magnetism_native::move_step_3d(life, [x, y, z]);
        }
    } else if pulse.is_none() && let Some(center) = source {
        let [x, _, z] = position;
        if let Some(delta) = magnetism::field_delta([x, z], center) {
            magnetism_native::move_step(life, delta);
        }
    }
}

fn field_source(life: Life, [x, _, z]: [f32; 3]) -> Option<[f32; 2]> {
    let sources = SESSION.with(|s| {
        let Some(p) = s.players.get(&life.hunter).filter(|p| p.life == life && p.managed)
            else { return alloc::vec::Vec::new(); };
        p.clock.magnetic_sources.values().copied().filter(|source| source.spec.field_phase.is_some())
            .collect::<alloc::vec::Vec<_>>()
    });
    sources.iter().find_map(|source| {
        let (area, [ox, _, oz]) = live_source(life, source.spec.owner)?;
        if source.area != area { return None; }
        let [dx, dz] = [ox - x, oz - z];
        let squared = dx * dx + dz * dz;
        (squared.is_finite() && squared > magnetism::FIELD_RADIUS * magnetism::FIELD_RADIUS
            && source.spec.field_phase.is_some_and(|phase| phase(source.spec.owner)))
            .then_some([ox, oz])
    })
}

static ITEM_SELECTOR: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(core::ptr::null_mut());

unsafe extern "C" fn select_item(hunter: u32, group: *mut u16, slot: *mut u16, out: u32,
    extra: u32, item: u32, timing: u32, motion: u32) -> bool {
    let marked = SESSION.with(|s| {
        let p = s.players.get(&hunter).filter(|p| p.managed)?;
        p.clock.magnetism.as_ref().filter(|entry| entry.run.marked())
            .map(|entry| (p.life, entry.area))
    });
    if let Some((life, area)) = marked && let Some(local) = local(hunter)
        && local.area() == area && unsafe { local.is_alive() }
        && field_source(life, local.character().position()).is_some() {
        // The GU selector uses 255/255 and false for a forbidden item action.
        // This happens before inventory and before the native item animation.
        unsafe { group.write(255); slot.write(255); }
        return false;
    }
    let selector: unsafe extern "C" fn(u32, *mut u16, *mut u16, u32, u32, u32, u32, u32) -> bool =
        unsafe { core::mem::transmute(ITEM_SELECTOR.load(Ordering::Acquire)) };
    unsafe { selector(hunter, group, slot, out, extra, item, timing, motion) }
}

fn install_item_selector() {
    let site = forge::mem::text_addr() + 0x2f80f8;
    if unsafe { (site as *const [u32; 2]).read() } != [0xe92d47f0, 0xe24dd008] { return; }
    let mut original = core::ptr::null();
    let hook = unsafe { forge::sys::hook::forge_hook_create(site as _, select_item as _, &mut original) };
    if !hook.original.is_null() && !original.is_null() {
        ITEM_SELECTOR.store(original.cast_mut(), Ordering::Release);
    }
}

pub(crate) fn retire(life: Life) {
    let still_owned = SESSION.with(|s| s.players.get(&life.hunter).is_some_and(|p| p.life == life));
    if still_owned { reset(); }
}

pub(crate) fn retire_source(owner: u32) {
    SESSION.with(|s| for p in s.players.values_mut() { p.clock.magnetic_sources.remove(&owner); });
}

pub(crate) fn reset() {
    fx::reset();
    magnetism_type19::reset();
}

static BUS_3D: MagneticPulse3dApi = MagneticPulse3dApi { pulse: pulse_3d, source: register_source };
static BUS: MagneticPulseApi = MagneticPulseApi { pulse };
pub(super) fn install() {
    magnetism_type19::install();
    install_item_selector();
    if !unsafe { mhgu_sdk::service::publish(MAGNETIC_PULSE_NAME, MAGNETIC_PULSE_MAGIC, &BUS) } {
        forge::log::prelude::error!("FMP1 conflict");
    }
    if !unsafe { mhgu_sdk::service::publish(MAGNETIC_PULSE_3D_NAME, MAGNETIC_PULSE_3D_MAGIC, &BUS_3D) } {
        forge::log::prelude::error!("FMP2 conflict");
    }
}
