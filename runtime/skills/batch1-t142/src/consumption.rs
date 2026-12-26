//! Physical attack bonus paid by the current native sharpness settlement.
use super::*;
use mhgu_sdk::service::on_game_thread;

struct Cut {hit:u32,paid:bool}
static CUT:AtomicU32=AtomicU32::new(0);

pub unsafe fn scoped<R>(hit:u32,run:impl FnOnce()->R)->R {
    if !on_game_thread() {return run();}
    let mut cut=Cut{hit,paid:false};
    let old=CUT.swap(core::ptr::addr_of_mut!(cut) as u32,Relaxed);
    let result=run();
    CUT.store(old,Relaxed);
    result
}

unsafe fn extra_cut(actor:u32,hit:u32,amount:i32,factor:f32,grade:u32)->bool {
    if local()!=actor || read::<u8>(hit,109)!=1 || read::<u32>(hit,12)!=actor ||
        read::<u8>(hit,16)!=0 || !matches!(hit.wrapping_sub(actor),12320|12504) ||
        read::<f32>(hit,100)<=0. {return false;}
    let flags=read::<u32>(hit,48);
    if flags&0x08008020!=0x20 {return false;}
    // 168960 copies the native HDP damage-kind field at +12 to +64.
    // Both stock and registered attacks use bit 1 for slash; impact can
    // spend regular sharpness without qualifying for the additional cost.
    if read::<u32>(hit,64)&2==0 {return false;}
    if let Some(weapon @ batch1::Weapon::Custom(16..=18))=contact::weapon(actor) &&
        !status_pursuit::direct_contact(actor,hit,weapon) {return false;}
    let equip=read::<u32>(actor,5060);
    if equip==0 || matches!(read::<u8>(equip,1236),4|6|10) ||
        !points::has(equip+4,points::CONSUMPTION_EFFECT) {return false;}
    if amount<0 {return true;}
    // The rolled result is zero on a successful native half-use roll.
    // Verify that this contact otherwise had a real charge in 178030's table.
    if flags&0x1000==0 {return false;}
    let kind=if flags&0x2000!=0 {1}else{(flags>>18)&2};
    grade<=4 && ((f32::from(read::<i16>(addr(0x1624b84),2*(3*grade+kind)))*factor) as i32) < 0
}

unsafe extern "C" fn sharpness(actor:u32,amount:i32,mode:u32,hit:u32,factor:u32,grade:u32)->u64 {
    let change:unsafe extern "C" fn(u32,i32,u32)->u32=core::mem::transmute(addr(0x2ad288));
    let frame=CUT.load(Relaxed);
    let normal_result=change(actor,amount,mode);
    if frame!=0 && on_game_thread() {
        let cut=&mut *(frame as *mut Cut);
        if !cut.paid && cut.hit==hit && extra_cut(actor,hit,amount,f32::from_bits(factor),grade) {
            let before=read::<i32>(actor,10100);
            if before>0 {
                change(actor,-1,1);
                cut.paid=read::<i32>(actor,10100)==before-1;
            }
        }
    }
    (u64::from(addr(0x178434))<<32)|u64::from(normal_result)
}

extern "C" fn attack(hit:u32,bits:u32)->u64 {
    let frame=CUT.load(Relaxed);
    let mut value=f32::from_bits(bits);
    if frame!=0 && on_game_thread() {
        let cut=unsafe {&mut *(frame as *mut Cut)};
        if cut.hit==hit && core::mem::take(&mut cut.paid) {value+=0.45;}
    }
    (u64::from(addr(0x176e28))<<32)|u64::from(value.to_bits())
}

#[unsafe(naked)]
unsafe extern "C" fn sharpness_call() {
    core::arch::naked_asm!(
        "ldr ip,[sp,#0x18]","sub sp,sp,#8","str ip,[sp]","str sl,[sp,#4]",
        "mov r3,r4","bl {sharpness}","add sp,sp,#8",
        "mov r6,r8","bx r1",sharpness=sym sharpness
    );
}

#[unsafe(naked)]
unsafe extern "C" fn attack_return() {
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "mov r0,r6","vmov r1,s16","bl {attack}",
        "vmov s16,r0","mov ip,r1","vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "mov r0,#0","bx ip",attack=sym attack
    );
}

pub fn install(base:u32) {
    unsafe {
        use forge::sys::hook::forge_hook_create;
        forge_hook_create((base+0x17842c) as _,sharpness_call as _,core::ptr::null_mut());
        forge_hook_create((base+0x176ddc) as _,attack_return as _,core::ptr::null_mut());
    }
}
