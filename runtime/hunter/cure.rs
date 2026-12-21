//! Only the custom item owner may supply a verified use route per life.
//! A transfer, discard or mere possession cannot remove a state.
use super::*;
use mhgu_sdk::item::{ItemRegistry,is_valid_custom_item_id};
#[path="../../cure_items.rs"] mod cure_items;
pub(crate) use cure_items::bind_life;

static ITEM_READY:AtomicBool=AtomicBool::new(false);
pub(super) fn native_item_receipts_ready()->bool{ITEM_READY.load(Ordering::Acquire)}
pub(super) fn native_drink_debit_ready()->bool{cure_items::native_debit_ready()}
#[cfg(feature="world-freeze")]
pub(super) fn magnet_medicine_ready()->bool{
    native_item_receipts_ready() && native_drink_debit_ready() &&
        cure_items::is_ours(cure_items::MAGNET_MEDICINE)
}
static mut ITEM_ORIGINAL:*const core::ffi::c_void=core::ptr::null();
pub(super) extern "C" fn bind_cure(id:&Life,route:&CureRoute)->bool{
    if !mhgu_sdk::service::on_game_thread() || !ITEM_READY.load(Ordering::Acquire)
        || !is_valid_custom_item_id(route.item) || route.effect==0
        || matches!(route.effect,HEAVY_SLEEP|ZENITH_DRAGON|ENHANCED_BLAST|FROSTBITE|ABSOLUTE_FREEZE|ZENITH_ICE|ZENITH_THUNDER)
        || (route.effect==ZENITH_VENOM && !ward_route(route))
        || (route.effect==MAGNETISM && !(route.item==cure_items::MAGNET_MEDICINE &&
            route.return_pc==cure_items::DRINK_RECEIPT && (route.group,route.slot)==(1,85) &&
            cure_items::is_ours(route.item)))
        || !ItemRegistry::current().is_some_and(|r|r.is_registered(route.item))
        || !use_site(route.return_pc){return false}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&id.hunter).filter(|p|p.managed && p.life==*id) else{return false};
        *p.clock.cures.entry(route.item).or_insert(*route)==*route
    })
}

fn ward_route(route:&CureRoute)->bool{
    route.effect==ZENITH_VENOM && route.item==cure_items::VENOM_MEDICINE &&
    route.return_pc==cure_items::DRINK_RECEIPT && route.group==1 && route.slot==85 &&
    cure_items::is_ours(route.item)
}

fn clear_stock_poison(h:u32){
    let base=forge::mem::text_addr();
    let table=unsafe{read::<u32>(h,0)};
    if table==0 || unsafe{read::<u32>(table,0x5a0)}!=base+0x2f51d8{return}
    let clear:unsafe extern "C" fn(u32)=unsafe{core::mem::transmute((base+0x2f51d8) as usize)};
    unsafe{clear(h)}
}

#[unsafe(naked)]
unsafe extern "C" fn item_entry(){
    core::arch::naked_asm!(
        "push {{r4,lr}}",
        "ldr r4,[sp,#8]",
        "push {{r4,lr}}",
        "bl {use_item}",
        "add sp,sp,#8",
        "pop {{r4,pc}}",
        use_item=sym use_item,
    )
}
unsafe extern "C" fn use_item(h:u32,item:u32,amount:i32,mode:u32,flag:u32,lr:u32)->i32{
    let original:unsafe extern "C" fn(u32,u32,i32,u32,u32)->i32=unsafe{core::mem::transmute(ITEM_ORIGINAL)};
    let base=forge::mem::text_addr();
    let count:unsafe extern "C" fn(u32,u32)->i32=unsafe{core::mem::transmute((base+0x28813c) as usize)};
    #[cfg(feature="world-freeze")]
    let deodorant=lr.checked_sub(base).and_then(|pc|
        blast_runtime::deodorant_candidate(h,item,pc,amount,mode,flag))
        .map(|receipt|(receipt,unsafe{count(h,item)}));
    #[cfg(feature="world-freeze")]
    let ice=lr.checked_sub(base).and_then(|pc|
        zenith_ice_runtime::item_candidate(h,item,pc,amount,mode,flag))
        .map(|receipt|(receipt,unsafe{count(h,item)}));
    #[cfg(feature="world-freeze")]
    let thunder=lr.checked_sub(base).and_then(|pc|
        zenith_thunder_runtime::item_candidate(h,item,pc,amount,mode,flag))
        .map(|receipt|(receipt,unsafe{count(h,item)}));
    let frost=lr.checked_sub(base).and_then(|pc|
        frost_runtime::candidate(h,item,pc,amount,mode,flag))
        .map(|receipt|(receipt,unsafe{count(h,item)}));
    let candidate=(||{
        if amount != -1 || mode!=0 || !mhgu_sdk::service::on_game_thread(){return None}
        let key=u16::try_from(item).ok()?;
        let (life,route,receipt)=SESSION.with(|s|{
            let p=s.players.get(&h).filter(|p|p.managed)?;
            let route=*p.clock.cures.get(&key)?;
            let receipt=p.active.get(&route.effect).copied();
            if receipt.is_none() && !ward_route(&route){return None}
            Some((p.life,route,receipt))
        })?;
        let a=local(h)?;
        let action=a.current_action();
        let alternate_drink=cure_items::is_ours(key) && route.return_pc==cure_items::DRINK_RECEIPT &&
            (route.group,route.slot)==(1,85) && cure_items::drink_commit(action);
        if lr.checked_sub(base)!=Some(route.return_pc) ||
            (action!=(route.group,route.slot) && !alternate_drink) ||
            unsafe{read::<u16>(h,9504)}!=key || !unsafe{a.is_alive()}{return None}
        Some((life,route,receipt,unsafe{count(h,item)}))
    })();
    let result=unsafe{original(h,item,amount,mode,flag)};
    #[cfg(feature="world-freeze")]
    if let Some((receipt,before))=ice{
        zenith_ice_runtime::item_used(receipt,before,unsafe{count(h,item)},result);
    }
    #[cfg(feature="world-freeze")]
    if let Some((receipt,before))=thunder{
        zenith_thunder_runtime::item_used(receipt,before,unsafe{count(h,item)},result);
    }
    if let Some((receipt,before))=frost{
        frost_runtime::committed(receipt,item,before,unsafe{count(h,item)},result);
    }
    #[cfg(feature="world-freeze")]
    if let Some((receipt,before))=deodorant{
        blast_runtime::deodorant_committed(receipt,before,unsafe{count(h,item)},result);
    }
    if let Some((life,route,receipt,n))=candidate && n>0 && result==if n==1{4}else{1}
        && local(h).is_some_and(|a|unsafe{a.is_alive()}) && unsafe{count(h,item)}==n-1{
        if ward_route(&route){
            if zenith_ward::award(life){clear_stock_poison(h)}
        }else if let Some(r)=receipt && SESSION.with(|s|{
            let Some(p)=s.players.get(&h).filter(|p|p.life==life && p.managed) else{return false};
            p.active.get(&route.effect).is_some_and(|v|v.event.owner==r.event.owner && v.event.raw==r.event.raw
                && v.event.generation==r.event.generation && v.event.serial==r.event.serial)
        }){
            remove(&life,route.effect);
        }
    }
    result
}
pub(super) fn install(base:u32){
    let site=base+0x3015e0;
    if unsafe{(site as *const [u32;2]).read()}!=[0xe92d41f0,0xe24dd008]{return}
    let link=unsafe{forge::sys::hook::forge_hook_create(site as _,item_entry as _,&raw mut ITEM_ORIGINAL)};
    let ready=!link.original.is_null() && !link.target.is_null() && !link.detour.is_null() &&
        unsafe{!ITEM_ORIGINAL.is_null()};
    ITEM_READY.store(ready,Ordering::Release);
    if ready{cure_items::install(base)}
}