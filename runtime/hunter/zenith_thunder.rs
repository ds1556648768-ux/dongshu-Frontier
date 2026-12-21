//! Thunder XL (999:22) leads to the independent heart-collapse action 2:C2.
use super::*;
use crate::independent::status_guard::{THUNDER_DURATION, THUNDER_RESISTANCE};

pub(crate) const NULBERRY: u16 = 305;
pub(crate) struct Run {
    first: Receipt,
    remaining: u16,
}

pub(crate) enum Hit {
    Rejected,
    Started,
    CollapseCandidate,
}

pub(crate) fn hit(
    run: &mut Option<Run>,
    life: Life,
    receipt: Receipt,
    proof: &Protection,
) -> Hit {
    let valid_hit = match receipt.rule.kind {
        EFFECT_SOURCE_CONTACT => true,
        EFFECT_NATIVE_HIT => receipt.hp_before > receipt.hp_after && receipt.hp_after > 0,
        _ => false,
    };
    if receipt.rule.effect != ZENITH_THUNDER
        || !valid_hit
        || receipt.life != life
        || receipt.event.hunter != life.hunter
        || receipt.event.owner == 0
        || receipt.event.flags & GUARD != 0
        || proof.life != life
        || proof.protection_owner != life.hunter
        || proof.confirmed != 1
        || proof.blocked != 0
        || proof.slot_available != 1
    {
        return Hit::Rejected;
    }
    if let Some(active) = run.as_ref().filter(|active| active.first.life == life) {
        let first = active.first.event;
        let second = receipt.event;
        if first.owner == second.owner
            && first.generation == second.generation
            && first.serial == second.serial
        {
            return Hit::Rejected;
        }
        // The qualifying contact requests reaction 173. Keep the timer until
        // the control owner has admitted 2:C2.
        return Hit::CollapseCandidate;
    }
    if proof.resistance >= THUNDER_RESISTANCE {
        return Hit::Rejected;
    }
    *run = Some(Run { first: receipt, remaining: THUNDER_DURATION });
    Hit::Started
}

pub(crate) fn step(run: &mut Option<Run>, life: Life) -> bool {
    let Some(active) = run.as_mut().filter(|active| active.first.life == life) else {
        return false;
    };
    active.remaining -= 1;
    if active.remaining != 0 {
        return false;
    }
    *run = None;
    true
}

pub(crate) fn commit_collapse(run: &mut Option<Run>, life: Life) -> bool {
    if !run.as_ref().is_some_and(|active| active.first.life == life) {
        return false;
    }
    *run = None;
    true
}

// Called after the native Nulberry use is committed, while still primed.
pub(crate) fn used_nulberry(run: &mut Option<Run>, life: Life, item: u16) -> bool {
    item == NULBERRY && commit_collapse(run, life)
}

