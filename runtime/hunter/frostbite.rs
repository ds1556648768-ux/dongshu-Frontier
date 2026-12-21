//! Ordinary Ice Fatalis's source-132 frostbite.
//! MHF 816F42C6 stages the hit at +0xD3A. 81743CF4 consumes any positive
//! pending dose, reloads +0xD3C, and applies 81838EE0's percentage reduction.
use crate::api::{Life, Protection, Receipt};

const DURATION: u32 = 5400;

#[derive(Clone, Copy)]
pub(crate) struct Run {
    pub receipt: Receipt,
    remaining: u16,
}

impl Run {
    pub(crate) fn new(receipt: Receipt, proof: &Protection) -> Option<Self> {
        if proof.confirmed != 1 || proof.life != receipt.life
            || proof.protection_owner != receipt.life.hunter
            || proof.blocked != 0 || proof.slot_available != 1
            || !(1..=i16::MAX as u32).contains(&proof.environment)
            || !(0..100).contains(&proof.resistance)
        {
            return None;
        }

        let remaining = DURATION * (100 - proof.resistance as u32) / 100;
        Some(Self { receipt, remaining: remaining as u16 })
    }

    pub(crate) fn active_for(&self, life: Life) -> bool {
        self.receipt.life == life && self.remaining != 0
    }

    /// Returns true on the step that expires this state.
    pub(crate) fn step(&mut self) -> bool {
        if self.remaining == 0 {
            return false;
        }
        self.remaining -= 1;
        self.remaining == 0
    }
}
