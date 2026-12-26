//! GU 1.4.0. Resolve composite effects at lookup time without changing the
//! equipment bitset. Temporary effects follow the current hunter only.
use super::*;

#[forge::hook(offset=0xe0da0)]
unsafe fn granted(calc:u32,id:u32)->u32 {
    if id==points::EFFECTS[RESOLVE] {return points::resolve(calc) as u32;}
    if public_api::grants_effect(calc,id) {return 1;}
    match id {
        1..=6|93|166 => {
            if STATE.with(|s|s.actor!=0 && s.equip+4==calc && s.charged!=0.) {
                return matches!(id,1|3|5|93|166) as u32;
            }
        }
        29..=31|84|186|192 => {
            if points::resolve(calc) {
                return match id {
                    84 => (original!(calc,83)==0) as u32,
                    186 => 1,
                    _ => 0,
                };
            }
        }
        _ => {}
    }
    original!(calc,id)
}

// Only group 2 travel clips. Never persist a multiplier in the actor.
unsafe fn speed(h:u32)->f32 {
    if !STATE.with(|s|s.actor==h && s.charged!=0.) || read::<u16>(h,9478)!=2 {return 1.;}
    let drawn=read::<u8>(h,10057)&1!=0;
    match read::<u16>(h,9482) {
        2|12..=15 if !drawn => 1.15,
        0|1|5|16|18|20|22|24|30|47..=50 if drawn =>
            if hunter::equipped_weapon(h)==Some(6) {1.4}else{1.5},
        1|5|18|20|22|24|47..=50 if !drawn => 1.265,
        _ => 1.,
    }
}
extern "C" fn scale(h:u32,bits:u32)->u64 {
    let rate=f32::from_bits(bits)*unsafe{speed(h)};
    ((addr(0x29bf44) as u64)<<32)|u64::from(rate.to_bits())
}
#[unsafe(naked)]
unsafe extern "C" fn move_rate(){
    core::arch::naked_asm!(
        "ldr r1,[r0]","mov r0,r4","push {{r4,lr}}","bl {scale}",
        "vmov s0,r0","mov ip,r1","pop {{r4,lr}}","mov r0,r4","bx ip",
        scale=sym scale
    );
}

// After GU/SDK's critical roll, both callers use [sp+0x4c] for the
// physical multiplier. Preserve misses, negative and special criticals.
extern "C" fn adjust(h:u32,p:*mut f32,resume:u32)->u32 {
    unsafe {
        if *p>1. {
            if STATE.with(|s|s.actor==h && s.active(RESOLVE)) {*p=(*p).max(1.5);}
            if hunger::for_actor(h)==2 {*p+=0.10;}
            *p+=assault::critical(assault::actor_rank(h));
        }
    }
    addr(resume)
}
macro_rules! critical {
    ($name:ident,$offset:literal,$one:literal,$two:literal) => {
        #[unsafe(naked)]
        unsafe extern "C" fn $name(){
            core::arch::naked_asm!(
                "push {{r0-r3,r4,lr}}","mov r0,r5","add r1,sp,#0x64",
                "movw r2,#{low}","movt r2,#{high}","bl {adjust}",
                "mov ip,r0","pop {{r0-r3,r4,lr}}",$one,$two,"bx ip",
                adjust=sym adjust,low=const ($offset&65535),high=const ($offset>>16)
            );
        }
    };
}
critical!(normal,0x1770c0,"vadd.f32 s0,s24,s20","mov r0,r5");
critical!(alternate,0x173f10,"vldr s1,[sp,#0x54]","ldr r1,[sp,#0xc4]");

pub fn install(base:u32){
    forge::install_hook!(base,granted);
    unsafe {
        use forge::sys::hook::forge_hook_create;
        forge_hook_create((base+0x29bf3c) as _,move_rate as _,core::ptr::null_mut());
        forge_hook_create((base+0x1770b8) as _,normal as _,core::ptr::null_mut());
        forge_hook_create((base+0x173f08) as _,alternate as _,core::ptr::null_mut());
    }
}
