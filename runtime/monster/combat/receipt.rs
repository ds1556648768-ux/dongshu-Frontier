//! Passive settlement receipts for content that has no custom status driver.
//! No owner registration, damage writes, or extra native hooks.
use crate::bindings::hunter as fhr;
use mhgu_sdk::{hunter::Hunter,sync::Shared};
extern crate alloc;
use self::alloc::collections::BTreeMap;
#[derive(Default)]
struct Receipts { pending:Option<(u32,u32)>, unguarded:u32, guarded:u32 }
static BY_OWNER:Shared<BTreeMap<u32,Receipts>>=Shared::new(BTreeMap::new());

pub(super) fn accepted(actor:u32,hunter:u32,serial:u16,api:&fhr::Api){
    let Some(local)=(unsafe{Hunter::local()}) else{return};
    if !local.is_quest() || local.actor_address()!=hunter{return}
    (api.subscribe)(settled);
    BY_OWNER.with(|m|m.entry(actor).or_default().pending=
        Some((local.actor_address(),u32::from(serial))));
}

extern "C" fn settled(e:&fhr::Event){
    if e.phase!=fhr::AFTER{return}
    BY_OWNER.with(|m|{
        let key=Some((e.hunter,e.serial));
        let matches=m.iter().filter(|(_,r)|r.pending==key).count();
        for (&actor,r) in m.iter_mut(){
            if r.pending!=key{continue}
            r.pending=None;
            if e.owner!=actor && !(e.owner==0 && matches==1){continue}
            let n=if e.flags&fhr::GUARD!=0 {&mut r.guarded} else {&mut r.unguarded};
            *n=n.saturating_add(1);
        }
    });
}

/// Counts are diagnostics only. A non-guard receipt alone is not HP loss.
pub fn retire(actor:u32)->(u32,u32){
    BY_OWNER.with(|m|m.remove(&actor).map(|r|(r.unguarded,r.guarded)).unwrap_or_default())
}
