//! Native hunter actions for the royal arena's local rescue wait.
use mhgu_sdk::{hunter::Hunter, sync::Shared, weapon::style::action};

use super::royal_rescue::royal_quest;

const DOWN_ACTION: (u16, u16) = (64, 29);
const CART_FLAGS: u32 = 0x0e;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Waiting,
    Waking,
    Returning,
}

#[derive(Clone, Copy)]
struct Down {
    quest: u32,
    actor: u32,
    phase: Phase,
}

static DOWN: Shared<Option<Down>> = Shared::new(None);

fn read<T: Copy>(address: u32) -> T {
    unsafe { (address as *const T).read_volatile() }
}

fn write<T>(address: u32, value: T) {
    unsafe { (address as *mut T).write_volatile(value) }
}

fn local_arena(actor: u32) -> Option<(u32, u32)> {
    let base = forge::mem::text_addr();
    let quest = royal_quest(base);
    let scene = read::<u32>(base + 0x188ca48);
    let stage = read::<u32>(base + 0x18977a0);
    if quest == 0 || scene == 0 || stage == 0 || actor == 0 {
        return None;
    }
    if read::<u8>(quest + 80) != 2 || read::<u8>(quest + 85) != 0
        || read::<u8>(scene + 73) != 1 || read::<u8>(scene + 74) != u8::MAX
        || read::<u32>(stage + 420) & 2 != 0 || read::<u32>(stage + 908) == 0
    {
        return None;
    }
    let local = unsafe { Hunter::local() }?;
    (local.actor_address() == actor && local.area() == 1).then_some((quest, stage))
}

fn lease(actor: u32) -> Option<Down> {
    let down = DOWN.with(|slot| *slot)?;
    if down.actor != actor || down.quest != royal_quest(forge::mem::text_addr()) {
        return None;
    }
    (read::<u8>(down.quest + 80) == 2 && read::<u8>(down.quest + 85) == 0).then_some(down)
}

fn in_down_action(actor: u32) -> bool {
    unsafe { action::current(actor) == DOWN_ACTION }
}

fn protected(actor: u32) -> bool {
    lease(actor).is_some_and(|down| down.phase == Phase::Waiting || in_down_action(actor))
}

fn force_down(actor: u32) -> bool {
    // 2831E0 marks the action forced and tail-calls the current weapon's
    // virtual action setter. That setter publishes the native action change.
    let force: unsafe extern "C" fn(u32, u32, u32, u32) -> u32 =
        unsafe { core::mem::transmute(forge::mem::text_addr() + 0x2831e0) };
    unsafe { force(actor, u32::from(DOWN_ACTION.0), u32::from(DOWN_ACTION.1), 0) };
    in_down_action(actor)
}

fn hold_health(actor: u32) {
    write::<i16>(actor + 5078, 1);
    write::<i16>(actor + 5082, 1);
}

pub fn clear() {
    DOWN.with(|slot| *slot = None);
}

pub fn active(actor: u32) -> bool {
    let Some(down) = lease(actor) else {
        return false;
    };
    if down.phase == Phase::Waking && !in_down_action(actor) {
        clear();
    }
    down.phase == Phase::Waiting && local_arena(actor).is_some()
}

pub fn must_return(actor: u32) -> bool {
    // Retry the pose if an independent native reaction took the slot.
    // A refusal must use the regular send-back path and its timer debit.
    active(actor) && !in_down_action(actor) && !force_down(actor)
}

fn leave_wait(actor: u32, phase: Phase) -> bool {
    DOWN.with(|slot| {
        let Some(down) = slot.as_mut().filter(|down| down.actor == actor && down.phase == Phase::Waiting) else {
            return false;
        };
        down.phase = phase;
        true
    })
}

pub fn wake(actor: u32) -> bool {
    active(actor) && in_down_action(actor) && leave_wait(actor, Phase::Waking)
}

pub fn return_to_arena(actor: u32) -> bool {
    let Some((_, stage)) = local_arena(actor) else {
        return false;
    };
    if !leave_wait(actor, Phase::Returning) {
        return false;
    }

    // Reuse the request made at 3AE598, independent of the native cart quota.
    // 69F9FC and 69FB68 consume 0x0e. Mode 3 in 2AD6FC restores health
    // and enters 512/0 at the arena's return point.
    write::<u32>(stage + 420, read::<u32>(stage + 420) | CART_FLAGS);
    true
}

// Hunter vtable +1304. This runs before group 256 and its faint announcement.
#[forge::hook(offset = 0x2c22f0)]
unsafe fn begin(actor: u32, slot: u32, flags: u32) -> u32 {
    if protected(actor) {
        hold_health(actor);
        return 0;
    }
    let Some((quest, _)) = local_arena(actor) else {
        return original!(actor, slot, flags);
    };

    hold_health(actor);
    DOWN.with(|state| *state = Some(Down { quest, actor, phase: Phase::Waiting }));
    // The next arena update sends back and debits a wait if the pose
    // remains unavailable after retrying it through must_return.
    force_down(actor);
    0
}

// Both native 64/29 dispatchers share the prone timer and wake phase.
// While asleep, GU also clears the timer on its native hit-wake flag.
fn hold_prone(actor: u32) -> bool {
    let Some(down) = lease(actor) else {
        return read::<u8>(actor+5)==2 && super::royal_rescue::peer_waiting(actor);
    };
    hold_health(actor);
    if read::<u8>(actor + 5) != 2 {
        return false;
    }
    write::<f32>(actor + 9512, 0.0);
    down.phase != Phase::Waking
}

// Hunter motion requests 1025, 1010 and 1007.
#[forge::hook(offset = 0x2bd6c8)]
unsafe fn update_hunter_down(actor: u32) -> u32 {
    if hold_prone(actor) {
        return 0;
    }
    original!(actor)
}

// Prowler uses 3008 and 3004, with the same timer and phase.
#[forge::hook(offset = 0x11f8810)]
unsafe fn update_prowler_down(actor: u32) -> u32 {
    if hold_prone(actor) {
        return 0;
    }
    original!(actor)
}

// GU calls this before assigning or processing incoming hit reactions.
// Return the existing combat exclusion for the downed local hunter.
#[forge::hook(offset = 0x2a67f4)]
unsafe fn excludes_hits(actor: u32) -> u32 {
    if protected(actor) {
        return 1;
    }
    original!(actor)
}

// Hunter vtable +1264 covers HP adjustments including environmental damage.
// The mode-3 area placement uses +1260 to restore HP after send-back.
#[forge::hook(offset = 0x2a451c)]
unsafe fn adjust_health(actor: u32, amount: i32, mode: u32) -> u32 {
    if protected(actor) {
        return 0;
    }
    original!(actor, amount, mode)
}

pub fn install() {
    let base = forge::mem::text_addr();
    forge::install_hook!(base, update_hunter_down);
    forge::install_hook!(base, update_prowler_down);
    forge::install_hook!(base, excludes_hits);
    forge::install_hook!(base, adjust_health);
    forge::install_hook!(base, begin);
}
