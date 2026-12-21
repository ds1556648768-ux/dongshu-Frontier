//! GU runtime binding for the enhanced-blast policy.
use super::*;
use super::enhanced_blast::{self as policy, Input, Outcome, Run};

const REACTION: u32 = 0x2ef4a0;
const EVASION: u32 = 0x2a645c;
static READY: AtomicBool = AtomicBool::new(false);
static mut ORIGINAL_EVASION: *const core::ffi::c_void = core::ptr::null();

#[derive(Clone, Copy)]
pub(crate) struct HitScope {
    receipt: Receipt,
    before: i16,
    reaction: Option<u32>,
}
static HIT: Shared<Option<HitScope>> = Shared::new(None);

fn current(hunter: u32) -> Option<Run> {
    if !mhgu_sdk::service::on_game_thread() {
        return None;
    }
    SESSION.with(|session| session.players.get(&hunter).filter(|p| p.managed)?.clock.blast)
}

pub(super) fn presentation_elapsed(hunter: u32) -> Option<u32> {
    let run = current(hunter)?;
    // An ordinary native blast acquired later retains its own presentation.
    (unsafe { read::<i16>(hunter, 10464) } <= 0).then(|| run.elapsed())
}

pub(crate) fn stock_protection(life: Life) -> Option<Protection> {
    policy::stock_protection(life)
}

pub(crate) fn start(life: Life, mut receipt: Receipt, proof: &Protection) -> u32 {
    if proof.resistance != 0 {
        return EFFECT_REJECTED;
    }
    let Some(native) = stock_protection(life) else { return EFFECT_NO_DRIVER };
    if native.blocked != 0 || native.slot_available != 1 {
        return EFFECT_REJECTED;
    }
    if !install() || !cure::native_item_receipts_ready() {
        return EFFECT_NO_DRIVER;
    }
    blast_presentation::install();
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&life.hunter)
            .filter(|p| p.managed && p.life == life) else { return EFFECT_REJECTED };
        if let Some(run) = player.clock.blast.as_mut() {
            run.refresh();
            return EFFECT_REFRESHED;
        }
        receipt.event.phase = APPLIED;
        player.clock.blast = Some(Run::new(receipt));
        player.active.insert(ENHANCED_BLAST, receipt);
        EFFECT_STARTED
    })
}

pub(crate) fn remove(life: Life) -> bool {
    SESSION.with(|session| {
        let Some(player) = session.players.get_mut(&life.hunter).filter(|p| p.life == life)
        else { return false };
        player.clock.blast = None;
        player.active.remove(&ENHANCED_BLAST).is_some()
    })
}

fn settle(life: Life, input: Input) {
    let clock_step = u32::from(matches!(input, Input::ClockStep));
    let settlement = SESSION.with(|session| {
        let player = session.players.get_mut(&life.hunter).filter(|p| p.managed && p.life == life)?;
        let elapsed = player.clock.blast.as_ref()?.elapsed();
        let outcome = Run::settle(&mut player.clock.blast, life, input)?;
        if !matches!(outcome, Outcome::Active) {
            player.active.remove(&ENHANCED_BLAST);
        }
        Some((elapsed, outcome))
    });
    if let Some((elapsed, Outcome::Detonate { receipt, damage })) = settlement {
        blast_presentation::detonate(life);
        pay(life.hunter, life, receipt, ENHANCED_BLAST, elapsed + clock_step, damage);
    }
}

pub(super) fn step(life: Life) {
    if !unsafe { mhgu_sdk::combat::melee::hitstop_active(life.hunter) } {
        settle(life, Input::ClockStep);
    }
}

pub(crate) fn begin_hit(hunter: u32, pending: bool) -> Option<HitScope> {
    let scope = pending.then(|| current(hunter)).flatten().map(|run| HitScope {
        receipt: run.receipt,
        before: unsafe { read(hunter, 5078) },
        reaction: None,
    });
    HIT.with(|slot| core::mem::replace(slot, scope))
}

pub(crate) fn finish_hit(previous: Option<HitScope>, guarded: bool) {
    let found = HIT.with(|slot| core::mem::replace(slot, previous));
    let Some(scope) = found else { return };
    if guarded || !scope.reaction.is_some_and(policy::reaction_detonates) {
        return;
    }
    let life = scope.receipt.life;
    let hunter = life.hunter;
    let after: i16 = unsafe { read(hunter, 5078) };
    if after > 0 && after < scope.before && health_ready(hunter) && same_run(scope.receipt) {
        settle(life, Input::ConfirmedKnockback);
    }
}

pub(super) fn deodorant_candidate(
    hunter: u32, item: u32, return_pc: u32, amount: i32, mode: u32, flag: u32,
) -> Option<Receipt> {
    let run = current(hunter)?;
    let actor = local(hunter).filter(|a| unsafe { a.is_alive() })?;
    let selected = unsafe { read(hunter, 9504) };
    policy::deodorant_debit(item, selected, actor.current_action(), return_pc, amount, mode, flag)
        .then_some(run.receipt)
}

fn same_run(receipt: Receipt) -> bool {
    current(receipt.life.hunter).is_some_and(|run| run.receipt.life == receipt.life
        && run.receipt.event.owner == receipt.event.owner
        && run.receipt.event.generation == receipt.event.generation
        && run.receipt.event.serial == receipt.event.serial)
}

pub(super) fn deodorant_committed(receipt: Receipt, before: i32, after: i32, result: i32) {
    let life = receipt.life;
    if !policy::deodorant_consumed(before, after, result)
        || !health_ready(life.hunter)
        || !same_run(receipt) {
        return;
    }
    settle(life, Input::ConsumedDeodorant);
}

unsafe extern "C" fn evasion(hunter: u32, kind: u32) -> u32 {
    let original: unsafe extern "C" fn(u32, u32) -> u32 = unsafe {
        core::mem::transmute(ORIGINAL_EVASION)
    };
    let result = unsafe { original(hunter, kind) };
    if let Some(run) = current(hunter)
        && let Some(input) = policy::evasion_input(kind)
        && health_ready(hunter) {
        settle(run.receipt.life, input);
    }
    result
}

extern "C" fn observe_reaction(hunter: u32, reaction: u32) -> u32 {
    if mhgu_sdk::service::on_game_thread() {
        HIT.with(|slot| {
            if let Some(scope) = slot.as_mut().filter(|scope| scope.receipt.life.hunter == hunter) {
                scope.reaction = Some(reaction);
            }
        });
    }
    forge::mem::text_addr() + REACTION + 8
}

#[unsafe(naked)]
unsafe extern "C" fn reaction() {
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "vmrs r2,fpscr",
        "mrs r3,apsr",
        "push {{r2,r3}}",
        "mov r0,r9",
        "mov r1,r7",
        "bl {observe}",
        "mov r12,r0",
        "pop {{r2,r3}}",
        "vmsr fpscr,r2",
        "msr APSR_nzcvq,r3",
        "vpop {{d0-d7}}",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "ldr r0,[sp]",
        "cmp r6,#1",
        "ldrshge r0,[r8]",
        "str r0,[sp]",
        "pop {{r0-r3,r12,pc}}",
        observe = sym observe_reaction,
    )
}

fn install() -> bool {
    if READY.load(Ordering::Acquire) {
        return true;
    }
    let base = forge::mem::text_addr();
    if unsafe { ((base + REACTION) as *const [u32; 2]).read() } != [0xe3560001, 0xa1d800f0]
        || unsafe { ((base + EVASION) as *const [u32; 2]).read() } != [0xe92d4830, 0xed2d8b02] {
        return false;
    }
    let good = |hook: forge::sys::hook::Hook| {
        !hook.target.is_null() && !hook.original.is_null() && !hook.detour.is_null()
    };
    let mut original = core::ptr::null();
    let observed = unsafe {
        forge::sys::hook::forge_hook_create((base + REACTION) as _, reaction as _, &mut original)
    };
    if !good(observed) {
        return false;
    }
    let evaded = unsafe {
        forge::sys::hook::forge_hook_create((base + EVASION) as _, evasion as _, &raw mut ORIGINAL_EVASION)
    };
    let ready = good(evaded) && unsafe { !ORIGINAL_EVASION.is_null() };
    READY.store(ready, Ordering::Release);
    ready
}
