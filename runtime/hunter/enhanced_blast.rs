//! Hunter-side policy for the Musou Bogabadorumu blastblight.
//! Parameters come from the original mhfsdt family 172, settings row 0.

use crate::api::{Life, Protection, Receipt};
use crate::{hunter_clock, read};

use crate::independent::status_guard::{
    BLAST_CONTACT_DAMAGE, BLAST_DURATION, BLAST_EVASION_BUDGET, BLAST_NATURAL_DAMAGE,
};

// Original mhfdat action rows deduct two per roll and one per step.
const ROLL_REMOVAL: u8 = 2;
const STEP_REMOVAL: u8 = 1;

// GU's original blast switch at 0x2ef4b0 uses the resolved reaction.
pub(crate) fn reaction_detonates(reaction: u32) -> bool {
    matches!(reaction, 2 | 3 | 10 | 13 | 30 | 31 | 49 | 74)
}

// The native 0x2a645c consumer is reached once per executed evasion.
// Modes 0 and 1 are the roll and step paths with matching MHF actions.
pub(crate) fn evasion_input(kind: u32) -> Option<Input> {
    match kind {
        0 => Some(Input::Roll),
        1 => Some(Input::Step),
        _ => None,
    }
}

pub(crate) fn stock_protection(life: Life) -> Option<Protection> {
    if !hunter_clock::health_ready(life.hunter) {
        return None;
    }
    let site = forge::mem::text_addr() + 0x2864c4;
    if unsafe { (site as *const [u32; 2]).read() } != [0xe30123c4, 0xe7900002]
        || unsafe { read::<u32>(life.hunter, 5060) } == 0
    {
        return None;
    }
    let has_skill: unsafe extern "C" fn(u32, u32) -> bool =
        unsafe { core::mem::transmute(site as usize) };
    let blocked = [25, 26, 264, 324].into_iter().any(|skill| unsafe {
        has_skill(life.hunter, skill)
    });
    let stock_active = unsafe { read::<i16>(life.hunter, 10464) } > 0;
    Some(Protection {
        life,
        protection_owner: life.hunter,
        confirmed: 1,
        blocked: u32::from(blocked),
        slot_available: u32::from(!stock_active),
        ..Protection::default()
    })
}

// GU itemData.itm #74. The selector uses action (1, 16), whose handler
// calls the inventory vtable at 0x2d38c0, then creates the deodorizing effect.
const DEODORANT: u32 = 74;
const THROW_ACTION: (u16, u16) = (1, 16);
const THROW_DEBIT_RETURN: u32 = 0x2d38c4;

pub(crate) fn deodorant_debit(
    item: u32, selected: u16, action: (u16, u16), return_pc: u32,
    amount: i32, mode: u32, flag: u32,
) -> bool {
    item == DEODORANT && u32::from(selected) == item && action == THROW_ACTION &&
        return_pc == THROW_DEBIT_RETURN && amount == -1 && mode == 0 && flag == 0
}

pub(crate) fn deodorant_consumed(before: i32, after: i32, result: i32) -> bool {
    before > 0 && after == before - 1 && result == if before == 1 { 4 } else { 1 }
}

#[derive(Clone, Copy)]
pub(super) struct Run {
    pub receipt: Receipt,
    remaining: u16,
    evasion_left: u8,
}

pub(crate) enum Input {
    ClockStep,
    ConfirmedKnockback,
    Roll,
    Step,
    ConsumedDeodorant,
}

pub(super) enum Outcome {
    Active,
    Cleared,
    Detonate { receipt: Receipt, damage: u16 },
}

impl Run {
    pub(super) fn new(receipt: Receipt) -> Self {
        Self {
            receipt,
            remaining: BLAST_DURATION,
            evasion_left: BLAST_EVASION_BUDGET,
        }
    }

    pub(super) fn elapsed(&self) -> u32 {
        u32::from(BLAST_DURATION - self.remaining)
    }

    pub(super) fn refresh(&mut self) {
        self.evasion_left = BLAST_EVASION_BUDGET;
    }

    // The host supplies each settled action once, on the same hunter life.
    // Taking the run on cure or detonation prevents any second settlement.
    pub(super) fn settle(active: &mut Option<Self>, life: Life, input: Input) -> Option<Outcome> {
        let run = active.as_mut().filter(|run| run.receipt.life == life)?;
        let outcome = match input {
            Input::ClockStep => {
                run.remaining -= 1;
                if run.remaining != 0 {
                    return Some(Outcome::Active);
                }
                Outcome::Detonate { receipt: run.receipt, damage: BLAST_NATURAL_DAMAGE }
            }
            Input::ConfirmedKnockback => {
                // The application hit has not yet consumed a clock step.
                if run.remaining == BLAST_DURATION {
                    return Some(Outcome::Active);
                }
                Outcome::Detonate { receipt: run.receipt, damage: BLAST_CONTACT_DAMAGE }
            }
            Input::Roll | Input::Step => {
                let removal = match input {
                    Input::Roll => ROLL_REMOVAL,
                    _ => STEP_REMOVAL,
                };
                run.evasion_left = run.evasion_left.saturating_sub(removal);
                if run.evasion_left != 0 {
                    return Some(Outcome::Active);
                }
                Outcome::Cleared
            }
            Input::ConsumedDeodorant => Outcome::Cleared,
        };
        *active = None;
        Some(outcome)
    }
}
