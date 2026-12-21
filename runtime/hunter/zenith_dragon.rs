//! Dragon XL's source-step lifetime and real HP settlement extension.
use super::*;
use super::independent::{SESSION, status_guard::{
    DRAGON_DURATION as DURATION, DRAGON_RESISTANCE as RESISTANCE, DRAGON_SPECIAL_HP as SPECIAL_HP,
}};

use core::sync::atomic::{AtomicBool, Ordering};

const RECOVER_HP: u32 = 0x2a451c;
static mut ORIGINAL_RECOVERY: *const core::ffi::c_void = core::ptr::null();
const SPECIAL_LOWER: u16 = 408;
const SPECIAL_UPPER: u16 = 508;
const SOURCE_SPECIAL_ITEM: u16 = 4358;

pub(crate) struct Run {
    remaining: u16,
}

pub(super) struct RecoveryHost {
    playback: Option<DragonSpecialPlayback>,
    last_attempt: u32,
}

extern "C" fn bind(id: &Life, playback: Option<DragonSpecialPlayback>) -> bool {
    if !mhgu_sdk::service::on_game_thread() || !health_ready(id.hunter) {
        return false;
    }
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&id.hunter)
            .filter(|player| player.life == *id && player.managed) else { return false };
        let Some(host) = player.clock.dragon_recovery.as_mut() else {
            player.clock.dragon_recovery = Some(RecoveryHost { playback, last_attempt: 0 });
            return true;
        };
        match (host.playback, playback) {
            (None, _) => {
                host.playback = playback;
                true
            }
            (Some(current), Some(next)) => core::ptr::fn_addr_eq(current, next),
            (Some(_), None) => false,
        }
    })
}

pub(crate) fn start(id: Life, mut receipt: Receipt, proof: &Protection) -> u32 {
    if proof.environment != DRAGON_QUALIFIED || proof.resistance >= RESISTANCE {
        return EFFECT_REJECTED;
    }
    if !health_ready(id.hunter) {
        return EFFECT_NO_DRIVER;
    }
    let bound = SESSION.with(|session| {
        session.players.get(&id.hunter).is_some_and(|player|
            player.life == id && player.managed && player.clock.dragon_recovery.is_some())
    });
    if !bound {
        return EFFECT_NO_DRIVER;
    }
    install_native_recovery();
    install_native_full_recovery();
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&id.hunter)
            .filter(|player| player.life == id && player.managed) else { return EFFECT_REJECTED };
        if player.clock.dragon.is_some() {
            return EFFECT_RETAINED;
        }
        player.clock.dragon = Some(Run { remaining: DURATION });
        receipt.event.phase = APPLIED;
        player.active.insert(ZENITH_DRAGON, receipt);
        EFFECT_STARTED
    })
}

pub(super) fn step(id: Life) {
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&id.hunter)
            .filter(|player| player.life == id && player.managed) else { return };
        let Some(run) = player.clock.dragon.as_mut() else { return };
        run.remaining -= 1;
        if run.remaining == 0 {
            player.clock.dragon = None;
            player.active.remove(&ZENITH_DRAGON);
        }
    });
}

extern "C" fn blocks_recovery(id: &Life, requested: i32) -> bool {
    if requested <= 0 || !mhgu_sdk::service::on_game_thread()
        || !local(id.hunter).is_some_and(|hunter| unsafe { hunter.is_alive() })
    {
        return false;
    }
    SESSION.with(|session| {
        session.players.get(&id.hunter).is_some_and(|player| {
            player.life == *id && player.managed && player.clock.dragon.is_some()
        })
    })
}

fn blocks_native_recovery(hunter: u32, amount: i32) -> bool {
    if amount <= 0 || !mhgu_sdk::service::on_game_thread() {
        return false;
    }
    let life = SESSION.with(|session| {
        let player = session.players.get(&hunter)?;
        (player.managed && player.clock.dragon.is_some()).then_some(player.life)
    });
    life.is_some_and(|id| blocks_recovery(&id, amount))
}

// Ordinary item/team healing uses 2A4804, which calls this virtual with mode 0.
unsafe extern "C" fn recovery_entry(hunter: u32, amount: i32, mode: u32) -> i32 {
    if mode == 0 && blocks_native_recovery(hunter, amount) {
        return 0;
    }
    let original: unsafe extern "C" fn(u32, i32, u32) -> i32 =
        unsafe { core::mem::transmute(ORIGINAL_RECOVERY) };
    unsafe { original(hunter, amount, mode) }
}

fn install_native_recovery() {
    let address = forge::mem::text_addr() + RECOVER_HP;
    if unsafe { !ORIGINAL_RECOVERY.is_null() }
        || unsafe { (address as *const [u32; 2]).read() } != [0xe92d48f0, 0xe1a05002]
    {
        return;
    }
    unsafe {
        forge::sys::hook::forge_hook_create(address as _, recovery_entry as _, &raw mut ORIGINAL_RECOVERY);
    }
}

// 2FAFC4 consumes the item before these sites. Each replaces exactly the
// same RED read and HP write and keeps the rest of the item's native effect.
const FULL_RECOVERY_SITES: [(u32, unsafe extern "C" fn()); 5] = [
    (0x2fb844, full_recovery_0),
    (0x2fbfcc, full_recovery_1),
    (0x2fc508, full_recovery_2),
    (0x2fc540, full_recovery_3),
    (0x2fc758, full_recovery_4),
];
static FULL_RECOVERY_READY: AtomicBool = AtomicBool::new(false);

extern "C" fn store_full_recovery(hunter: u32, red: u16, next: u32) -> u32 {
    let hp = hunter + 5078;
    let amount = i32::from(red as i16) - i32::from(unsafe { (hp as *const i16).read() });
    if !blocks_native_recovery(hunter, amount) {
        unsafe { (hp as *mut u16).write(red) };
    }
    forge::mem::text_addr() + next
}

macro_rules! full_recovery {
    ($name:ident, $next:expr) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $name() {
            core::arch::naked_asm!(
                "push {{r0-r3,r12,lr}}",
                "vpush {{d0-d7}}",
                "vmrs r2,fpscr",
                "mrs r3,apsr",
                "push {{r2,r3}}",
                "ldrh r1,[r7,r0]",
                "str r1,[sp,#72]",
                "mov r0,r7",
                "movw r2,#{lo}",
                "movt r2,#{hi}",
                "bl {store}",
                "mov r12,r0",
                "pop {{r2,r3}}",
                "vmsr fpscr,r2",
                "msr APSR_nzcvq,r3",
                "vpop {{d0-d7}}",
                "ldr lr,[sp,#20]",
                "str r12,[sp,#20]",
                "pop {{r0-r3,r12,pc}}",
                lo = const ($next & 0xffff),
                hi = const ($next >> 16),
                store = sym store_full_recovery,
            )
        }
    }
}

full_recovery!(full_recovery_0, 0x2fb84c);
full_recovery!(full_recovery_1, 0x2fbfd4);
full_recovery!(full_recovery_2, 0x2fc510);
full_recovery!(full_recovery_3, 0x2fc548);
full_recovery!(full_recovery_4, 0x2fc760);

fn install_native_full_recovery() {
    let base = forge::mem::text_addr();
    if FULL_RECOVERY_READY.load(Ordering::Acquire) || FULL_RECOVERY_SITES.iter().any(|(site, _)| {
        (unsafe { ((base + site) as *const [u32; 2]).read() }) != [0xe19700b0, 0xe18700b1]
    }) {
        return;
    }
    for (site, detour) in FULL_RECOVERY_SITES {
        let mut original = core::ptr::null();
        let hook = unsafe { forge::sys::hook::forge_hook_create((base + site) as _, detour as _, &mut original) };
        if hook.target.is_null() || hook.original.is_null() || hook.detour.is_null() {
            return;
        }
    }
    FULL_RECOVERY_READY.store(true, Ordering::Release);
}

extern "C" fn special_item(id: &Life, source_item: u16) -> bool {
    source_item == SOURCE_SPECIAL_ITEM && blocks_recovery(id, 1)
}

extern "C" fn commit_special(id: &Life, attempt: u32) -> u32 {
    if !blocks_recovery(id, 1) {
        return 0;
    }
    let candidate = SESSION.with(|session| {
        let player = session.players.get(&id.hunter).filter(|player| player.life == *id)?;
        let host = player.clock.dragon_recovery.as_ref()?;
        if attempt <= host.last_attempt {
            return None;
        }
        Some((host.playback?, *player.active.get(&ZENITH_DRAGON)?))
    });
    let Some((playback, receipt)) = candidate else { return DRAGON_SPECIAL_BLOCKED };
    if !health_ready(id.hunter)
        || !playback(id, DRAGON_SPECIAL_READY, SPECIAL_LOWER, SPECIAL_UPPER)
    {
        return DRAGON_SPECIAL_BLOCKED;
    }

    let before = unsafe { read::<i16>(id.hunter, 5078) };
    if before <= 0 {
        return DRAGON_SPECIAL_BLOCKED;
    }
    let claimed = SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&id.hunter)
            .filter(|player| player.life == *id && player.clock.dragon.is_some()) else { return false };
        let Some(host) = player.clock.dragon_recovery.as_mut()
            .filter(|host| attempt > host.last_attempt) else { return false };
        host.last_attempt = attempt;
        true
    });
    if !claimed {
        return DRAGON_SPECIAL_BLOCKED;
    }
    let amount = SPECIAL_HP.min((before - 1) as u16);
    let paid = if amount == 0 {
        true
    } else {
        let native = native_debit(id.hunter, amount);
        if !local(id.hunter).is_some_and(|hunter| unsafe { hunter.is_alive() }) {
            return DRAGON_SPECIAL_BLOCKED;
        }
        let after = unsafe { read::<i16>(id.hunter, 5078) };
        let paid = after == before - amount as i16;
        SESSION.with(|session| {
            if let Some(player) = session.players.get_mut(&id.hunter)
                .filter(|player| player.life == *id && player.managed)
            {
                player.clock.last = Some(HealthReceipt {
                    life: *id, effect: ZENITH_DRAGON, owner: receipt.event.owner,
                    serial: attempt, generation: receipt.event.generation, step: 0,
                    before, after, native, paid: paid.into(),
                });
            }
        });
        paid
    };
    let played = blocks_recovery(id, 1)
        && playback(id, DRAGON_SPECIAL_PLAY, SPECIAL_LOWER, SPECIAL_UPPER);
    let hp_result = if paid { DRAGON_SPECIAL_HP_OK } else { 0 };
    let motion_result = if played { DRAGON_SPECIAL_PLAYED } else { 0 };
    DRAGON_SPECIAL_BLOCKED | hp_result | motion_result
}

static BUS: DragonRecoveryApi = DragonRecoveryApi { bind, blocks_recovery, special_item, commit_special };

pub(crate) fn publish() {
    if !unsafe { mhgu_sdk::service::publish(DRAGON_RECOVERY_NAME, DRAGON_RECOVERY_MAGIC, &BUS) } {
        forge::log::prelude::error!("FDR1 conflict");
    }
}
