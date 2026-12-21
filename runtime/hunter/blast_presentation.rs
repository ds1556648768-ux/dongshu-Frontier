//! Native GU presentation for the enhanced blast hunter state.
use crate::api::Life;

use super::blast_runtime::presentation_elapsed;
use core::sync::atomic::{AtomicBool, Ordering};

const STATUS_FLAGS: u32 = 0x26935c;
const STATUS_ENTRY: [u32; 2] = [0xe3022850, 0xe7900002];
static INSTALLED: AtomicBool = AtomicBool::new(false);
static mut ORIGINAL: *const core::ffi::c_void = core::ptr::null();

fn particle_query(return_pc: u32) -> u32 {
    match return_pc {
        0x44f45c | 0x451fa4 | 0x45a238 => 0xe0000000,
        0x44f6c8 | 0x4520f0 | 0x45a490 => 0x20000000,
        0x44f7b0 | 0x452138 | 0x45a578 => 0x40000000,
        _ => 0,
    }
}

fn visual_phase(elapsed: u32) -> u32 {
    use crate::independent::status_guard::BLAST_DURATION;
    let duration = u32::from(BLAST_DURATION);
    match (elapsed * 3) / duration {
        0 => 0x20000000,
        1 => 0x40000000,
        _ => 0x80000000,
    }
}

extern "C" fn particle_flags(hunter: u32, mask: u32, return_pc: u32) -> u32 {
    let base = forge::mem::text_addr();
    if mask != 0
        && return_pc.checked_sub(base).is_some_and(|pc| particle_query(pc) == mask)
        && let Some(elapsed) = presentation_elapsed(hunter)
    {
        return u32::from(visual_phase(elapsed) & mask != 0);
    }

    let original: unsafe extern "C" fn(u32, u32) -> u32 =
        unsafe { core::mem::transmute(ORIGINAL) };
    unsafe { original(hunter, mask) }
}

#[unsafe(naked)]
unsafe extern "C" fn read_flags() {
    core::arch::naked_asm!(
        "mov r2, lr",
        "b {query}",
        query = sym particle_flags,
    )
}

pub(crate) fn install() -> bool {
    if INSTALLED.load(Ordering::Acquire) {
        return true;
    }
    let site = forge::mem::text_addr() + STATUS_FLAGS;
    if unsafe { (site as *const [u32; 2]).read() } != STATUS_ENTRY {
        return false;
    }
    let hook = unsafe {
        forge::sys::hook::forge_hook_create(site as _, read_flags as _, &raw mut ORIGINAL)
    };
    let ready = !hook.target.is_null() && !hook.original.is_null() && !hook.detour.is_null()
        && unsafe { !ORIGINAL.is_null() };
    INSTALLED.store(ready, Ordering::Release);
    ready
}
const NATIVE_BURST: u32 = 0x2f1b64;
const BURST_ENTRY: [u32; 2] = [0xe92d4c10, 0xe28db008];

pub(crate) fn detonate(life: Life) {
    if !mhgu_sdk::service::on_game_thread() {
        return;
    }
    let Some(hunter) = (unsafe { mhgu_sdk::hunter::Hunter::local() }) else {
        return;
    };
    if !hunter.is_quest() || hunter.actor_address() != life.hunter
        || !unsafe { hunter.is_alive() }
    {
        return;
    }

    let site = forge::mem::text_addr() + NATIVE_BURST;
    if unsafe { (site as *const [u32; 2]).read() } != BURST_ENTRY {
        return;
    }
    // The caller of GU's native burst submits health damage separately.
    let burst: unsafe extern "C" fn(u32) -> u32 =
        unsafe { core::mem::transmute(site as usize) };
    unsafe { burst(life.hunter) };
}
