//! Owns the Ice XL timed stage and the stamina-zero GU controller handoff.
use super::*;
use super::{zenith_ice as rules, zenith_ice_native as native};
use crate::independent::status_guard::ICE_POST_THAW_GUARD;

const STAMINA: u32 = 5088;
const WAIVERS: [u32; 2] = [10500, 10768];
const NULBERRY: u16 = 305;
const DRINK_RECEIPT: u32 = 0x2fb098;

pub(super) struct Entry {
    run: Option<rules::Run>,
    receipt: Receipt,
    frozen: Option<u16>,
    area: u8,
    input_edge: bool,
}

pub(crate) fn start(life: Life, mut receipt: Receipt, proof: &Protection) -> u32 {
    let mut run = None;
    let result = rules::hit(&mut run, life, &receipt, proof);
    if result != EFFECT_STARTED { return result; }
    if !zenith_water::ice_debit_ready() || !zenith_water::install() || !cure::native_item_receipts_ready() ||
        !cure::native_drink_debit_ready() {
        return EFFECT_NO_DRIVER;
    }
    let Some(hunter) = local(life.hunter) else { return EFFECT_REJECTED; };
    let area = hunter.area();
    receipt.event.phase = APPLIED;
    let result = SESSION.with(|s| {
        let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life && p.managed)
        else { return EFFECT_REJECTED; };
        if p.clock.absolute_freeze.is_some() || p.clock.ice_post_thaw_guard!=0 { return EFFECT_REJECTED; }
        if p.clock.zenith_ice.is_some() { return EFFECT_RETAINED; }
        p.clock.zenith_ice = Some(Entry { run, receipt, frozen: None, area, input_edge: false });
        p.active.insert(ZENITH_ICE, receipt);
        EFFECT_STARTED
    });
    if result == EFFECT_STARTED {
        native::install_cures();
        cancel_waivers(life);
        observe_stamina(life);
    }
    result
}

pub(super) fn blocks_recovery(clock: &Clock) -> bool {
    clock.zenith_ice.as_ref().is_some_and(|e| e.run.is_some())
}

fn cancel_waivers(life: Life) {
    for field in WAIVERS {
        if unsafe { read::<f32>(life.hunter, field) } > 0.0 {
            unsafe { ((life.hunter + field) as *mut f32).write(0.0) };
        }
    }
}

fn clear(life: Life, shatter: bool) -> bool {
    let had = SESSION.with(|s| {
        let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
        else { return false; };
        p.active.remove(&ZENITH_ICE);
        let entry = p.clock.zenith_ice.take();
        // Source 81E162F6 awards 999:21+28 when its emitted ice leaves
        // the frozen action. Only confirmed thaw here has that provenance.
        if shatter && entry.as_ref().is_some_and(|e| e.frozen.is_some()) {
            p.clock.ice_post_thaw_guard = ICE_POST_THAW_GUARD;
        }
        entry.is_some()
    });
    if had { native::release(life, shatter); }
    had
}

pub(crate) fn retire(life: Life) {
    clear(life, false);
}

pub(crate) fn end(quest: u32) {
    let life = SESSION.with(|s| s.players.values()
        .find(|p| p.life.quest == quest && p.clock.zenith_ice.is_some()).map(|p| p.life));
    if let Some(life) = life { retire(life); }
}

pub(crate) fn reset() { native::reset(); }

pub(super) fn sample_frame(life: Life) {
    let Some(actor) = local(life.hunter).filter(|h| unsafe { h.is_alive() }) else { return; };
    let area = actor.area();
    let expected = SESSION.with(|s| s.players.get(&life.hunter)
        .filter(|p| p.life == life)?.clock.zenith_ice.as_ref().map(|e| e.area));
    let Some(expected) = expected else { return; };
    if expected != area { retire(life); return; }
    if native::gameplay_edge(life.hunter) {
        SESSION.with(|s| if let Some(e) = s.players.get_mut(&life.hunter)
            .filter(|p| p.life == life).and_then(|p| p.clock.zenith_ice.as_mut()) {
            e.input_edge |= e.run.is_some();
        });
    }
    observe_stamina(life);
}

fn observe_stamina(life: Life) {
    if !local(life.hunter).is_some_and(|h| unsafe { h.is_alive() }) { return; }
    let stamina: f32 = unsafe { read(life.hunter, STAMINA) };
    let due = SESSION.with(|s| {
        let Some(p) = s.players.get(&life.hunter).filter(|p| p.managed && p.life == life)
        else { return false; };
        p.clock.absolute_freeze.is_none() && p.clock.zenith_ice.as_ref().is_some_and(|e|
            e.frozen.is_none() && rules::freeze_due(e.run.as_ref(), life, stamina))
    });
    if !due || native::hold(life) != EFFECT_STARTED { return; }
    let committed = SESSION.with(|s| {
        let Some(e) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
            .and_then(|p| p.clock.zenith_ice.as_mut()) else { return false; };
        rules::clear(&mut e.run, life);
        e.input_edge = false;
        e.frozen = Some(rules::FROZEN_STEPS);
        true
    });
    if !committed { native::release(life, false); }
}

pub(super) fn step(life: Life, tick: u64) {
    SESSION.with(|s| if let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life) {
        p.clock.ice_post_thaw_guard = p.clock.ice_post_thaw_guard.saturating_sub(1);
    });
    native::clear_teammate_if_committed(life);
    let Some(frozen) = SESSION.with(|s| Some(s.players.get(&life.hunter)
        .filter(|p| p.managed && p.life == life)?.clock.zenith_ice.as_ref()?.frozen))
        else { return; };
    if let Some(remaining) = frozen {
        if !native::held(life) { retire(life); return; }
        let accelerated = native::take_frozen_input(life) && remaining > 2;
        let remaining = remaining - if accelerated { 2 } else { 1 };
        if remaining == 0 { clear(life, true); return; }
        SESSION.with(|s| if let Some(e) = s.players.get_mut(&life.hunter)
            .filter(|p| p.life == life).and_then(|p| p.clock.zenith_ice.as_mut()) {
            e.frozen = Some(remaining);
        });
        native::held_step(life, accelerated);
        return;
    }
    let expired = SESSION.with(|s| s.players.get_mut(&life.hunter)
        .filter(|p| p.life == life).and_then(|p| p.clock.zenith_ice.as_mut())
        .is_some_and(|e| rules::step(&mut e.run, life, core::mem::take(&mut e.input_edge))));
    if expired { clear(life, false); return; }
    cancel_waivers(life);
    let drain = rules::passive_delta(tick as u16);
    if drain < 0.0 { zenith_water::passive_ice_debit(life, drain); }
    observe_stamina(life);
}

pub(super) fn item_candidate(h: u32, item: u32, pc: u32, amount: i32, mode: u32, flag: u32) -> Option<Receipt> {
    if !mhgu_sdk::service::on_game_thread() || item != u32::from(NULBERRY) { return None; }
    let hunter = local(h)?;
    if !unsafe { hunter.is_alive() } ||
        !native::nulberry_debit(item, unsafe { read(h, 9504) }, hunter.current_action(), pc, amount, mode, flag) {
        return None;
    }
    SESSION.with(|s| {
        let p = s.players.get(&h).filter(|p| p.managed)?;
        Some(p.clock.zenith_ice.as_ref()?.receipt)
    })
}

pub(super) fn require_consumption(h: u32, item: u32) -> bool {
    item_candidate(h, item, DRINK_RECEIPT, -1, 0, 0).is_some()
}

pub(super) fn item_used(receipt: Receipt, before: i32, after: i32, result: i32) {
    if !frostbite_native::item_consumed(before, after, result) { return; }
    let life = receipt.life;
    let current = SESSION.with(|s| s.players.get(&life.hunter).filter(|p| p.life == life)
        .and_then(|p| p.clock.zenith_ice.as_ref()).is_some_and(|entry|
            entry.receipt.event.owner == receipt.event.owner &&
            entry.receipt.event.serial == receipt.event.serial &&
            entry.receipt.event.generation == receipt.event.generation));
    if current { clear(life, true); }
}

pub(super) fn clear_teammate(life: Life) -> bool {
    let frozen = SESSION.with(|s| s.players.get(&life.hunter).filter(|p| p.life == life)
        .and_then(|p| p.clock.zenith_ice.as_ref()).is_some_and(|e| e.frozen.is_some()));
    frozen && clear(life, true)
}
