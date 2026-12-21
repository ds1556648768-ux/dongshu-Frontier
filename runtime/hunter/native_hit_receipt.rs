//! Read-only extension of FHR's pending, settlement and recoil callbacks.
use crate::{hit_receipt::{self, Action, Api, ContactPose, Listener, Recoil, Report}, *};

pub(super) const TRACK: u32 = u32::from_le_bytes(*b"NHIT");

#[derive(Clone, Copy)]
struct Watch {
    quest: u32,
    owner_epoch: u32,
    callback: Listener,
}

#[derive(Clone, Copy)]
struct Pending {
    life: Life,
    owner: u32,
    raw: u32,
    row: u32,
    generation: u32,
    hde: u32,
    hts: u32,
    serial: u32,
    cursor: u8,
    pose: ContactPose,
}

pub(super) struct Scope {
    hit: Pending,
    report: Report,
}

static WATCH: Shared<BTreeMap<(u32,u32),Watch>> = Shared::new(BTreeMap::new());
static WAIT: Shared<BTreeMap<u32,Pending>> = Shared::new(BTreeMap::new());
static ACTIVE: Shared<Option<Scope>> = Shared::new(None);

fn managed(id: Life) -> bool {
    independent::SESSION.with(|s| {
        s.players.get(&id.hunter).is_some_and(|p| p.managed && p.life == id)
    })
}

extern "C" fn watch(quest: u32, owner: u32, owner_epoch: u32, row: u32, callback: Listener) -> bool {
    if !mhgu_sdk::service::on_game_thread() || quest == 0 || owner == 0 || owner_epoch == 0 ||
        row > u16::MAX.into() || !independent::is_current_quest(quest) {
        return false
    }
    WATCH.with(|w| {
        if let Some(old) = w.get(&(owner,row)) {
            return old.quest == quest && old.owner_epoch == owner_epoch &&
                core::ptr::fn_addr_eq(old.callback,callback)
        }
        if !super::register(owner,row,TRACK,1) {
            return false
        }
        w.insert((owner,row),Watch{quest,owner_epoch,callback});
        true
    })
}

extern "C" fn contact(life: &Life, owner: u32, serial: u32, pose: &ContactPose) -> bool {
    if !mhgu_sdk::service::on_game_thread() || !managed(*life) {
        return false
    }
    let h = life.hunter;
    WAIT.with(|q| { q.remove(&h); });
    if !unsafe { Hunter::from_raw(h) }.is_some_and(|v| v.is_quest() && unsafe { v.is_alive() }) {
        return false
    }
    let cursor = unsafe { read::<u8>(h,12776) };
    if cursor >= 20 || unsafe { read::<u8>(h,12768) } == 0 ||
        u32::from(unsafe { read::<u16>(h,12778+2*u32::from((cursor+19)%20)) }) != serial {
        return false
    }
    let Some((raw,row,generation,hde,hts)) = OWNERS.with(|all| {
        let mut entries = all.get(&owner)?.live.iter().filter(|(_,v)| v.0 == serial);
        let (&raw,&(_,row,generation,hde,hts)) = entries.next()?;
        entries.next().is_none().then_some((raw,row,generation,hde,hts))
    }) else { return false };
    if generation == 0 ||
        !WATCH.with(|w| w.get(&(owner,row)).is_some_and(|x| x.quest == life.quest)) {
        return false
    }
    WAIT.with(|q| q.insert(h, Pending { life:*life,owner,raw,row,generation,hde,hts,serial,cursor,pose:*pose }));
    super::queue(owner,h,serial,Some(*life));
    true
}

fn source(hit: &Pending) -> Option<Watch> {
    if !managed(hit.life) || !OWNERS.with(|all| {
        all.get(&hit.owner).and_then(|o| o.live.get(&hit.raw))
            == Some(&(hit.serial,hit.row,hit.generation,hit.hde,hit.hts))
    }) {
        return None
    }
    WATCH.with(|w| w.get(&(hit.owner,hit.row)).copied().filter(|x| x.quest == hit.life.quest))
}

fn action_snapshot(hunter:Hunter<'_>) -> Action {
    let h = hunter.actor_address();
    let (group,slot) = hunter.current_action();
    Action { group,slot,motion:hunter.character().packed_motion(),
        phase:unsafe { action::phase(h) },waiting:unsafe { action::waiting_to_start(h) } as u8 }
}

pub(super) fn begin(h:u32,cursor:u8,serial:u32) -> Option<Scope> {
    let scope = WAIT.with(|q| q.remove(&h)).and_then(|hit| {
        if hit.serial != serial || hit.cursor != cursor {
            return None
        }
        let watch = source(&hit)?;
        let a = unsafe { Hunter::from_raw(h) }.filter(|v| v.is_quest())?;
        Some(Scope { hit, report: Report {
            life:hit.life,owner:hit.owner,owner_epoch:watch.owner_epoch,row:hit.row,
            serial,attack_generation:hit.generation,native_result:0,pose:hit.pose,flags:0,
            evade_before:unsafe { a.evade_invulnerability_remaining() },
            hp_before:unsafe { read(h,5078) },hp_after:0,
            before:action_snapshot(a),after:Action::default(),recoil:Recoil::default(),
        } })
    });
    ACTIVE.with(|s| core::mem::replace(s,scope))
}

pub(super) fn recoil(h:u32,yaw:u32,kind:u32,result:u32) {
    ACTIVE.with(|s| {
        if let Some(scope) = s.as_mut().filter(|s| s.hit.life.hunter == h) {
            let count = scope.report.recoil.count.saturating_add(1);
            scope.report.recoil = Recoil {count,kind,yaw,result};
        }
    });
}

pub(super) fn finish(previous:Option<Scope>,event:&Event) {
    let Some(Scope { hit,mut report }) = ACTIVE.with(|s| core::mem::replace(s,previous)) else { return };
    let Some(w) = source(&hit).filter(|w| w.owner_epoch == report.owner_epoch) else { return };
    if event.hunter != hit.life.hunter || event.serial != hit.serial ||
        (event.owner,event.raw,event.generation) != (hit.owner,hit.raw,hit.generation) {
        return
    }
    let h = hit.life.hunter;
    let Some(hunter) = (unsafe { Hunter::from_raw(h) }).filter(|v| v.is_quest()) else { return };
    report.native_result = event.result;
    report.flags = event.flags;
    report.hp_after = unsafe { read(h,5078) };
    report.after = action_snapshot(hunter);
    (w.callback)(&report);
}

pub(super) fn forget_hunter(h:u32) {
    WAIT.with(|q| { q.remove(&h); });
}

pub(super) fn retire(owner:u32) {
    WATCH.with(|w| w.retain(|&(actor,_),_| actor != owner));
    WAIT.with(|q| q.retain(|_,v| v.owner != owner));
}

pub(super) fn reset() {
    WATCH.with(|w| w.clear());
    WAIT.with(|q| q.clear());
}

static API: Api = Api {watch,contact};
pub(super) fn publish() {
    if !unsafe { mhgu_sdk::service::publish(hit_receipt::NAME,hit_receipt::MAGIC,&API) } {
        forge::log::prelude::error!("FNH1 service publication failed");
    }
}
