//! Absolute freeze inflicted by source 145's dedicated reaction 0x98.
//! The held phase of MHF 817FF0E0 counts down in 30 Hz logical steps.
use crate::api::{Protection, Receipt};

// Unprotected: 817FF0E0. Protected: mhfdat, skill row 22, offsets 36..44.
use crate::independent::status_guard::ABSOLUTE_FREEZE_STEPS;

pub(crate) enum Outcome {
    Faint,
    Recover,
}

#[derive(Clone, Copy)]
pub(crate) struct Run {
    remaining: u16,
    protected: bool,
    segments: u8,
}

impl Run {
    pub(crate) fn new(receipt: Receipt, proof: &Protection) -> Option<Self> {
        if proof.confirmed != 1
            || proof.life != receipt.life
            || proof.protection_owner != receipt.life.hunter
            || proof.blocked != 0
            || proof.slot_available != 1
        {
            return None;
        }

        let resistance = usize::try_from(proof.resistance).ok()?;
        let remaining = *ABSOLUTE_FREEZE_STEPS.get(resistance)?;
        let segments = match remaining {
            0..=60 => 4,
            61..=150 => 5,
            _ => 6,
        };
        Some(Self { remaining, protected: resistance > 0, segments })
    }

    pub(crate) fn segments(&self) -> u8 { self.segments }

    pub(crate) fn step(&mut self, local_edge: bool) -> (bool, Option<Outcome>) {
        if self.remaining == 0 {
            return (false, None);
        }

        let accelerated = local_edge && self.remaining > 2;
        self.remaining -= if accelerated { 2 } else { 1 };
        if self.remaining != 0 {
            return (accelerated, None);
        }

        (accelerated, Some(if self.protected { Outcome::Recover } else { Outcome::Faint }))
    }
}
