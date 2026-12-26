//! Hungry Wolf uses the native maximum stamina and active Dash Juice/melody.
use super::*;

pub fn rank(calc:u32,h:u32)->u8 {
    if h==0 || !mhgu_sdk::service::on_game_thread() || local()!=h {return 0;}
    unsafe {
        let eq=read::<u32>(h,5060);
        if eq==0 || eq.checked_add(4)!=Some(calc) {return 0;}
        // GU stores six internal units per displayed point. 2A5C2C
        // clamps max stamina to 150..900 (25..150 displayed).
        if read::<f32>(h,5092)>150. || read::<f32>(h,10500)>0. || read::<f32>(h,10768)>0. {
            return 0;
        }
        if points::has(calc,points::HUNGER_2_EFFECT) {2}
        else {u8::from(points::has(calc,points::HUNGER_EFFECT))}
    }
}

pub fn for_actor(h:u32)->u8 {
    if h==0 || !mhgu_sdk::service::on_game_thread() || local()!=h {return 0;}
    unsafe {rank(read::<u32>(h,5060)+4,h)}
}

#[forge::hook(offset=0x2a69dc)]
unsafe fn evasion(h:u32)->i32 {
    original!(h)+i32::from(for_actor(h))
}

pub fn install(base:u32) {
    forge::install_hook!(base,evasion);
}
