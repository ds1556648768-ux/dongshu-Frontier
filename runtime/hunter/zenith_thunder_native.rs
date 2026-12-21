//! GU ownership and party qualification for cardiac paralysis.
use super::*;
use mhgu_sdk::weapon::style::remote::{PLAYER_COUNT, Roster};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Party {
    Solo,
    Human,
    Unknown,
}

/// The source counts human hunters across the quest. Same-area and distance
/// checks belong to the later rescue interaction, not collapse qualification.
pub(crate) fn party(life: Life) -> Party {
    if !mhgu_sdk::service::on_game_thread()
        || !SESSION.with(|session| {
            session.players.get(&life.hunter).is_some_and(|player| {
                player.managed && player.life == life
            })
        })
    {
        return Party::Unknown;
    }
    let Some(local_hunter) = local(life.hunter).filter(|hunter| {
        hunter.is_quest() && hunter.in_displayed_area() && unsafe { hunter.is_alive() }
    }) else {
        return Party::Unknown;
    };
    let Some(roster) = (unsafe { Roster::current() }) else { return Party::Unknown };
    if roster.local() != local_hunter.actor_address() {
        return Party::Unknown;
    }

    // GU 275A68 allocates human player slots at manager +28..+40. Followers
    // and preview/template actors have distinct allocation slots.
    let mut unknown = false;
    for index in 0..PLAYER_COUNT {
        let Some(actor) = roster.peer(index) else { continue };
        if unsafe { Hunter::from_raw(actor) }.is_some_and(|peer| peer.is_quest()) {
            return Party::Human;
        }
        unknown = true;
    }
    if unknown { Party::Unknown } else { Party::Solo }
}

use mhgu_sdk::weapon::{controller::{self, ControllerGroup, ExitReason, HunterController}, style::Input};

const SOLO_SLOT: u16 = 0x81c6;
const FALL_MOTION: u32 = 1024;
const HELD_MOTION: u32 = 1010;
static GROUP: ControllerGroup = ControllerGroup::new(ZENITH_THUNDER, 10);
static SOLO: HunterController = HunterController {
    slot: SOLO_SLOT, enter: Some(enter_solo),
    ..HunterController::new(&GROUP, 1, update_solo, exit_solo)
};
static READY: AtomicBool = AtomicBool::new(false);
static FALL: Shared<Option<Fall>> = Shared::new(None);

#[derive(Clone, Copy)]
struct Fall {
    life: Life,
    area: u8,
    clip: u16,
    entered_hold: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SoloPose { Interrupted, Falling, Held }

fn solo_actor(life: Life) -> Option<Hunter<'static>> {
    local(life.hunter).filter(|a| a.is_quest() && a.in_displayed_area() && unsafe { a.is_alive() })
}

pub(super) fn start_solo(life: Life) -> bool {
    if !READY.load(Ordering::Acquire) || party(life) != Party::Solo { return false; }
    let Some(hunter) = solo_actor(life).filter(|a| !a.airborne() && a.current_action().0 != 16
        && !unsafe { a.is_restrained() || action::forced(life.hunter) }) else { return false; };
    if !FALL.with(|current| {
        if current.is_some() { return false; }
        *current = Some(Fall { life, area: hunter.area(), clip: u16::MAX, entered_hold: false });
        true
    }) { return false; }
    if unsafe { SOLO.start(life.hunter, 1) } && solo_pose(life) == SoloPose::Falling {
        return true;
    }
    release_solo(life);
    false
}

pub(super) fn solo_pose(life: Life) -> SoloPose {
    let Some(fall) = FALL.with(|v| *v).filter(|v| v.life == life)
        else { return SoloPose::Interrupted; };
    let Some(a) = solo_actor(life).filter(|a| a.area() == fall.area
        && a.current_action() == (16, SOLO_SLOT) && a.character().packed_motion() == fall.clip)
        else { return SoloPose::Interrupted; };
    if a.airborne() { return SoloPose::Interrupted; }
    if fall.entered_hold { SoloPose::Held } else { SoloPose::Falling }
}

pub(super) fn release_solo(life: Life) {
    let had = FALL.with(|v| {
        if !v.is_some_and(|f| f.life == life) { return false; }
        *v = None;
        true
    });
    if had && local(life.hunter).is_some_and(|a| a.is_quest() && unsafe { a.is_alive() })
        && SESSION.with(|s| s.players.get(&life.hunter).is_some_and(|p| p.life == life)) {
        unsafe { SOLO.release(life.hunter); }
    }
}

unsafe extern "C" fn enter_solo(hunter: u32, remote: bool, _: u16) -> bool {
    if remote { return false; }
    let Some(clip) = (unsafe { action::play_motion(hunter, FALL_MOTION, 0.0, 0.0) })
        .filter(|&clip| clip != u16::MAX) else { return false; };
    FALL.with(|v| {
        let Some(fall) = v.as_mut().filter(|f| f.life.hunter == hunter) else { return false; };
        fall.clip = clip;
        true
    })
}

unsafe extern "C" fn update_solo(hunter: u32, _: &Input) -> u32 {
    let Some(fall) = FALL.with(|v| *v).filter(|f| f.life.hunter == hunter)
        else { return controller::FINISH; };
    if solo_pose(fall.life) == SoloPose::Interrupted { return controller::FINISH; }
    // 950BCC(a1 + 1200), as read by the original GU 1024 -> 1010 handoff.
    if !fall.entered_hold && unsafe { read::<u8>(hunter, 1206) } & 4 != 0 {
        let Some(clip) = (unsafe { action::play_motion(hunter, HELD_MOTION, 0.0, 0.0) })
            .filter(|&clip| clip != u16::MAX) else { return controller::FINISH; };
        FALL.with(|v| {
            if let Some(f) = v.as_mut().filter(|state| state.life == fall.life) {
                f.clip = clip;
                f.entered_hold = true;
            }
        });
    }
    0
}

unsafe extern "C" fn exit_solo(hunter: u32, _: ExitReason) {
    FALL.with(|v| if v.is_some_and(|f| f.life.hunter == hunter) { *v = None; });
}

extern "C" fn register_solo() {
    READY.store(unsafe { SOLO.register() }, Ordering::Release);
}

pub(super) fn install() { controller::when_ready(register_solo); }

pub(super) fn reset_solo() {
    if let Some(fall) = FALL.with(|current| *current) { release_solo(fall.life); }
}
