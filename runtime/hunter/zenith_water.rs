//! Ordinary Zenith water branch, applied at GU's stamina settlement boundary.
use super::*;
use super::independent::{SESSION, status_guard::{WATER_DURATION, WATER_RESISTANCE}};
use core::sync::atomic::{AtomicBool, Ordering};

const RECOVERY_COMMIT: u32 = 0x2a3f6c;
const STAMINA: u32 = 5088;
const WAIVERS: [u32; 2] = [10500, 10768];
// The original cap is 450 and the normal refill is 300. GU uses 900 and 600.
const GU_TO_SOURCE_FIXED: f32 = 2048.0;
const INITIAL_COST: f32 = 200.0;
const WAIVER_CUT: f32 = 36_000.0;
static READY: AtomicBool = AtomicBool::new(false);

#[cfg(feature="world-freeze")]
const STAMINA_ENTRY: u32 = 0x2a3e50;
#[cfg(feature="world-freeze")]
static ICE_DEBIT: Shared<Option<(u32,u32)>> = Shared::new(None);

#[cfg(feature="world-freeze")]
pub(super) fn ice_debit_ready() -> bool {
    let addr = forge::mem::text_addr() + STAMINA_ENTRY;
    unsafe { (addr as *const [u32;2]).read() == [0xe92d4830,0xed2d8b02] }
}

#[cfg(feature="world-freeze")]
#[unsafe(naked)]
unsafe extern "C" fn native_ice_debit(_: u32, _: u32, _: u32) {
    core::arch::naked_asm!("vmov s0,r1", "mov r1,#1", "bx r2");
}

#[cfg(feature="world-freeze")]
pub(super) fn passive_ice_debit(life: Life, amount: f32) {
    let bits = amount.to_bits();
    let previous = ICE_DEBIT.with(|slot| slot.replace((life.hunter,bits)));
    // The source penalty 8182A8AE is independent of action costs. Use GU's
    // common live clamp in mode 1, without the action-only 2A5CE4 refund.
    unsafe { native_ice_debit(life.hunter,bits,forge::mem::text_addr()+STAMINA_ENTRY) };
    ICE_DEBIT.with(|slot| *slot=previous);
}


pub(crate) struct Run {
    steps: u16,
    eighths: u8,
}

pub(crate) fn start(id: Life, mut receipt: Receipt, proof: &Protection) -> u32 {
    if proof.environment != WATER_STANDARD || proof.resistance >= WATER_RESISTANCE {
        return EFFECT_REJECTED;
    }
    if !local(id.hunter).is_some_and(|hunter| unsafe { hunter.is_alive() }) {
        return EFFECT_REJECTED;
    }
    let current = unsafe { read::<f32>(id.hunter, STAMINA) };
    let [juice, melody] = WAIVERS.map(|field| unsafe { read::<f32>(id.hunter, field) });
    if !current.is_finite() || current < 0.0 || !juice.is_finite() || !melody.is_finite() {
        return EFFECT_NO_DRIVER;
    }
    if !install() {
        return EFFECT_NO_DRIVER;
    }
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&id.hunter)
            .filter(|player| player.life == id && player.managed) else { return EFFECT_REJECTED };
        for (field, value) in WAIVERS.into_iter().zip([juice, melody]) {
            if value > 0.0 {
                unsafe { ((id.hunter + field) as *mut f32).write((value - WAIVER_CUT).max(0.0)) };
            }
        }
        if player.clock.water.is_some() {
            return EFFECT_RETAINED;
        }
        unsafe { ((id.hunter + STAMINA) as *mut f32).write((current - INITIAL_COST).max(0.0)) };
        player.clock.water = Some(Run { steps: WATER_DURATION, eighths: 0 });
        receipt.event.phase = APPLIED;
        player.active.insert(ZENITH_WATER, receipt);
        EFFECT_STARTED
    })
}

pub(super) fn step(id: Life) {
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&id.hunter)
            .filter(|player| player.life == id && player.managed) else { return };
        let Some(run) = player.clock.water.as_mut() else { return };
        run.steps -= 1;
        if run.steps == 0 {
            player.clock.water = None;
            player.active.remove(&ZENITH_WATER);
        }
    });
}

// 816AF882 keeps the fractional part of the scaled Q12 request. For a factor
// of 1/8 the carry is exactly an integer count of eighths of one Q12 unit.
const fn recovery(fixed: u32, carry: &mut u8) -> u32 {
    let sum = fixed as u64 + *carry as u64;
    *carry = (sum % 8) as u8;
    (sum / 8) as u32
}

const _: () = {
    let mut carry = 0;
    assert!(recovery(4096, &mut carry) == 512 && carry == 0);
    assert!(recovery(3, &mut carry) == 0 && carry == 3);
    assert!(recovery(5, &mut carry) == 1 && carry == 0);
};

extern "C" fn adjust(bits: u32, hunter: u32) -> u64 {
    let resume = u64::from(forge::mem::text_addr() + RECOVERY_COMMIT + 8) << 32;
    #[cfg(feature="world-freeze")]
    if mhgu_sdk::service::on_game_thread() && let Some((_,raw)) = ICE_DEBIT.with(|slot|
        slot.filter(|(owner,_)| *owner==hunter)) {
        return u64::from(raw) | resume;
    }
    let amount = f32::from_bits(bits);
    let adjusted = if amount > 0.0 && amount.is_finite() &&
        mhgu_sdk::service::on_game_thread() && local(hunter).is_some_and(|a| unsafe { a.is_alive() }) {
        SESSION.with(|session| {
            let Some(player) = session.players.get_mut(&hunter).filter(|p| p.managed)
                else { return bits };
            #[cfg(feature="world-freeze")]
            if zenith_ice_runtime::blocks_recovery(&player.clock) { return 0; }
            let Some(run) = player.clock.water.as_mut() else { return bits };
            let fixed = (amount * GU_TO_SOURCE_FIXED) as u32;
            (recovery(fixed, &mut run.eighths) as f32 / GU_TO_SOURCE_FIXED).to_bits()
        })
    } else if amount < 0.0 && frost_runtime::active(hunter) {
        frostbite_native::adjust_stamina_cost(amount).to_bits()
    } else { bits };
    u64::from(adjusted) | resume
}

// At 2A3F6C s16 is the signed request after continuous delta. Replay the
// displaced MOVW and zero load, then allow GU to add and clamp as usual.
#[unsafe(naked)]
unsafe extern "C" fn commit() {
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "vmov r0,s16",
        "mov r1,r4",
        "bl {adjust}",
        "mov r12,r1",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d0-d7}}",
        "vmov s16,r0",
        "movw r0,#0x13e0",
        "mov r1,#0",
        "vmov s2,r1",
        "ldr r1,[sp,#4]",
        "ldr r2,[sp,#8]",
        "ldr r3,[sp,#12]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "add sp,sp,#16",
        "pop {{r12,pc}}",
        adjust = sym adjust,
    )
}

pub(super) fn install() -> bool {
    if READY.load(Ordering::Acquire) {
        return true;
    }
    let at = forge::mem::text_addr() + RECOVERY_COMMIT;
    if unsafe { (at as *const [u32; 2]).read() } != [0xe30103e0, 0xed9f1a18] ||
        unsafe { ((at + 0x6c) as *const u32).read() } != 0 {
        return false;
    }
    let mut original = core::ptr::null();
    let link = unsafe { forge::sys::hook::forge_hook_create(at as _, commit as _, &mut original) };
    let ok = !link.target.is_null() && !link.original.is_null() && !link.detour.is_null();
    READY.store(ok, Ordering::Release);
    ok
}
