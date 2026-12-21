//! Shared DURF lifetime, native stamina, and consumed drink routing.
use super::*;
use super::{frostbite::Run, frostbite_native as native};
use mhgu_sdk::{monster::context::MonsterContext, scene::Scene};

const AFTER_DEBIT: u32 = 0x2fb098;
const FINISH_USE: u32 = 0x2fc6b0;
static READY: AtomicBool = AtomicBool::new(false);
static PAID: Shared<Option<(Receipt, u32)>> = Shared::new(None);

pub(crate) fn stock_protection(life: Life, dose: u32) -> Option<Protection> {
    (dose > 0 && dose <= i16::MAX as u32).then_some(Protection {
        life, confirmed: 1, slot_available: 1, protection_owner: life.hunter,
        environment: dose, ..Protection::default()
    })
}

pub(crate) fn ordinary_ice_compatibility(fact: &EffectFact) -> Option<Protection> {
    let Scene::Quest(quest) = Scene::current()? else { return None };
    if quest.number() != 11900132 ||
        unsafe { MonsterContext::from_raw(fact.event.owner) }?.kind().get() != 198 {
        return None;
    }
    let dose = match fact.event.row {
        1035..=1037 => 50,
        1022..=1027 | 1032..=1034 | 1038 => 10,
        _ => return None,
    };
    stock_protection(fact.life, dose)
}

fn current(hunter: u32) -> Option<Receipt> {
    if !mhgu_sdk::service::on_game_thread() || !local(hunter).is_some_and(|h| unsafe { h.is_alive() }) {
        return None;
    }
    SESSION.with(|s| {
        let p = s.players.get(&hunter).filter(|p| p.managed)?;
        let run = p.clock.frostbite.as_ref()?;
        run.active_for(p.life).then_some(run.receipt)
    })
}

pub(super) fn active(hunter: u32) -> bool {
    current(hunter).is_some()
}

pub(crate) fn start(life: Life, mut receipt: Receipt, proof: &Protection) -> u32 {
    receipt.event.phase = APPLIED;
    let Some(run) = Run::new(receipt, proof) else { return EFFECT_REJECTED };
    if !cure::native_item_receipts_ready() || !cure::native_drink_debit_ready() || !install() || !zenith_water::install() ||
        !native::install_max_decay(active) {
        return EFFECT_NO_DRIVER;
    }
    if !native::clear_preexisting_buffs(life) {
        return EFFECT_REJECTED;
    }
    SESSION.with(|s| {
        let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.managed && p.life == life)
        else { return EFFECT_REJECTED };
        let refreshed = p.clock.frostbite.replace(run).is_some();
        p.active.insert(FROSTBITE, receipt);
        if refreshed { EFFECT_REFRESHED } else { EFFECT_STARTED }
    })
}

pub(crate) fn remove(life: Life) -> bool {
    SESSION.with(|s| {
        let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
        else { return false };
        p.clock.frostbite = None;
        p.active.remove(&FROSTBITE).is_some()
    })
}

pub(super) fn step(life: Life) {
    SESSION.with(|s| {
        let Some(p) = s.players.get_mut(&life.hunter).filter(|p| p.life == life)
        else { return };
        if p.clock.frostbite.as_mut().is_some_and(Run::step) {
            p.clock.frostbite = None;
            p.active.remove(&FROSTBITE);
        }
    });
}

pub(super) fn candidate(h: u32, item: u32, pc: u32, amount: i32, mode: u32, flag: u32) -> Option<Receipt> {
    let receipt = current(h)?;
    native::cure_debit(item, unsafe { read(h, 9504) }, local(h)?.current_action(),
        pc, amount, mode, flag)?;
    Some(receipt)
}

pub(super) fn require_consumption(h: u32, item: u32) -> bool {
    candidate(h, item, AFTER_DEBIT, -1, 0, 0).is_some()
}

pub(super) fn committed(receipt: Receipt, item: u32, before: i32, after: i32, result: i32) {
    if native::item_consumed(before, after, result) {
        PAID.with(|slot| *slot = Some((receipt, item)));
    }
}

extern "C" fn finish(h: u32) -> u64 {
    let base = forge::mem::text_addr();
    if mhgu_sdk::service::on_game_thread() && let Some((paid, item)) = PAID.with(Option::take) &&
        paid.life.hunter == h && u32::from(unsafe { read::<u16>(h, 9504) }) == item &&
        current(h).is_some_and(|now| now.life == paid.life &&
            now.event.owner == paid.event.owner && now.event.serial == paid.event.serial &&
            now.event.generation == paid.event.generation) && remove(paid.life) {
        return u64::from(base + FINISH_USE) | (1 << 32);
    }
    u64::from(base + AFTER_DEBIT + 8)
}

#[unsafe(naked)]
unsafe extern "C" fn after_debit() {
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "mov r0,r7",
        "bl {finish}",
        "mov r12,r0",
        "cmp r1,#1",
        "moveq r5,#0",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d0-d7}}",
        "str r7,[sp]",
        "mov r1,#0xe8",
        "str r1,[sp,#4]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "pop {{r0-r3,r12,pc}}",
        finish = sym finish,
    )
}

fn install() -> bool {
    if READY.load(Ordering::Acquire) { return true; }
    let base = forge::mem::text_addr();
    let site = base + AFTER_DEBIT;
    if unsafe { (site as *const [u32; 2]).read() } != [0xe1a00007, 0xe3a010e8] ||
        unsafe { ((base + FINISH_USE) as *const [u32; 2]).read() } != [0xe1a00007, 0xe1a01005] {
        return false;
    }
    let mut original = core::ptr::null();
    let link = unsafe { forge::sys::hook::forge_hook_create(site as _, after_debit as _, &mut original) };
    let ready = !link.target.is_null() && !link.original.is_null() && !link.detour.is_null();
    READY.store(ready, Ordering::Release);
    ready
}
