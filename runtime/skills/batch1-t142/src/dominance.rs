//! Touha uses the live quest equipment, the drawn flag and native stamina.
use super::*;
use mhgu_sdk::weapon::style::{action::weapon_drawn, movement};

pub const ATTACK_RATE:f32=1.20;
// GU tuning baseline: 12 stamina per 60 native hunter ticks before GU modifiers.
const STAMINA_PER_TICK:f32=0.20;

pub fn drawn(calc:u32,h:u32)->bool {
    h!=0 && mhgu_sdk::service::on_game_thread() && local()==h && unsafe {
        read::<u32>(h,5060).checked_add(4)==Some(calc)
            && weapon_drawn(h) && points::has(calc,points::DOMINANCE_EFFECT)
    }
}

pub unsafe fn drain(h:u32,active:bool,advance:f32) {
    if active && advance>0. {
        // The continuous native entry already multiplies by hunter delta.
        movement::defer_stamina_recovery(h);
        movement::stamina(h,-STAMINA_PER_TICK,true);
    }
}

pub unsafe fn refresh(h:u32,eq:u32) {
        // Mirror the live hunter's E1FE4 call at GU 27BCA0. Refresh the
        // calculated output once on draw/sheath so cached raw cannot linger.
        let ammo:unsafe extern "C" fn(u32)->u32=core::mem::transmute(addr(0x26fca4));
        let get_profile:unsafe extern "C" fn(u32)->u32=
            core::mem::transmute(read::<u32>(read::<u32>(h,0),0x168));
        let profile:unsafe extern "C" fn(u32)->u32=core::mem::transmute(addr(0xe79a0));
        let calculate:unsafe extern "C" fn(u32,u32,u32,u32,u32)->u32=
            core::mem::transmute(addr(0xe1fe4));
        calculate(eq+4,h,ammo(eq),0,profile(get_profile(h)));
}
