//! ABFZ owns a pending native fall or a committed grounded hold.
use super::*;
use super::{absolute_freeze::{Outcome, Run}, absolute_freeze_native as native,
    absolute_freeze_presentation as presentation};

#[derive(Clone, Copy)]
pub(super) struct Entry {
    receipt: Receipt,
    run: Run,
    pending_landing: bool,
}

static REKINDLED_QUEST: Shared<u32> = Shared::new(0);

pub(crate) fn stock_protection(life: Life) -> Protection {
    Protection { life, confirmed: 1, slot_available: 1, protection_owner: life.hunter,
        ..Protection::default() }
}

pub(crate) fn start(life: Life, mut receipt: Receipt, proof: &Protection) -> u32 {
    if SESSION.with(|s| s.players.get(&life.hunter)
        .is_some_and(|p| p.life == life && p.clock.zenith_ice.is_some())) {
        return EFFECT_REJECTED;
    }
    let Some(run) = Run::new(receipt, proof) else { return EFFECT_REJECTED };
    let opened = native::start(life);
    let pending_landing = opened == EFFECT_QUEUED;
    if !pending_landing && opened != EFFECT_STARTED { return opened; }
    if !pending_landing && !native::held(life) {
        native::release(life);
        return EFFECT_REJECTED;
    }
    if !pending_landing { receipt.event.phase = APPLIED; }
    let committed = SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&life.hunter)
            .filter(|p| p.managed && p.life == life) else { return false };
        player.clock.absolute_freeze = Some(Entry { receipt, run, pending_landing });
        if !pending_landing { player.active.insert(ABSOLUTE_FREEZE, receipt); }
        true
    });
    if !committed {
        native::release(life);
        return EFFECT_REJECTED;
    }
    presentation::enter(life, run.segments(), !pending_landing);
    opened
}

fn entry(life: Life) -> Option<Entry> {
    SESSION.with(|session| session.players.get(&life.hunter)
        .filter(|p| p.managed && p.life == life)?.clock.absolute_freeze)
}

fn detach(life: Life) -> Option<Entry> {
    SESSION.with(|session| {
        let player = session.players.get_mut(&life.hunter).filter(|p| p.life == life)?;
        player.active.remove(&ABSOLUTE_FREEZE);
        player.clock.absolute_freeze.take()
    })
}

pub(crate) fn retire(life: Life) {
    detach(life);
    native::release(life);
    presentation::release(life, false);
}

pub(crate) fn reset() {
    native::reset();
    presentation::reset();
}

pub(crate) fn end(quest: u32) {
    let life = SESSION.with(|session| session.players.values()
        .find(|p| p.life.quest == quest && p.clock.absolute_freeze.is_some()).map(|p| p.life));
    if let Some(life) = life { retire(life); }
}

pub(super) fn poll_landing(life: Life) -> bool {
    if !entry(life).is_some_and(|e| e.pending_landing) { return false; }
    match native::poll_landing(life) {
        EFFECT_QUEUED => {
            presentation::held_step(life, false);
            return false;
        }
        EFFECT_STARTED if native::held(life) => (),
        _ => { retire(life); return false; }
    }
    let promoted = SESSION.with(|session| {
        let player = session.players.get_mut(&life.hunter).filter(|p| p.managed && p.life == life)?;
        let e = player.clock.absolute_freeze.as_mut().filter(|e| e.pending_landing)?;
        e.pending_landing = false;
        e.receipt.event.phase = APPLIED;
        player.active.insert(ABSOLUTE_FREEZE, e.receipt);
        Some(())
    });
    if promoted.is_some() {
        presentation::land(life);
        true
    } else {
        retire(life);
        false
    }
}

pub(super) fn step(life: Life) {
    if !entry(life).is_some_and(|e| !e.pending_landing) { return; }
    if !native::held(life) { retire(life); return; }
    let input_edge = native::take_input_edge(life);
    let stepped = SESSION.with(|session| {
        let e = session.players.get_mut(&life.hunter).filter(|p| p.life == life)?
            .clock.absolute_freeze.as_mut()?;
        Some(e.run.step(input_edge))
    });
    let Some((mash, outcome)) = stepped else { return; };
    let Some(outcome) = outcome else { presentation::held_step(life, mash); return; };
    let Some(entry) = detach(life) else { return; };
    presentation::release(life, native::held(life));
    let released = native::release(life);
    if released && matches!(outcome, Outcome::Faint) && !rekindle(&entry.receipt) {
        native::force_faint(life);
    }
}

fn health(life: Life) -> Option<(i16, i16)> {
    if !health_ready(life.hunter) || !SESSION.with(|s|
        s.players.get(&life.hunter).is_some_and(|p| p.managed && p.life == life)) {
        return None;
    }
    let hp = unsafe { read::<i16>(life.hunter, 5078) };
    let cap = unsafe { read::<i16>(life.hunter, 5080) };
    (hp > 0 && hp <= cap).then_some((hp, cap))
}

fn rekindle(receipt: &Receipt) -> bool {
    let life = receipt.life;
    if REKINDLED_QUEST.with(|used| *used == life.quest) || health(life).is_none() {
        return false;
    }
    let Some(provider) = absolute_freeze_rekindle() else { return false; };
    if !(provider.claim)(receipt) { return false; }
    REKINDLED_QUEST.with(|used| *used = life.quest);
    let Some((before, cap)) = health(life) else { return false; };
    let address = forge::mem::text_addr() + 0x2a451c;
    // Mode 1 performs an actual bounded HP commit, outside normal mode-0 recovery.
    let heal: unsafe extern "C" fn(u32, i32, u32) -> u32 =
        unsafe { core::mem::transmute(address as usize) };
    unsafe { heal(life.hunter, i32::from(cap) - i32::from(before), 1) };
    health(life).is_some_and(|(hp, cap)| hp == cap)
}
