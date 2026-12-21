//! GU settlement adapter for Frontier frostbite (DURF).
use super::*;

const DRINK_DEBIT_RETURN: u32 = 0x2fb098;
const DASH_JUICE: u32 = 15;
const MEGA_DASH_JUICE: u32 = 16;
const HOT_DRINK: u32 = 24;

const HEAT_TIMER: u32 = 10368;
const DASH_JUICE_TIMER: u32 = 10500;
const STAMINA_MELODY_TIMER: u32 = 10768;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CureItem {
    HotDrink,
    DashJuice,
}

// This is the shared native item-use debit. Other inventory changes cannot
// establish a cure (even if the selected item happens to be a drink).
pub(crate) fn cure_debit(
    item: u32,
    selected: u16,
    action: (u16, u16),
    return_pc: u32,
    amount: i32,
    mode: u32,
    flag: u32,
) -> Option<CureItem> {
    if item != u32::from(selected) || return_pc != DRINK_DEBIT_RETURN
        || !matches!(action, (1, 85) | (1, 110) | (1, 340))
        || (amount, mode, flag) != (-1, 0, 0)
    {
        return None;
    }
    match item {
        HOT_DRINK => Some(CureItem::HotDrink),
        DASH_JUICE | MEGA_DASH_JUICE => Some(CureItem::DashJuice),
        _ => None,
    }
}

pub(crate) fn item_consumed(before: i32, after: i32, result: i32) -> bool {
    before > 0 && after == before - 1 && result == if before == 1 { 4 } else { 1 }
}

// Call at confirmed application, for the current managed local life.
pub(crate) fn clear_preexisting_buffs(life: Life) -> bool {
    if !mhgu_sdk::service::on_game_thread() || !local(life.hunter).is_some_and(|h|
        unsafe { h.is_alive() })
    {
        return false;
    }
    for field in [HEAT_TIMER, DASH_JUICE_TIMER, STAMINA_MELODY_TIMER] {
        unsafe { ((life.hunter + field) as *mut f32).write(0.0) };
    }
    true
}

// Both GU consumers receive the value after the existing native modifiers.
// Positive recovery at the signed stamina boundary is unchanged.
pub(crate) fn adjust_stamina_cost(request: f32) -> f32 {
    if request.is_finite() && request < 0.0 { request * 2.0 } else { request }
}

pub(crate) fn adjust_max_decay(request: f32) -> f32 {
    if request.is_finite() && request > 0.0 { request * 2.0 } else { request }
}

const MAX_DECAY_SITE: u32 = 0x2a5b88;
static MAX_DECAY_ACTIVE: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(0);

extern "C" fn max_decay(bits: u32, hunter: u32) -> u64 {
    let callback = MAX_DECAY_ACTIVE.load(core::sync::atomic::Ordering::Acquire);
    let adjusted = if callback != 0 && mhgu_sdk::service::on_game_thread()
        && unsafe { core::mem::transmute::<usize, fn(u32) -> bool>(callback) }(hunter)
    {
        adjust_max_decay(f32::from_bits(bits)).to_bits()
    } else {
        bits
    };
    let resume = forge::mem::text_addr() + MAX_DECAY_SITE + 8;
    u64::from(adjusted) | (u64::from(resume) << 32)
}

// GU 2A59E0 has finished all environment and skill adjustments. s0 is
// the positive countdown debit, before the native reset and cap clamp.
#[unsafe(naked)]
unsafe extern "C" fn max_decay_commit() {
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "vmov r0,s0",
        "mov r1,r4",
        "bl {adjust}",
        "mov r12,r1",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d0-d7}}",
        "vmov s0,r0",
        "mov r0,r4",
        "mov r1,r5",
        "ldr r2,[sp,#8]",
        "ldr r3,[sp,#12]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "add sp,sp,#16",
        "pop {{r12,pc}}",
        adjust = sym max_decay,
    )
}

pub(crate) fn install_max_decay(active: fn(u32) -> bool) -> bool {
    use core::sync::atomic::Ordering;
    if !mhgu_sdk::service::on_game_thread() {
        return false;
    }
    let current = MAX_DECAY_ACTIVE.load(Ordering::Acquire);
    if current != 0 {
        return current == active as usize;
    }
    let site = forge::mem::text_addr() + MAX_DECAY_SITE;
    if unsafe { (site as *const [u32; 2]).read() } != [0xe1a00004, 0xe1a01005] {
        return false;
    }
    let mut original = core::ptr::null();
    let hook = unsafe {
        forge::sys::hook::forge_hook_create(site as _, max_decay_commit as _, &mut original)
    };
    if hook.target.is_null() || hook.original.is_null() || hook.detour.is_null() {
        return false;
    }
    MAX_DECAY_ACTIVE.store(active as usize, Ordering::Release);
    true
}
