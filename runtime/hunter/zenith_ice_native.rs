//! GU Ice XL uses the shared pose controller without Absolute Freeze outcomes.
use super::*;
use super::{absolute_freeze_native as native, absolute_freeze_presentation as presentation};

const NULBERRY: u32 = 305;
const DRINK_DEBIT_RETURN: u32 = 0x2fb098;
static PRESENTED: Shared<Option<Life>> = Shared::new(None);

pub(crate) fn hold(life: Life) -> u32 {
    let result = native::hold_ice(life);
    if result == EFFECT_STARTED {
        PRESENTED.with(|active| *active = Some(life));
        presentation::enter(life, 6, true);
    }
    result
}

pub(crate) fn held(life: Life) -> bool {
    native::held_ice(life)
}

pub(crate) fn held_step(life: Life, accelerated: bool) {
    if held(life) {
        presentation::held_step(life, accelerated);
    }
}

pub(crate) fn gameplay_edge(hunter: u32) -> bool { native::gameplay_edge(hunter) }

pub(crate) fn take_frozen_input(life: Life) -> bool { native::take_ice_input_edge(life) }

pub(crate) fn release(life: Life, shatter: bool) {
    PENDING_CURE.with(|slot| { slot.take_if(|receipt| receipt.life == life); });
    if PRESENTED.with(|active| active.take_if(|value| *value == life)).is_some() {
        presentation::release(life, shatter);
    }
    native::release_ice(life);
}

pub(crate) fn reset() {
    PENDING_CURE.with(|value| *value = None);
    if let Some(life) = PRESENTED.with(core::mem::take) {
        presentation::release(life, false);
        native::release_ice(life);
    }
}

pub(crate) fn nulberry_debit(
    item: u32, selected: u16, action: (u16, u16), return_pc: u32,
    amount: i32, mode: u32, flag: u32,
) -> bool {
    item == NULBERRY && item == u32::from(selected)
        && return_pc == DRINK_DEBIT_RETURN
        && matches!(action, (1, 85) | (1, 110) | (1, 340))
        && (amount, mode, flag) == (-1, 0, 0)
}


const NATIVE_FRIENDLY_ACCEPTED: u32 = 0x16bea0;
const ICE_KEY: u32 = u32::from_le_bytes(*b"ZICE");
static CURE_HOOK_READY: AtomicBool = AtomicBool::new(false);
static PENDING_CURE: Shared<Option<Receipt>> = Shared::new(None);

fn target(hunter: u32, sender: u32) -> Option<Receipt> {
    if !mhgu_sdk::service::on_game_thread() || hunter == sender || sender == 0 {
        return None;
    }
    let recipient = local(hunter).filter(|value| unsafe { value.is_alive() })?;
    let peer = unsafe { Hunter::from_raw(sender) }?;
    if !peer.is_quest() || !peer.visible_to(recipient) {
        return None;
    }
    SESSION.with(|session| {
        let player = session.players.get(&hunter).filter(|player| player.managed)?;
        player.active.get(&ICE_KEY).copied()
    })
}

pub(crate) fn clear_teammate_if_committed(life: Life) {
    let receipt = PENDING_CURE.with(|slot| slot.take_if(|receipt| receipt.life == life));
    let Some(receipt) = receipt else { return };
    let same = SESSION.with(|session| {
        session.players.get(&life.hunter).filter(|player| player.managed && player.life == life)
            .and_then(|player| player.active.get(&ICE_KEY))
            .is_some_and(|current| current.event.owner == receipt.event.owner
                && current.event.generation == receipt.event.generation
                && current.event.serial == receipt.event.serial)
    });
    if same {
        super::zenith_ice_runtime::clear_teammate(life);
    }
}

extern "C" fn friendly_contact(hunter: u32, hit: u32) -> u32 {
    // Here 178B00 has returned from the real native shape intersection.
    // Class zero and source one require a player body contact. Shells and
    // other independent contacts do not match this melee release route.
    if hunter != 0 && hit != 0 && mhgu_sdk::service::on_game_thread()
        && unsafe { read::<u8>(hit, 16) == 0 && read::<u8>(hit, 109) == 1
            && read::<u8>(hit, 181) & 4 == 0 && read::<u8>(hunter, 12768) != 0 }
    {
        let cursor = unsafe { read::<u8>(hunter, 12776) };
        if cursor < 20 && unsafe {
            read::<u16>(hunter, 12778 + 2 * u32::from((cursor + 19) % 20))
                == read::<u16>(hit, 52)
        } {
            let sender = unsafe { read::<u32>(hit, 12) };
            if let Some(receipt) = target(hunter, sender).filter(|receipt| held(receipt.life)) {
                PENDING_CURE.with(|slot| *slot = Some(receipt));
            }
        }
    }
    forge::mem::text_addr() + NATIVE_FRIENDLY_ACCEPTED + 8
}

#[unsafe(naked)]
unsafe extern "C" fn friendly_entry() {
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "mov r0,r4",
        "mov r1,r5",
        "bl {forward}",
        "mov r12,r0",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d0-d7}}",
        "ldrb r0,[r8,#1]",
        "mov r1,#0x8000",
        "ldr r2,[sp,#8]",
        "ldr r3,[sp,#12]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "add sp,sp,#16",
        "pop {{r12,pc}}",
        forward = sym friendly_contact,
    )
}

pub(crate) fn install_cures() {
    if !mhgu_sdk::service::on_game_thread() || CURE_HOOK_READY.load(Ordering::Acquire) {
        return;
    }
    let base = forge::mem::text_addr();
    let site = base + NATIVE_FRIENDLY_ACCEPTED;
    if unsafe { (site as *const [u32; 2]).read() } != [0xe5d80001, 0xe3a01902]
        || unsafe { read::<u32>(base, NATIVE_FRIENDLY_ACCEPTED - 4) } != 0xeb003317
    {
        return;
    }
    let mut original = core::ptr::null();
    let link = unsafe {
        forge::sys::hook::forge_hook_create(site as _, friendly_entry as _, &mut original)
    };
    CURE_HOOK_READY.store(
        !link.target.is_null() && !link.original.is_null() && !link.detour.is_null(),
        Ordering::Release,
    );
}
