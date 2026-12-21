//! Royal rescue ball (34015) uses the GU throw and flight, then the Frontier
//! blast at the resolved impact. GU group 1 slots 15/111 release type 20
//! subtype 9 through 2D36CC.
use mhgu_sdk::{
    hunter::Hunter,
    particle::{self, Anchor},
    sound,
    sync::Shared,
    weapon::style::movement,
};

const SHELL_KIND: u32 = 20;
const SONIC_SUBTYPE: u32 = 9;
const POSITION: u32 = 64;
const VELOCITY: u32 = 4112;
const ACCELERATION: u32 = 4128;
const FUSE: u32 = 4984;
const FLIGHT_EFFECT: u32 = 5540;
const FLIGHT_LIMIT: f32 = 120.0;

// Frontier Vita 81E99358 uses effect.bin group 3000 selector 24 with
// positional cue 7:76. For st398 the scene loader binds slot 7 to mtwbs.snd.
static BLAST: particle::Bank =
    particle::Bank::new(c"effect\\royal_aid\\particles", &[0, 0, 13, 0]);
static BLAST_SOUND: sound::Bank = sound::Bank::new(c"sound\\se\\pl\\royal_aid\\blast");
const BLAST_CUE: u8 = 76;

// GU com.arc, pl_com_000_hit009: explosion HDS row 14 uses HTS group 6.
// The group has one 1500-unit sphere with no position offset.
const BLAST_RADIUS: f32 = 1500.0;

#[derive(Clone, Copy)]
struct Throw {
    hunter: u32,
    at_feet: bool,
}

#[derive(Clone, Copy)]
struct Ball {
    shell: u32,
    hunter: u32,
    age: f32,
    impact: Option<[f32; 3]>,
}

static SELECTED: Shared<Option<Throw>> = Shared::new(None);
static RELEASING: Shared<Option<Throw>> = Shared::new(None);
// The hunt's temporary pouch carries at most two, with replenishment in the hall.
static BALLS: Shared<[Option<Ball>; 2]> = Shared::new([None; 2]);

pub(super) fn preload() {
    unsafe {
        BLAST.preload();
        BLAST_SOUND.preload();
    }
}
pub(super) fn select(hunter: u32) {
    preload();
    let at_feet = unsafe { movement::command_stick_yaw(hunter) }.is_none();
    SELECTED.with(|slot| *slot = Some(Throw { hunter, at_feet }));
}

pub fn clear() {
    SELECTED.with(|slot| *slot = None);
    RELEASING.with(|slot| *slot = None);
    BALLS.with(|slots| *slots = [None; 2]);
}

fn read<T: Copy>(object: u32, offset: u32) -> T {
    unsafe { ((object + offset) as *const T).read_volatile() }
}

fn write<T>(object: u32, offset: u32, value: T) {
    unsafe { ((object + offset) as *mut T).write_volatile(value) }
}

/// Emit the authored world blast and its positional cue. A return value of
/// true means the native particle queue accepted the effect.
pub(super) fn play_blast(hunter: u32, center: [f32; 3]) -> bool {
    let Some(owner) = (unsafe { Hunter::from_raw(hunter) }) else { return false };
    if !owner.is_quest() || owner.area() != 1 || !center.into_iter().all(f32::is_finite) {
        return false;
    }
    let mut emitted = false;
    unsafe { BLAST.emit_tracked(0, Anchor::World(center, 0), |_| emitted = true) };
    if emitted {
        BLAST_SOUND.play_hunter_at(owner, BLAST_CUE, center);
    }
    emitted
}

fn retire_shell(shell: u32) -> u32 {
    let effect = read::<u32>(shell, FLIGHT_EFFECT);
    if effect != 0 {
        // 47D434 releases this child before creating the native blast.
        let vtable = read::<u32>(effect, 0);
        let stop: unsafe extern "C" fn(u32) = unsafe { core::mem::transmute(read::<u32>(vtable, 64)) };
        unsafe { stop(effect) };
        write(shell, FLIGHT_EFFECT, 0u32);
    }
    // uShellPlcom_000 vtable +64 retires this actor and disables its hit slots.
    let retire: unsafe extern "C" fn(u32) -> u32 =
        unsafe { core::mem::transmute(forge::mem::text_addr() + 0x47df60) };
    unsafe { retire(shell) }
}

// The release event runs inside this update, after the shop alias may be
// cleared by the native item debit. Capture its identity for that call only.
#[forge::hook(offset = 0x2d36cc)]
unsafe fn throw_update(hunter: u32, variant: u32) -> u32 {
    if !crate::royal_shop::is_rescue_ball_throw(hunter) {
        return original!(hunter, variant);
    }
    let mode = SELECTED.with(|slot| slot.filter(|choice| choice.hunter == hunter));
    let choice = mode.unwrap_or_else(|| Throw {
        hunter,
        at_feet: unsafe { movement::command_stick_yaw(hunter) }.is_none(),
    });
    let previous = RELEASING.with(|slot| slot.replace(choice));
    let result = original!(hunter, variant);
    RELEASING.with(|slot| *slot = previous);
    result
}

#[forge::hook(offset = 0x48c4f0)]
unsafe fn create_shell(manager: u32, params: u32, flags: u32) -> u32 {
    let mut throw = RELEASING.with(|slot| *slot);
    if params == 0
        || read::<u32>(params, 4) != SHELL_KIND
        || read::<u32>(params, 8) != SONIC_SUBTYPE
        || !throw.is_some_and(|choice| read::<u32>(params, 12) == choice.hunter)
    {
        throw = None;
    }
    let shell = original!(manager, params, flags);
    if shell == 0 {
        return shell;
    }
    // A regular spawn can reuse a retired shell's address.
    BALLS.with(|slots| {
        if let Some(slot) = slots.iter_mut().find(|slot| slot.is_some_and(|ball| ball.shell == shell)) {
            *slot = None;
        }
    });
    let Some(choice) = throw else { return shell };
    let Some(hunter) = (unsafe { Hunter::from_raw(choice.hunter) }) else { return shell };
    if hunter.area() != 1 {
        return shell;
    }
    let impact = choice.at_feet.then(|| {
        let character = hunter.character();
        let mut point = character.position();
        if let Some(floor) = character.floor_at(point) {
            point[1] = floor;
        }
        point
    });
    BALLS.with(|slots| {
        if let Some(slot) = slots.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(Ball { shell, hunter: choice.hunter, age: 0., impact });
        }
    });
    shell
}

fn update_ball(shell: u32, replacement: Option<Ball>) {
    BALLS.with(|slots| {
        if let Some(slot) = slots.iter_mut().find(|slot| slot.is_some_and(|ball| ball.shell == shell)) {
            *slot = replacement;
        }
    });
}

#[repr(C, align(16))]
struct Point([f32; 4]);

fn stage_impact(shell: u32) -> Option<[f32; 3]> {
    let base = forge::mem::text_addr();
    let probe: unsafe extern "C" fn(u32, *mut Point, u32, u32) -> u32 =
        unsafe { core::mem::transmute(base + 0x4a2af0) };
    let mut hit = Point([0.; 4]);
    // 47D434 recorded the previous center at +4096 and integrated +64.
    // Mask 48 is the same ground/wall sweep used by native thrown bombs.
    if unsafe { probe(shell, &mut hit, 0, 48) } == 0 {
        return None;
    }
    let [x, y, z, _] = hit.0;
    Some([x, y, z])
}

#[forge::hook(offset = 0x47d434)]
unsafe fn shell_update(shell: u32) -> u32 {
    let ball = BALLS.with(|slots| slots.iter().flatten().find(|ball| ball.shell == shell).copied());
    let Some(mut ball) = ball else { return original!(shell) };
    if read::<u8>(shell, 4) != 0 {
        update_ball(shell, None);
        return original!(shell);
    }
    if let Some([x, y, z]) = ball.impact {
        write(shell, POSITION, [x, y, z, 0.]);
        if play_blast(ball.hunter, [x, y, z]) {
            update_ball(shell, None);
            let result = retire_shell(shell);
            crate::royal_rescue::ball_exploded(ball.hunter, [x, y, z], BLAST_RADIUS);
            return result;
        }
        // The original GU detonation can finish the rescue if the private
        // particle bank has yet to load or its submission is rejected.
        write(shell, VELOCITY, [0f32; 4]);
        write(shell, ACCELERATION, [0f32; 4]);
        write(shell, FUSE, 2f32);
    } else {
        // Queue the native blast after a real collision. A negative starting
        // fuse keeps the timer branch closed even when the current tick is 1.
        write(shell, FUSE, -read::<f32>(shell, 28));
    }
    let result = original!(shell);
    if read::<u32>(shell, 12) & 7 > 2 {
        update_ball(shell, None);
    } else if ball.impact.is_some() {
        update_ball(shell, None);
        if read::<u8>(shell, 4) == 1 {
            let [x, y, z, _] = read::<[f32; 4]>(shell, POSITION);
            crate::royal_rescue::ball_exploded(ball.hunter, [x, y, z], BLAST_RADIUS);
        }
    } else {
        ball.age += read::<f32>(shell, 28);
        let start=read::<[f32;3]>(shell,4096);
        let wall=stage_impact(shell);
        let end=wall.unwrap_or_else(||read::<[f32;3]>(shell,POSITION));
        // Clip the swept segment at the terrain hit so it cannot rescue through a wall.
        ball.impact=crate::royal_rescue::overhead(start,end,BLAST_RADIUS).or(wall);
        if ball.impact.is_none() && ball.age >= FLIGHT_LIMIT {
            update_ball(shell, None);
            return retire_shell(shell);
        }
        update_ball(shell, Some(ball));
    }
    result
}

pub fn install() {
    let base = forge::mem::text_addr();
    forge::install_hook!(base, shell_update);
    forge::install_hook!(base, create_shell);
    forge::install_hook!(base, throw_update);
}

