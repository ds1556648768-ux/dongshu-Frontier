//! Live movement and independent roll for the original common model 74.
use crate::api::{Life, MagneticMapAppearance, MAGNETIC_MAP_MAGIC, MAGNETIC_MAP_NAME};
use alloc::collections::BTreeMap;
use mhgu_sdk::{geometry::Angle, hunter::Hunter, particle::{self, Anchor, Bank}, service, sync::Shared};

const DATA: &[u8] = include_bytes!("assets/magnetism_type19.motion.bin");
const ROOM_COUNT: usize = 128;
const MATERIAL_COUNT: usize = 11;
const ALT_COLOR: usize = 1 + ROOM_COUNT + MATERIAL_COUNT;
const CURVES: usize = ALT_COLOR + 1;

#[derive(Clone, Copy)]
struct Shot {
    life: Life,
    area: u8,
    born: u16,
    layer: usize,
    position: [f32; 3],
    yaw: u16,
    roll: u16,
    roll_rate: i16,
    gain: f32,
}

static LIVE: Shared<BTreeMap<u32, Shot>> = Shared::new(BTreeMap::new());
static MAP: Shared<Option<(u8, MagneticMapAppearance)>> = Shared::new(None);

fn live_hunter(life: Life) -> Option<Hunter<'static>> {
    unsafe { Hunter::local() }.filter(|h| h.is_quest() && h.in_displayed_area()
        && h.actor_address() == life.hunter && unsafe { h.is_alive() })
}

extern "C" fn register_map(map: &MagneticMapAppearance) -> bool {
    let Some(hunter) = live_hunter(map.life) else { return false; };
    if !service::on_game_thread() || usize::from(map.source_room) >= ROOM_COUNT
        || usize::from(map.source_material) >= MATERIAL_COUNT || map.alt_lighting > 1
        || (map.source_material != 0 && !matches!(map.source_stage, 64 | 65))
        || !super::SESSION.with(|s| s.players.get(&map.life.hunter)
            .is_some_and(|p| p.life == map.life && p.managed)) {
        return false;
    }
    MAP.with(|entry| *entry = Some((hunter.area(), *map)));
    true
}

static REGISTER_MAP: extern "C" fn(&MagneticMapAppearance) -> bool = register_map;
pub(super) fn install() {
    unsafe { service::publish(MAGNETIC_MAP_NAME, MAGNETIC_MAP_MAGIC, &REGISTER_MAP); }
}

fn palette(life: Life, area: u8) -> usize {
    MAP.with(|entry| {
        let Some((room, map)) = *entry else { return 0; };
        if map.life != life || area != room { return 0; }
        let index = if map.source_material != 0 {
            1 + ROOM_COUNT + usize::from(map.source_material)
        } else if map.alt_lighting == 1 {
            ALT_COLOR
        } else {
            1 + usize::from(map.source_room)
        };
        usize::from(DATA[index])
    })
}

fn u16_at(at: usize) -> u16 { u16::from_le_bytes([DATA[at], DATA[at + 1]]) }
fn f32_at(at: usize) -> f32 {
    f32::from_le_bytes([DATA[at], DATA[at + 1], DATA[at + 2], DATA[at + 3]])
}

fn movement(layer: usize, age: u16) -> Option<[f32; 3]> {
    let mut offset = CURVES;
    for _ in 0..layer {
        offset += 4 + 14 * usize::from(u16_at(offset + 2));
    }
    let life = u16_at(offset);
    let end = offset + 4 + 14 * usize::from(u16_at(offset + 2));
    if age >= life { return None; }
    let first = offset + 4;
    let mut from = first;
    for to in (first + 14..end).step_by(14) {
        let stop = u16_at(to);
        if age <= stop {
            let start = u16_at(from);
            let fraction = f32::from(age - start) / f32::from(stop - start);
            return Some(core::array::from_fn(|axis| {
                let a = f32_at(from + 2 + 4 * axis);
                let b = f32_at(to + 2 + 4 * axis);
                a + fraction * (b - a)
            }));
        }
        from = to;
    }
    None
}

fn pose(shot: Shot, age: u16) -> Option<([f32; 3], [u16; 3])> {
    let [x,y,z] = movement(shot.layer, age)?.map(|v| v * shot.gain);
    let (sin, cos) = Angle::from_units(shot.yaw).sin_cos();
    let [ox,oy,oz] = shot.position;
    let roll = shot.roll.wrapping_add((i32::from(shot.roll_rate) * i32::from(age)) as u16);
    Some(([ox + x*cos + z*sin, oy+y, oz-x*sin+z*cos], [0, shot.yaw, roll]))
}

pub(crate) fn emit(life: Life, source_frame: u16, position: [f32; 3], yaw: u16, speed: f32, bank: &Bank) {
    let Some(hunter) = live_hunter(life) else { return; };
    let area = hunter.area();
    let palette = palette(life, area);
    let gain = (speed / 60.0).clamp(0.1, 1.0) * 0.5 * 1.3333;
    for layer in 0..3 {
        let roll = unsafe { particle::random_u32() } as u16;
        let spin = unsafe { particle::random_u32() } & 1023;
        // 81FAED40: initial raw angle, then a separately drawn signed rate.
        let roll_rate = ((spin as i32 - 512) as f32 * 0.001 * 0.1 * 65536.0 / 360.0 + 0.5) as i16;
        let shot = Shot { life, area, born: source_frame, layer, position, yaw, roll, roll_rate, gain };
        if let Some((position, angles)) = pose(shot, 0) {
            unsafe { bank.emit_tracked(3 * palette + layer, Anchor::RotatedWorld(position, angles),
                |unit| LIVE.with(|units| { units.insert(unit, shot); })); }
        }
    }
}

pub(crate) fn released(unit: u32) {
    LIVE.with(|units| { units.remove(&unit); });
}

pub(super) fn step(life: Life, source_frame: u16) {
    let area = live_hunter(life).map(|h| h.area());
    MAP.with(|entry| {
        if entry.is_some_and(|(bound_area, map)| Some(bound_area) != area || map.life != life) {
            *entry = None;
        }
    });
    let pending = LIVE.with(|units| units.iter().map(|(&unit, &shot)| (unit, shot))
        .collect::<alloc::vec::Vec<_>>());
    for (unit, shot) in pending {
        if shot.life == life && Some(shot.area) == area
            && let Some((position, angles)) = pose(shot, source_frame.wrapping_sub(shot.born)) {
            unsafe { particle::pose_world_unit(unit, position, angles); }
        } else {
            released(unit);
            unsafe { particle::stop_unit(unit); }
        }
    }
}

pub(super) fn reset() {
    MAP.with(|entry| *entry = None);
    let current = LIVE.with(core::mem::take);
    for (unit, _) in current { unsafe { particle::stop_unit(unit); } }
}
