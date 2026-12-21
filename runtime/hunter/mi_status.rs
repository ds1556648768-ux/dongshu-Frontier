//! Mi-Ru source-specific effects. This file is copied by prepare.py.
use crate::fhr;
use mhgu_sdk::monster::context::MonsterContext;
pub const CRYSTAL:u32=u32::from_le_bytes(*b"CRYS");
pub const BIND:u32=u32::from_le_bytes(*b"BIND");
pub fn bind(ctx:&MonsterContext<'_>){
    let Some(bus)=fhr::api() else{return};
    let owner=ctx.actor_address();
    use crate::port::*;
    for (row,_) in [ATTACK_CLASS82_56,ATTACK_CLASS82_57,ATTACK_CLASS82_58,
                    ATTACK_CLASS82_73,ATTACK_CLASS66_52,ATTACK_CLASS66_54]{
        if !(bus.register)(owner,row.into(),CRYSTAL,30){
            forge::log::prelude::error!("Mi-Ru: conflicting crystal rule");
        }
    }
    // Dot: attach confirmed CRYSTAL and BIND drivers here. No fallback to GU stun.
}
// Original 81A33214 enumerates every qualifying hunter in the area.
pub fn restrained(ctx:&MonsterContext<'_>,slot:u32)->[Option<[f32;3]>;4]{
    let Some(bus)=fhr::api() else{return [None;4]};
    if !ctx.in_active_area(){return [None;4]}
    let owner=ctx.actor_address();
    let points=ctx.hunters_in_area();
    core::array::from_fn(|i|points[i].filter(|point|point.iter().all(|v|v.is_finite())
        && (bus.matches)(owner,BIND,i as u32,0x20000|slot)))
}
pub fn any_restrained(ctx:&MonsterContext<'_>,slot:u32)->bool{
    restrained(ctx,slot).into_iter().any(|target|target.is_some())
}
