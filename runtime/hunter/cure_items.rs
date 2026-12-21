//! Dedicated registered medicines through GU's item selector and drinking action.
use super::*;
use core::sync::atomic::AtomicU8;
use mhgu_sdk::item::{ItemDefinition, ItemRowData, ItemText};

pub(super) const BAD_MEDICINE:u16=30674;
pub(super) const VENOM_MEDICINE:u16=33607;
pub(super) const MAGNET_MEDICINE:u16=MAGNETISM_RED_BLOOD;
pub(super) const DRINK_RECEIPT:u32=0x2fb098;
const SELECT:u32=0x2f815c;
const DRINK:u32=0x2f8778;
const FREE_MEAL:u32=0x2fb04c;
const DEBIT:u32=0x2fb074;
const REGISTERED_BAD:u8=1;
const REGISTERED_VENOM:u8=2;
const REGISTERED_MAGNET:u8=4;
static REGISTERED:AtomicU8=AtomicU8::new(0);

const fn drink_item(id:u16,max_carry:u8,rarity:u8,sell:u32,color:u8)->ItemRowData {
    let mut row=ItemRowData::material(id,rarity,sell,22,color);
    row.max_carry=max_carry;
    row.supply=true;
    row.eatable=true;
    row.show_window=true;
    row
}

const BAD_DEFINITION:ItemDefinition=ItemDefinition{
    data:drink_item(BAD_MEDICINE,5,1,10,6),
    name:ItemText::Localized([Some(c"特効薬"),Some(c"Potent Antidote"),
        None,None,None,None,None,Some(c"特效藥"),Some(c"特效药")]),
    description:ItemText::Localized([None,Some(c"Neutralizes the severe poison that resists an ordinary antidote."),
        None,None,None,None,None,Some(c"中和一般解毒藥無法解除的致命劇毒。"),Some(c"中和普通解毒药无法解除的致命剧毒。")]),
};
const VENOM_DEFINITION:ItemDefinition=ItemDefinition{
    data:drink_item(VENOM_MEDICINE,99,1,0,0),
    name:ItemText::Localized([Some(c"抗毒液"),Some(c"Anti-venom Fluid"),
        None,None,None,None,None,Some(c"抗毒液"),Some(c"抗毒液")]),
    description:ItemText::Localized([None,Some(c"Neutralizes poison and briefly protects against Zenith venom."),
        None,None,None,None,None,Some(c"中和毒素，短時間內抵抗辿異猛毒。"),Some(c"中和毒素，短时间内抵抗辿异猛毒。")]),
};

const MAGNET_DEFINITION:ItemDefinition=ItemDefinition{
    data:{
        let mut row=drink_item(MAGNET_MEDICINE,99,4,60_000,6);
        row.supply=false;
        row.buy_price=0;
        row
    },
    name:ItemText::Localized([Some(c"大巌竜の紅血"),Some(c"Raviente Red Blood"),
        None,None,None,None,None,Some(c"大巖龍的紅血"),Some(c"大岩龙的红血")]),
    description:ItemText::Localized([None,Some(c"Raviente blood that dispels magnetism."),
        None,None,None,None,None,Some(c"可解除磁力異常的大巖龍紅血。"),Some(c"可解除磁力异常的大岩龙红血。")]),
};

extern "C" fn register_items(){
    let Some(registry)=ItemRegistry::current() else{return};
    for (definition,bit) in [(&BAD_DEFINITION,REGISTERED_BAD),(&VENOM_DEFINITION,REGISTERED_VENOM),
        (&MAGNET_DEFINITION,REGISTERED_MAGNET)]{
        if registry.register(definition).is_ok(){
            REGISTERED.fetch_or(bit,Ordering::Release);
        }else{
            forge::log::prelude::error!("Frontier medicine item id {} unavailable",definition.data.id);
        }
    }
}

pub(super) fn is_ours(item:u16)->bool{
    let bit=match item{BAD_MEDICINE=>REGISTERED_BAD,VENOM_MEDICINE=>REGISTERED_VENOM,
        MAGNET_MEDICINE=>REGISTERED_MAGNET,_=>return false};
    REGISTERED.load(Ordering::Acquire)&bit!=0
}

pub(crate) fn bind_life(id:&Life){
    for (item,effect) in [(BAD_MEDICINE,BAD_POISON),(VENOM_MEDICINE,ZENITH_VENOM),(MAGNET_MEDICINE,MAGNETISM)]{
        if is_ours(item){
            bind_cure(id,&CureRoute{item,effect,group:1,slot:85,return_pc:DRINK_RECEIPT});
        }
    }
}

fn bound(h:u32,item:u32)->bool{
    let Ok(item)=u16::try_from(item) else{return false};
    is_ours(item) && mhgu_sdk::service::on_game_thread() &&
        local(h).is_some_and(|a|unsafe{a.is_alive()}) &&
        SESSION.with(|s|s.players.get(&h).is_some_and(|p|p.managed && p.clock.cures.contains_key(&item)))
}

pub(super) fn drink_commit(action:(u16,u16))->bool{
    // The selector chooses 1:85 or 1:109. The latter transitions to
    // 1:110 or 1:340; both call the same native item settlement.
    matches!(action,(1,85)|(1,110)|(1,340))
}

extern "C" fn choose(h:u32,item:u32)->u32 {
    let base=forge::mem::text_addr();
    let normal=base+SELECT+8;
    if !bound(h,item){return normal}
    base+DRINK
}

#[unsafe(naked)]
unsafe extern "C" fn selector(){
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "mov r0,r6",
        "mov r1,r5",
        "bl {choose}",
        "mov r12,r0",
        "vpop {{d0-d7}}",
        "ldr r10,[sp,#0x4c]",
        "ldr r4,[sp,#0x40]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "pop {{r0-r3,r12,pc}}",
        choose=sym choose,
    )
}

extern "C" fn spend(h:u32,item:u32)->u32 {
    let base=forge::mem::text_addr();
    #[cfg(feature="world-freeze")]
    if super::zenith_ice_runtime::require_consumption(h,item) ||
        super::zenith_thunder_runtime::require_consumption(h,item){return base+DEBIT;}
    if super::frost_runtime::require_consumption(h,item) ||
        (bound(h,item) && local(h).is_some_and(|a|drink_commit(a.current_action()))){
        return base+DEBIT;
    }
    base+FREE_MEAL+8
}

#[unsafe(naked)]
unsafe extern "C" fn require_consumption(){
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}",
        "vpush {{d0-d7}}",
        "mov r0,r7",
        "ldrh r1,[r4]",
        "bl {spend}",
        "mov r12,r0",
        "vpop {{d0-d7}}",
        "ldr r0,[sp]",
        "uxth r0,r0",
        "cmp r0,#0x19",
        "str r0,[sp]",
        "ldr lr,[sp,#20]",
        "str r12,[sp,#20]",
        "pop {{r0-r3,r12,pc}}",
        spend=sym spend,
    )
}

static NATIVE_DEBIT_READY:AtomicBool=AtomicBool::new(false);

pub(super) fn native_debit_ready()->bool{NATIVE_DEBIT_READY.load(Ordering::Acquire)}

pub(super) fn install(base:u32){
    let at=base+SELECT;
    let free_meal=base+FREE_MEAL;
    if unsafe{(at as *const [u32;2]).read()}!=[0xe59da034,0xe59d4028] ||
        unsafe{(free_meal as *const [u32;2]).read()}!=[0xe6ff0070,0xe3500019] ||
        unsafe{((base+DRINK_RECEIPT-4) as *const u32).read()}!=0xe12fff36 {
        return;
    }
    let mut original=core::ptr::null();
    let consume=unsafe{forge::sys::hook::forge_hook_create(free_meal as _,require_consumption as _,&mut original)};
    if consume.target.is_null() || consume.original.is_null() || consume.detour.is_null(){return}
    NATIVE_DEBIT_READY.store(true,Ordering::Release);
    let hook=unsafe{forge::sys::hook::forge_hook_create(at as _,selector as _,&mut original)};
    if !hook.target.is_null() && !hook.original.is_null() && !hook.detour.is_null(){
        mhgu_sdk::item::when_ready(register_items);
    }
}
