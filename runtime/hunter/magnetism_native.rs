//! Magnetism displacement using GU's player terrain masks and integrator.
use super::*;
use mhgu_sdk::{geometry::{Angle, Bearing}, weapon::style::movement};

const COLLISION_MANAGER: u32 = 0x1857830;
const TERRAIN_MANAGER: u32 = 0x21270e0;
const TERRAIN_SEGMENT: u32 = 0x49c0c;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum MoveResult {
    Applied,
    Blocked,
    Unavailable,
}

fn player_body(hunter: u32) -> Option<([[f32; 3]; 2], f32)> {
    let base = forge::mem::text_addr();
    let manager = unsafe { read::<u32>(base, COLLISION_MANAGER) };
    let index = unsafe { read::<u32>(hunter, 12896) };
    if manager == 0 || index > 255 { return None; }
    let shape = manager + 28 + index * 32;
    if unsafe { read::<u8>(shape, 0) } != 2 { return None; }
    let radius = unsafe { read::<f32>(shape, 4) };
    let ends = unsafe { [read::<[f32; 3]>(shape, 8), read::<[f32; 3]>(shape, 20)] };
    (radius.is_finite() && radius > 0.0 && ends.iter().flatten().all(|v| v.is_finite()))
        .then_some((ends, radius))
}

fn terrain_clear(
    hunter: u32, area: u8, start: [f32; 3], delta: [f32; 3], yaw: Angle, airborne: bool,
) -> Option<bool> {
    let base = forge::mem::text_addr();
    if unsafe { read::<u32>(base, TERRAIN_MANAGER) } == 0 { return None; }
    let (ends, radius) = player_body(hunter)?;
    let query: unsafe extern "C" fn(u32, *const f32, *const f32, u32, *mut f32, u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute((base + TERRAIN_SEGMENT) as usize) };
    let (sin, cos) = yaw.sin_cos();
    let blocked = |[x, y, z]: [f32; 3]| {
        let start = [x, y, z, 0.0];
        let end = [x + delta[0], y + delta[1], z + delta[2], 0.0];
        let mut point = [0.0; 4];
        unsafe {
            query(hunter, start.as_ptr(), end.as_ptr(), area.into(), point.as_mut_ptr(), 0, 0, 0)
                != 0
        }
    };
    // The segment query uses the hunter's collision mask. Vertical travel also
    // probes the capsule cap in the direction of travel and the hunter's feet.
    let paths = [[sin, cos], [cos, -sin], [-cos, sin]];
    let middle = core::array::from_fn(|i| (ends[0][i] + ends[1][i]) * 0.5);
    for [x, y, z] in [ends[0], middle, ends[1]] {
        if paths.iter().any(|[sx, sz]| blocked([x + sx * radius, y, z + sz * radius])) {
            return Some(false);
        }
    }
    if airborne {
        let [low, high] = if ends[0][1] < ends[1][1] { ends } else { [ends[1], ends[0]] };
        let [x, y, z] = if delta[1] > 0.0 { high } else { low };
        let cap_y = if delta[1] > 0.0 { y + radius } else { y - radius };
        if blocked([x, cap_y, z]) || blocked(start) { return Some(false); }
    }
    Some(true)
}

pub(crate) fn move_step(life: Life, [x, z]: [f32; 2]) -> MoveResult {
    move_step_3d(life, [x, 0.0, z])
}

pub(crate) fn move_step_3d(life: Life, mut delta: [f32; 3]) -> MoveResult {
    if !mhgu_sdk::service::on_game_thread() || !SESSION.with(|s|
        s.players.get(&life.hunter).is_some_and(|p| p.managed && p.life == life))
    {
        return MoveResult::Unavailable;
    }
    let Some(hunter) = local(life.hunter).filter(|a| a.is_quest() && a.in_displayed_area()
        && unsafe { a.is_alive() && !a.is_restrained() && !action::forced(life.hunter) })
    else { return MoveResult::Unavailable };
    if hunter.current_action().0 == 16 { return MoveResult::Unavailable; }
    let character = hunter.character();
    let frames = character.scene_frames();
    if !frames.is_finite() || frames <= 0.0 { return MoveResult::Unavailable; }
    let start = character.position();
    if !start.iter().chain(delta.iter()).all(|v| v.is_finite()) {
        return MoveResult::Unavailable;
    }
    let airborne = hunter.airborne();
    if !airborne { delta[1] = 0.0; }
    if delta == [0.0; 3] { return MoveResult::Applied; }
    let end = core::array::from_fn(|i| start[i] + delta[i]);
    if airborne {
        // The stock action owns landing. Never integrate this overlay below a
        // known floor or transfer its velocity to the next native air update.
        if character.floor_at(end).is_some_and(|floor| end[1] <= floor) {
            return MoveResult::Blocked;
        }
    } else {
        let Some(start_floor) = character.floor_at(start).filter(|height| height.is_finite())
            else { return MoveResult::Unavailable };
        if !character.floor_at(end).is_some_and(|floor| (floor - start_floor).abs() <= 1.0) {
            return MoveResult::Blocked;
        }
    }
    let yaw = if delta[0] != 0.0 || delta[2] != 0.0 {
        Bearing::between_xz((start[0], start[2]), (end[0], end[2])).yaw
    } else {
        Angle::from_units(unsafe { movement::yaw(life.hunter) })
    };
    match terrain_clear(life.hunter, hunter.area(), start, delta, yaw, airborne) {
        None => return MoveResult::Unavailable,
        Some(false) => return MoveResult::Blocked,
        Some(true) => (),
    }
    let velocity = delta.map(|component| component / frames);
    if !velocity.iter().all(|component| component.is_finite()) { return MoveResult::Unavailable; }
    // 539EFC adds velocity times the scene delta. 539F4C remains owned by the
    // native airborne action, including gravity, floor contact and its velocity.
    unsafe {
        let slot = (life.hunter + 4112) as *mut [f32; 3];
        let saved = slot.read();
        slot.write(velocity);
        let integrate: unsafe extern "C" fn(u32) =
            core::mem::transmute((forge::mem::text_addr() + 0x539efc) as usize);
        integrate(life.hunter);
        slot.write(saved);
    }
    MoveResult::Applied
}
