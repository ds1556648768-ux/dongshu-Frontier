//! Shared Zenith venom protection for a stock GU hunter.
use crate::api::{Life, Protection};
use crate::hunter_clock;
use crate::independent::SESSION;

pub(super) fn stock(life: Life) -> Option<Protection> {
    if !hunter_clock::health_ready(life.hunter) {
        return None;
    }
    let ward = SESSION.with(|session| {
        let player = session.players.get(&life.hunter)?;
        (player.managed && player.life == life).then_some(player.clock.zenith_ward)
    })?;

    // Stock GU has no Zenith poison resistance reinforcement. An installed
    // FHP2 provider can report the original skill branch independently.
    Some(Protection {
        life,
        protection_owner: life.hunter,
        confirmed: 1,
        slot_available: 1,
        resistance: 0,
        effect_timer: u32::from(ward),
        ..Protection::default()
    })
}
