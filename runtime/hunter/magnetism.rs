//! Original MHF magnetic mark and confirmed hit-payload pulse mechanics.
use crate::api::{Life, Protection, EFFECT_REJECTED, EFFECT_STARTED};
use mhgu_sdk::geometry::Bearing;

const MARK_DURATION: u16 = 1800;
const MAX_SPEED: f32 = 60.0;
const DECAY: f32 = 0.8;

pub(crate) struct Step {
    pub delta: Option<[f32; 3]>,
    pub pulse: Option<Pulse>,
    pub mark_expired: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Pulse {
    pub anchor: [f32; 2],
    pub pull: bool,
    pub speed: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct Run {
    life: Life,
    mark: u16,
    impulse: i8,
    speed: f32,
    anchor: [f32; 2],
    plane_y: Option<f32>,
}

impl Run {
    pub(crate) fn new(life: Life) -> Self {
        Self { life, mark: 0, impulse: 0, speed: 0., anchor: [0.; 2], plane_y: None }
    }

    fn allowed(&self, proof: &Protection) -> bool {
        proof.life == self.life
            && proof.protection_owner == self.life.hunter
            && proof.confirmed == 1
            && proof.blocked == 0
            && proof.slot_available == 1
            && matches!(proof.resistance, -1 | 0)
    }

    pub(crate) fn marked(&self) -> bool {
        self.mark != 0
    }

    pub(crate) fn active(&self) -> bool {
        self.marked() || self.impulse != 0 || self.speed != 0.0
    }

    // 816F7940 / 816F7A12 refresh the mark without changing the outstanding pulse.
    pub(crate) fn mark(&mut self, selector: u16, proof: &Protection) -> u32 {
        if !matches!(selector, 64 | 81) || !self.allowed(proof) || proof.environment >= 100 {
            return EFFECT_REJECTED;
        }
        self.mark = (u32::from(MARK_DURATION) * (100 - proof.environment) / 100) as u16;
        EFFECT_STARTED
    }

    // selector is the original hit descriptor +0x6e, while anchor is that
    // accepted descriptor's X/Z world contact center (+0x38 / +0x40).
    pub(crate) fn pulse(
        &mut self,
        selector: u16,
        anchor: [f32; 2],
        plane_y: Option<f32>,
        source17_bonus: bool,
        proof: &Protection,
    ) -> u32 {
        if !self.allowed(proof) || (source17_bonus && selector != 66) || !anchor.iter().all(|value| value.is_finite())
            || plane_y.is_some_and(|y| !y.is_finite()) {
            return EFFECT_REJECTED;
        }
        let (impulse, mut add) = match selector {
            65 => (1, 0.75),
            66 => (-10, if source17_bonus { 12.0 } else { 0.75 }),
            68 if self.marked() => (1, 5.0),
            69 if self.marked() => (-10, 7.0),
            72 if self.marked() => (1, 3.5),
            92 if self.marked() => (1, 10.5),
            _ => return EFFECT_REJECTED,
        };
        if proof.resistance == -1 && matches!(selector, 68 | 69 | 72 | 92) {
            add *= 2.0;
        }
        self.anchor = anchor;
        self.plane_y = plane_y;
        self.impulse = impulse;
        self.speed = (self.speed + add).min(MAX_SPEED);
        EFFECT_STARTED
    }

    // Native displacement ownership is with the caller. This only returns the
    // displacement requested by 8180EF8E for the current source step.
    pub(crate) fn step(&mut self, current: [f32; 3]) -> Step {
        let mark_expired = self.mark == 1;
        self.mark = self.mark.saturating_sub(1);
        let pulse = (self.impulse != 0).then_some(Pulse { anchor: self.anchor,
            pull: self.impulse > 0, speed: self.speed });
        let delta = self.step_motion(current);
        Step { delta, pulse, mark_expired }
    }

    fn step_motion(&mut self, current: [f32; 3]) -> Option<[f32; 3]> {
        if self.impulse == 0 {
            self.speed = 0.0;
            return None;
        }

        let attraction = self.impulse > 0;
        self.impulse -= self.impulse.signum();
        let speed = self.speed;
        self.speed *= DECAY;
        if speed == 0.0 {
            return None;
        }

        let [x, z] = self.anchor;
        let [hx, hy, hz] = current;
        let distance = Bearing::between_xz((hx, hz), (x, z)).distance;
        if !distance.is_finite() {
            return None;
        }
        if attraction && distance <= speed {
            return Some([x - hx, 0.0, z - hz]);
        }
        let dy = self.plane_y.map_or(0.0, |y| y - hy);
        let length = sqrt(distance * distance + dy * dy);
        if !length.is_finite() || length == 0.0 {
            return None;
        }
        let rate = if attraction { speed } else { -speed } / length;
        Some([(x - hx) * rate, dy * rate, (z - hz) * rate])
    }

    // Red Blood and Blue Soul clear the mark. Existing signed movement has a
    // separate lifetime and the original cure does not write its counter.
    pub(crate) fn clear_mark(&mut self) -> bool {
        let was_marked = self.marked();
        self.mark = 0;
        was_marked
    }
}

pub(crate) const FIELD_RADIUS: f32 = 1100.0;
// GU tuning. This is one third of the original discrete 0.75 weak pulse.
pub(crate) const FIELD_PULL_DISTANCE_GU: f32 = 0.25;

pub(crate) fn field_delta([x, z]: [f32; 2], [ox, oz]: [f32; 2]) -> Option<[f32; 2]> {
    let distance = Bearing::between_xz((x, z), (ox, oz)).distance;
    let outside = distance - FIELD_RADIUS;
    if !outside.is_finite() || outside <= 0.0 {
        return None;
    }
    let rate = outside.min(FIELD_PULL_DISTANCE_GU) / distance;
    Some([(ox - x) * rate, (oz - z) * rate])
}

fn sqrt(value: f32) -> f32 {
    let result;
    unsafe { core::arch::asm!("vsqrt.f32 {result}, {value}", result = out(sreg) result,
        value = in(sreg) value, options(nomem, nostack, preserves_flags)); }
    result
}
