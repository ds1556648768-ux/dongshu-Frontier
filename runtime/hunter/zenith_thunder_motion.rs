//! Original common hunter motion from the heart-collapse air and recovery routes.
use mhgu_sdk::{archive, hunter::Hunter, service, weapon::style::action};

static BANK: action::MotionBanks<1> =
    action::MotionBanks::new([cr"player\mot\dongshu_thunder\common"]);

fn play(actor: u32, slot: u8) -> Option<u16> {
    if actor == 0 || !service::on_game_thread() {
        return None;
    }
    let hunter = unsafe { Hunter::from_raw(actor) }
        .filter(|hunter| hunter.is_quest() && hunter.in_displayed_area() && unsafe { hunter.is_alive() })?;
    if !archive::bind(archive::Route {
        namespace: c"dongshu_thunder",
        archive: cr"arc\dongshu\zenith_thunder_common",
        dependency: None,
    }) {
        return None;
    }
    let packed = unsafe { BANK.encode(actor, 0, slot) }?;
    if unsafe { BANK.group(actor, packed) } != Some(0) {
        return None;
    }
    let request = u32::from(packed >> 8) * 1000 + u32::from(packed & 255);
    let accepted = unsafe { action::play_motion(actor, request, 0.0, 0.0) };
    (accepted == Some(packed)
        && hunter.character().packed_motion() == packed
        && !hunter.character().motion_ended()).then_some(packed)
}

pub(crate) fn recovery(actor: u32) -> Option<u16> {
    play(actor, 2)
}
