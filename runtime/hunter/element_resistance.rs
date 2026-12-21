//! The signed, aggregated GU resistance sampled by native hit settlement.
use crate::{Life, ZENITH_DRAGON, ZENITH_FIRE, ZENITH_ICE, ZENITH_THUNDER, ZENITH_WATER, read};
use mhgu_sdk::hunter::Hunter;

// 27C708 -> E173C, and 178B00 uses the same hunter equipment stat array.
const EQUIPMENT: u32 = 5060;
const STATS: u32 = 800;
const FIRE: u32 = 22;
const WATER: u32 = 23;
const THUNDER: u32 = 24;
const ICE: u32 = 25;
const DRAGON: u32 = 26;

/// The caller has already verified the current managed Life on the game thread.
pub(crate) fn current(life: &Life, effect: u32) -> Option<i32> {
    let slot = match effect {
        ZENITH_FIRE => FIRE,
        ZENITH_WATER => WATER,
        ZENITH_ICE => ICE,
        ZENITH_THUNDER => THUNDER,
        ZENITH_DRAGON => DRAGON,
        _ => return None,
    };
    let hunter = unsafe { Hunter::local() }?;
    if hunter.actor_address() != life.hunter || !hunter.is_quest()
        || !unsafe { hunter.is_alive() }
    {
        return None;
    }
    let equipment = unsafe { read::<u32>(life.hunter, EQUIPMENT) };
    (equipment != 0).then(|| i32::from(unsafe { read::<i16>(equipment, STATS + 2 * slot) }))
}
