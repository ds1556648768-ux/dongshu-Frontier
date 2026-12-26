//! Onslaught advances only while the local quest weapon is drawn.
use super::*;
use mhgu_sdk::weapon::style::{action::{self,weapon_drawn},selected};

pub const fn attack(points:u16)->i16 {
    if points>=300 {50}else if points>=30 {20}else{0}
}

pub unsafe fn ready(h:u32,eq:u32)->bool {
    h!=0 && eq!=0 && mhgu_sdk::service::on_game_thread() && local()==h &&
        read::<u32>(h,5060)==eq && weapon_drawn(h) &&
        points::has(eq+4,points::ONSLAUGHT_EFFECT)
}

pub unsafe fn advance(h:u32,eq:u32,motion:u16){
    if !ready(h,eq) {return;}
    let changed=STATE.with(|s|{
        if s.actor!=h || s.equip!=eq {return false;}
        let previous=attack(s.onslaught);
        s.onslaught=s.onslaught.saturating_add(motion).min(300);
        previous!=attack(s.onslaught)
    });
    if changed {dominance::refresh(h,eq);}
}

pub fn guard(h:u32){
    unsafe {
        let eq=read::<u32>(h,5060);
        advance(h,eq,30);
    }
}

unsafe fn running(h:u32)->bool {
    use batch1::Weapon;
    let (group,slot)=action::current(h);
    let Some(action)=action::custom_id(group,slot) else {return false;};
    match contact::weapon(h) {
        Some(Weapon::Native(weapon))=>{
            match (weapon,selected(weapon),action) {
                (0,Some(10),200)|(1,Some(14),53)|(7,Some(12),85)|(9,Some(15),82)=>true,
                // Demon phase 1 shares this exact call with sprint and must
                // still consume upkeep even in the sprint animation.
                (11,Some(11),89)=>read::<u8>(h,13168)&3!=1,
                _=>false,
            }
        }
        Some(Weapon::Custom(16))=>matches!(action,40|41|44|45),
        Some(Weapon::Custom(17))=>action==200,
        Some(Weapon::Custom(18))=>action==7,
        _=>false,
    }
}

extern "C" fn running_charge(h:u32,rate:u32)->u32 {
    if rate==(-1.0f32).to_bits() && h!=0 && mhgu_sdk::service::on_game_thread() {
        let eq=unsafe {read(h,5060)};
        if STATE.with(|s|s.actor==h && s.equip==eq && s.onslaught>=300) &&
            unsafe {ready(h,eq) && read::<u8>(h,10057)&2!=0 && running(h)} {
            return addr(0x2a5e24);
        }
    }
    addr(0x2a5e20)
}

#[unsafe(naked)]
unsafe extern "C" fn running_debit() {
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "mov r0,r4","vmov r1,s16","bl {running_charge}","mov ip,r0",
        "vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "mov r0,r4","mov r1,#0","bx ip",running_charge=sym running_charge
    );
}

pub fn install(base:u32) {
    unsafe {
        forge::sys::hook::forge_hook_create((base+0x2a5e18) as _,running_debit as _,core::ptr::null_mut());
    }
}
