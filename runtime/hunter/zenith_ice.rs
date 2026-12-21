//! Ice XL's timed stage and handoff to the distinct stamina-zero freeze.
use super::*;

use crate::independent::status_guard::{ICE_DRAIN_GU, ICE_DRAIN_PERIOD, ICE_DURATION, ICE_RESISTANCE};

pub(crate) const FROZEN_STEPS: u16 = 300;
const INPUT_REDUCTION: u16 = 60;

pub(crate) struct Run {
    life: Life,
    remaining: u16,
}

pub(crate) fn hit(
    run: &mut Option<Run>,
    life: Life,
    receipt: &Receipt,
    proof: &Protection,
) -> u32 {
    let qualified = receipt.life == life && receipt.event.hunter == life.hunter
        && receipt.event.owner != 0 && receipt.event.flags & GUARD == 0
        && proof.life == life && proof.protection_owner == life.hunter
        && proof.confirmed == 1 && proof.blocked == 0 && proof.slot_available == 1
        && proof.resistance < ICE_RESISTANCE
        && match receipt.rule.kind {
            EFFECT_NATIVE_HIT => receipt.hp_before > receipt.hp_after && receipt.hp_after > 0,
            EFFECT_SOURCE_CONTACT => true,
            _ => false,
        };
    if receipt.rule.effect != ZENITH_ICE || !qualified {
        return EFFECT_REJECTED;
    }
    if run.as_ref().is_some_and(|active| active.life == life) {
        return EFFECT_RETAINED;
    }
    *run = Some(Run { life, remaining: ICE_DURATION });
    EFFECT_STARTED
}

pub(crate) fn step(run: &mut Option<Run>, life: Life, local_edge: bool) -> bool {
    let Some(active) = run.as_mut().filter(|active| active.life == life) else {
        return false;
    };
    active.remaining = active.remaining.saturating_sub(1);
    if local_edge {
        active.remaining = active.remaining.saturating_sub(INPUT_REDUCTION);
    }
    if active.remaining > 0 {
        return false;
    }
    *run = None;
    true
}

// MHF 816AF584 applies the SDT 999:21 subtraction on odd global steps.
// The GU current-stamina scale is twice the original stamina scale.
pub(crate) fn passive_delta(source_frame: u16) -> f32 {
    if source_frame % ICE_DRAIN_PERIOD != 0 { -ICE_DRAIN_GU } else { 0.0 }
}

// MHF 81818AAC samples the whole-unit part of the Q12 current stamina.
// Clear the timed run only on confirmed admission to the distinct freeze pose.
pub(crate) fn freeze_due(run: Option<&Run>, life: Life, stamina: f32) -> bool {
    (0.0..2.0).contains(&stamina) && run.is_some_and(|active| active.life == life)
}

pub(crate) fn clear(run: &mut Option<Run>, life: Life) -> bool {
    if !run.as_ref().is_some_and(|active| active.life == life) {
        return false;
    }
    *run = None;
    true
}
