//! Reusable Frontier crystal progression, driven only by an actual hunter-action owner.
use crate::bindings::{hunter as fhr, crystal::{Policy,Provider,EFFECT}};
use mhgu_sdk::{hunter::Hunter, sync::Shared, weapon::style::action};
use core::ffi::CStr;

const SERVICE: &CStr = c"dongshu::FrontierCrystalV1";
const MAGIC: u32 = u32::from_le_bytes(*b"FHC1");
const ENTER: u32 = 0x20040;
const ESCAPE: u32 = 0x20041;
const HOLD_A: u32 = 0x20042;
const HOLD_B: u32 = 0x20043;
const TIMEOUT: u32 = 0x20045;

const WAITING: u32 = 1;
const ACTIVE: u32 = 2;
const RELEASED: u32 = 3;
const RESTRICTED: u32 = 1;
const NATIVE_CLOCK: u32 = 2;
const NATIVE_ESCAPE: u32 = 4;
const ENTER_ACK: u32 = 8; // The owner observed actual entry of source equivalent 2:40.

fn provider() -> Option<&'static Provider> {
    unsafe { mhgu_sdk::service::find_on_game_thread(SERVICE, MAGIC) }
}
pub fn ready() -> bool {
    provider().is_some() && fhr::crystal_binding().is_some()
}

pub fn probe(l: &fhr::Life, e: &fhr::Event, r: &fhr::Rule, policy: &Policy) -> fhr::Protection {
    if r.effect != EFFECT || e.hunter != l.hunter || e.owner == 0 {
        return fhr::Protection::default();
    }
    provider().map_or_else(fhr::Protection::default, |p| (p.probe)(l, e, r, policy))
}
pub fn review(r: &fhr::Receipt, s: &fhr::Protection, policy: &Policy) -> bool {
    r.rule.effect == EFFECT && r.life == s.life && r.event.hunter == r.life.hunter
        && s.confirmed == 1 && s.blocked == 0 && s.slot_available == 1
        && r.event.flags & fhr::GUARD == 0 && r.hp_before > r.hp_after && r.hp_after > 0
        && provider().is_some_and(|p| (p.qualify)(r, s, policy))
}

#[derive(Clone, Copy)]
struct Crystal {
    life: fhr::Life,
    token: u32,
    release: Option<(u32, u16)>,
    entered: bool,
}
#[derive(Clone, Copy)]
struct Pending {
    hit: fhr::Receipt,
    area: u8,
    action: (u16, u16),
    packed: u16,
    sample: f32,
    forced_after_hit: bool,
    last_hold_step: Option<u64>,
}
static QUEUED: Shared<Option<Pending>> = Shared::new(None);
static CURRENT: Shared<Option<Crystal>> = Shared::new(None);

pub extern "C" fn report(r: &fhr::Receipt, _: &fhr::Protection) {
    // Queue only: do not mutate the hunter, call the actuator or re-enter FHS here.
    // RETAINED does not reset the original entry clock/escape progress.
    if r.rule.effect != EFFECT || r.event.phase != fhr::APPLIED { return; }
    let Some(h) = unsafe { Hunter::local() }
        .filter(|h| h.actor_address() == r.life.hunter && h.is_quest() && unsafe { h.is_alive() })
    else { return; };
    let native = h.current_action();
    // FHR AFTER records the native action after this same physical hit.
    if (u32::from(native.0), u32::from(native.1)) != (r.event.group, r.event.slot) {
        return;
    }
    let pose = h.character();
    let pending = Pending {
        hit: *r, area: h.area(), action: native, packed: pose.packed_motion(),
        sample: pose.motion_sample(),
        forced_after_hit: unsafe { action::forced(r.life.hunter) },
        last_hold_step: None,
    };
    QUEUED.with(|v| *v = Some(pending));
}

fn terminal_packed(life: fhr::Life, release: u32,original:bool) -> Option<u16> {
    let h = unsafe { Hunter::local() }
        .filter(|h| h.actor_address() == life.hunter && h.is_quest() && unsafe { h.is_alive() })
        .filter(|h| fhr::lifecycle().is_some_and(|l| (l.current)(life.quest, h.actor_address()) == life))?;
    if !matches!(release, ESCAPE | TIMEOUT) { return None; }
    if original
    {
        let _ = h; // Validated the live local actor; FCO resolves its private bank.
        let api = fhr::original_crystal()?;
        let packed = (api.terminal_packed)(&life, release == TIMEOUT);
        (packed != u16::MAX).then_some(packed)
    }
    else
    { Some(h.character().packed_motion()) }
}

pub fn clear(life: fhr::Life) {
    QUEUED.with(|v| { if v.is_some_and(|r| r.hit.life == life) { *v = None; } });
    if let Some(c) = CURRENT.with(|v| if v.is_some_and(|c| c.life == life) { v.take() } else { None })
        && let Some(p) = provider() {
        (p.clear)(&life, c.token);
    }
    if let Some(bus) = fhr::states() { (bus.remove)(&life, EFFECT); }
}

pub fn update(step: &fhr::HunterStep, policy: &Policy,original:bool,complete:impl FnOnce(&fhr::CrystalCompletion)) {
    let life = step.life;
    let (Some(bus), Some(p)) = (fhr::states(), provider()) else { clear(life); return };
    if !(bus.active)(&life, EFFECT) { clear(life); return; }

    let mut c = if let Some(c) = CURRENT.with(|v| *v).filter(|c| c.life == life) {
        c
    } else {
        let Some(mut pending) = QUEUED.with(|v| {
            if v.is_some_and(|r| r.hit.life == life) { v.take() } else { None }
        }) else { clear(life); return; };
        let Some(h) = unsafe { Hunter::local() }
            .filter(|h| h.actor_address() == life.hunter && h.is_quest() && unsafe { h.is_alive() })
        else { clear(life); return; };
        if step.area != pending.area || h.area() != pending.area || step.restrained != 0 {
            clear(life);
            return;
        }
        // A higher-priority native action may still control this hunter just
        // after the genuine FHR settlement. Defer only while the very same
        // post-hit action+motion still advances and FHT steps remain adjacent.
        // A different/restarted motion, end still forced, or a different
        // restraint never turns into a late application.
        if pending.forced_after_hit || step.forced != 0 {
            let pose = h.character();
            let sample = pose.motion_sample();
            let same = pending.forced_after_hit
                && (step.group, step.slot) == pending.action
                && h.current_action() == pending.action
                && pose.packed_motion() == pending.packed
                && sample.is_finite() && sample >= pending.sample
                && pending.last_hold_step.is_none_or(|last| last.checked_add(1) == Some(step.tick));
            if !same {
                clear(life);
                return;
            }
            if step.forced != 0 {
                if pose.motion_ended()
                    || pending.last_hold_step.is_some() && sample <= pending.sample
                {
                    clear(life);
                    return;
                }
                pending.sample = sample;
                pending.last_hold_step = Some(step.tick);
                QUEUED.with(|v| *v = Some(pending));
                return;
            }
        }
        let token = (p.enter)(&pending.hit, policy);
        if token == 0 { clear(life); return; }
        let c = Crystal { life, token, release: None, entered: false };
        CURRENT.with(|v| *v = Some(c));
        c
    };
    let o = (p.observe)(&life, c.token);
    if o.life != life || o.token != c.token {
        clear(life);
        return;
    }
    if o.phase == RELEASED {
        // A completed native exit must refer to our accepted recovery and
        // to its exact terminal clip. For original timeout that means stand
        // after genuine landing, not the first airborne clip.
        if let Some((action, packed)) = c.release
            && o.action == action && let Some(bus) = fhr::crystal_binding()
        {
            let mut receipt = fhr::CrystalCompletion::default();
            if (bus.completed)(&life, &mut receipt)
                && receipt.life == life && receipt.token == c.token
                && receipt.action == action && receipt.packed == packed
            {
                complete(&receipt);
            }
        }
        clear(life);
        return;
    }
    // A submitted start has no implied lock or input/clock advancement.
    if o.phase == WAITING && !c.entered { return; }
    if o.phase != ACTIVE { clear(life); return; }
    if let Some((action, _)) = c.release {
        if o.action != action { clear(life); }
        // Starting recovery is not completion. Never submit twice.
        return;
    }
    const REQUIRED: u32 = RESTRICTED | NATIVE_CLOCK | NATIVE_ESCAPE | ENTER_ACK;
    if !matches!(o.action, ENTER | HOLD_A | HOLD_B) || o.evidence & REQUIRED != REQUIRED {
        clear(life);
        return;
    }
    c.entered = true;
    let escaped = o.progress >= policy.escape_threshold;
    let elapsed = o.remaining == 0;
    let action = match (escaped, elapsed) {
        (true, false) => ESCAPE,
        (false, true) => TIMEOUT,
        (true, true) if o.tie_action == ESCAPE => ESCAPE,
        (true, true) => { clear(life); return; } // Incompatible owner contract.
        (false, false) => 0,
    };
    if action != 0 && (p.release)(&life, c.token, action) {
        let Some(packed) = terminal_packed(life, action, original) else { clear(life); return };
        c.release = Some((action, packed));
    }
    CURRENT.with(|v| *v = Some(c));
}
