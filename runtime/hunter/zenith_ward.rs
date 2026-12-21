//! Zenith anti-venom's shared lifetime after verified consumption.
use super::independent::{SESSION, status_guard::ZENITH_WARD_DURATION};
use super::{Life, ZENITH_VENOM};

// SDT aux 999:31 +24, read by Vita 818258EE before writing +0x728.

/// Called by the shared item settlement after the matching use action's
/// native inventory debit. The game-thread caller holds no session borrow.
pub(crate) fn award(life: Life) -> bool {
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&life.hunter)
            .filter(|player| player.life == life && player.managed) else { return false };
        player.clock.zenith_ward = ZENITH_WARD_DURATION;
        player.clock.zenith = None;
        player.active.remove(&ZENITH_VENOM);
        true
    })
}

pub(super) fn step(life: Life) {
    SESSION.with(|session| {
        if let Some(player) = session.players.get_mut(&life.hunter)
            .filter(|player| player.life == life && player.managed)
        {
            player.clock.zenith_ward = player.clock.zenith_ward.saturating_sub(1);
        }
    });
}
