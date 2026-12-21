//! Shared Thunder XL timing, confirmed hits, item receipts, and safe collapse dispatch.
use super::*;
use super::{zenith_thunder as rules, zenith_thunder_native as native, zenith_thunder_presentation as fx};

use super::zenith_thunder_rescue as rescue;

const ITEM_COMMIT: u32 = 0x2fb098;

pub(super) struct Entry {
    run: Option<rules::Run>,
    receipt: Receipt,
    area: u8,
    collapse_pending: Option<native::Party>,
    multi_active: bool,
    solo_active: bool,
}

pub(crate) fn start(life: Life, mut receipt: Receipt, proof: &Protection, parameter: u32) -> u32 {
    let Some(hunter) = local(life.hunter).filter(|h| h.is_quest() && h.in_displayed_area()
        && unsafe { h.is_alive() }) else { return EFFECT_REJECTED; };
    if !cure::native_item_receipts_ready() || !cure::native_drink_debit_ready() {
        return EFFECT_NO_DRIVER;
    }
    let area = hunter.area();
    let party = native::party(life);
    let eligible = party == native::Party::Solo || (party == native::Party::Human && rescue::available(life));
    receipt.event.phase = APPLIED;
    SESSION.with(|s| {
        let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life && p.managed)
            else { return EFFECT_REJECTED; };
        if p.clock.zenith_thunder.as_ref().is_some_and(|entry| entry.area != area) {
            p.clock.zenith_thunder = None;
            p.active.remove(&ZENITH_THUNDER);
        }
        if let Some(entry) = p.clock.zenith_thunder.as_mut() {
            if entry.collapse_pending.is_some() || entry.solo_active || entry.multi_active { return EFFECT_RETAINED; }
            return match rules::hit(&mut entry.run, life, receipt, proof) {
                rules::Hit::CollapseCandidate => {
                    if !eligible { return EFFECT_RETAINED; }
                    entry.collapse_pending = Some(party);
                    EFFECT_QUEUED
                }
                _ => EFFECT_REJECTED,
            };
        }
        if parameter != THUNDER_XL_HIT { return EFFECT_REJECTED; }
        let mut run = None;
        if !matches!(rules::hit(&mut run, life, receipt, proof), rules::Hit::Started) {
            return EFFECT_REJECTED;
        }
        p.clock.zenith_thunder = Some(Entry { run, receipt, area, collapse_pending: None, solo_active: false, multi_active: false });
        p.active.insert(ZENITH_THUNDER, receipt);
        EFFECT_STARTED
    })
}

fn clear(life: Life) {
    SESSION.with(|s| {
        if let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life) {
            p.clock.zenith_thunder = None;
            p.active.remove(&ZENITH_THUNDER);
        }
    });
    native::release_solo(life);
    rescue::clear(life);
    fx::clear(life);
}

pub(crate) fn retire(life: Life) { clear(life); rescue::retire(life); }

pub(crate) fn end(quest: u32) {
    let life = SESSION.with(|s| s.players.values()
        .find(|p| p.life.quest == quest && p.clock.zenith_thunder.is_some()).map(|p| p.life));
    if let Some(life) = life { retire(life); }
}

pub(crate) fn reset() { native::reset_solo(); rescue::reset(); fx::reset(); }

pub(super) fn protected(hunter: u32) -> bool { rescue::protected(hunter) }

pub(super) fn step(life: Life, source_frame: u16) {
    let Some(hunter) = local(life.hunter).filter(|h| h.in_displayed_area() && unsafe { h.is_alive() })
        else { clear(life); return; };
    let entry = SESSION.with(|s| {
        let p = s.players.get(&life.hunter).filter(|p| p.life == life && p.managed)?;
        let entry = p.clock.zenith_thunder.as_ref()?;
        Some((entry.area, entry.collapse_pending, entry.solo_active, entry.multi_active, p.clock.absolute_freeze.is_some()))
    });
    let Some((area, pending, solo_active, multi_active, absolute_freeze)) = entry else { return; };
    if hunter.area() != area { clear(life); return; }
    if multi_active {
        match rescue::victim_step(life, source_frame) {
            rescue::Outcome::Retain => (),
            rescue::Outcome::End => clear(life),
            rescue::Outcome::Faint => { clear(life); absolute_freeze_native::force_faint(life); }
        }
        return;
    }
    if solo_active {
        if native::party(life) != native::Party::Solo { clear(life); return; }
        match native::solo_pose(life) {
            native::SoloPose::Interrupted => clear(life),
            native::SoloPose::Falling => (),
            native::SoloPose::Held => {
                clear(life);
                absolute_freeze_native::force_faint(life);
            }
        }
        return;
    }
    let party = native::party(life);
    let still_solo = pending == Some(native::Party::Solo) && party == native::Party::Solo;
    let still_group = pending == Some(native::Party::Human) && party == native::Party::Human && rescue::available(life);
    if !absolute_freeze && ((still_solo && native::start_solo(life)) || (still_group && rescue::start(life))) {
        let started = SESSION.with(|s| {
            let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
                else { return false; };
            let Some(e) = p.clock.zenith_thunder.as_mut() else { return false; };
            if !rules::commit_collapse(&mut e.run, life) { return false; }
            e.solo_active = still_solo;
            e.multi_active = still_group;
            e.collapse_pending = None;
            p.active.remove(&ZENITH_THUNDER);
            true
        });
        if started { fx::clear(life); } else { native::release_solo(life); rescue::clear(life); }
        return;
    }
    let expired = SESSION.with(|s| s.players.get_mut(&life.hunter)
        .filter(|p| p.life == life).and_then(|p| p.clock.zenith_thunder.as_mut())
        .is_some_and(|e| {
            e.collapse_pending = if (still_solo || still_group) && !absolute_freeze && hunter.airborne() { pending } else { None };
            rules::step(&mut e.run, life)
        }));
    if expired { clear(life); } else { fx::step(life, source_frame); }
}

pub(super) fn item_candidate(h: u32, item: u32, pc: u32, amount: i32, mode: u32, flag: u32) -> Option<Receipt> {
    if !mhgu_sdk::service::on_game_thread() || item != u32::from(rules::NULBERRY) { return None; }
    let hunter = local(h)?;
    if !unsafe { hunter.is_alive() } ||
        !zenith_ice_native::nulberry_debit(item, unsafe { read(h, 9504) }, hunter.current_action(), pc, amount, mode, flag) {
        return None;
    }
    SESSION.with(|s| {
        let p = s.players.get(&h).filter(|p| p.managed)?;
        let e = p.clock.zenith_thunder.as_ref()?;
        (e.area == hunter.area() && e.run.is_some() && e.collapse_pending.is_none()).then_some(e.receipt)
    })
}

pub(super) fn require_consumption(h: u32, item: u32) -> bool {
    item_candidate(h, item, ITEM_COMMIT, -1, 0, 0).is_some()
}

pub(super) fn item_used(receipt: Receipt, before: i32, after: i32, result: i32) {
    if !frostbite_native::item_consumed(before, after, result) { return; }
    let life = receipt.life;
    let used = SESSION.with(|s| {
        let Some(e) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
            .and_then(|p| p.clock.zenith_thunder.as_mut()) else { return false; };
        let (a, b) = (e.receipt.event, receipt.event);
        a.owner == b.owner && a.generation == b.generation && a.serial == b.serial
            && e.collapse_pending.is_none() && rules::used_nulberry(&mut e.run, life, rules::NULBERRY)
    });
    if used { clear(life); }
}
