//! A native bow firing scope pays once, then marks each living arrow it emitted.
use super::*;
use alloc::{collections::BTreeMap,vec::Vec};
use mhgu_sdk::service::on_game_thread;

#[derive(Clone,Copy)]
struct Coated {shot:u32,before:u16,after:u16}
struct Spawn {shot:u32,source:u32,power:Option<Coated>}
struct Firing {actor:u32,item:u16,slot:u32,index:u32,spawn:Vec<(u32,Option<Coated>)>}

static FIRING:AtomicU32=AtomicU32::new(0);
static SPAWN:AtomicU32=AtomicU32::new(0);
static PAID:Shared<BTreeMap<u32,Coated>>=Shared::new(BTreeMap::new());

unsafe fn inventory(actor:u32,slot:u32)->u32 {
    let get:unsafe extern "C" fn(u32,u32,u32)->u32=core::mem::transmute(addr(0x287fec));
    get(actor,slot,0)
}

unsafe fn quantity(actor:u32,slot:u32,item:u16)->u16 {
    let row=inventory(actor,slot);
    if row!=0 && read::<u16>(row,0)==item {read(row,2)}else{0}
}

unsafe fn firing<R>(actor:u32,run:impl FnOnce()->R)->R {
    if !on_game_thread() || actor==0 || local()!=actor || FIRING.load(Relaxed)!=0 {return run();}
    let eq=read::<u32>(actor,5060);
    if eq==0 || read::<u8>(eq,1236)!=10 || !points::has(eq+4,points::CONSUMPTION_EFFECT) {
        return run();
    }
    let slot=u32::from(read::<u8>(actor,11136));
    let row=inventory(actor,slot);
    let index=read::<u32>(actor,11128);
    if index==74 || row==0 || read::<u16>(row,2)<2 {return run();}
    let mut shot=Firing{actor,item:read(row,0),slot,index,spawn:Vec::new()};
    let old=FIRING.swap(core::ptr::addr_of_mut!(shot) as u32,Relaxed);
    let result=run();
    FIRING.store(old,Relaxed);
    result
}

#[forge::hook(offset=0x11b3018)]
unsafe fn normal(h:u32,mode:u32)->u32 {firing(h,||original!(h,mode))}
#[forge::hook(offset=0x11b4d68)]
unsafe fn side(h:u32,mode:u32)->u32 {firing(h,||original!(h,mode))}
#[forge::hook(offset=0x11b5ae8)]
unsafe fn special(h:u32,mode:u32) {firing(h,||original!(h,mode))}
#[forge::hook(offset=0x11b7174)]
unsafe fn follow(h:u32)->u32 {firing(h,||original!(h))}

pub unsafe fn spawning(shot:u32,run:impl FnOnce()->u32)->u32 {
    let firing=FIRING.load(Relaxed);
    if firing==0 || shot==0 || !on_game_thread() {return run();}
    let frame=firing as *mut Firing;
    if read::<u32>(shot,4)!=52 || read::<u32>(shot,12)!=(*frame).actor ||
        read::<u32>(shot,28)!=(*frame).index || read::<u8>(shot,16)==4 {
        return run();
    }
    let mut build=Spawn{shot,source:0,power:None};
    let old=SPAWN.swap(core::ptr::addr_of_mut!(build) as u32,Relaxed);
    let source=run();
    SPAWN.store(old,Relaxed);
    if source!=0 && read::<u32>(source,4972)==shot {
        let power=if build.source==source {build.power}else{None};
        (*frame).spawn.push((source,power));
    }
    source
}

#[forge::hook(offset=0x3016f0)]
unsafe fn consume(actor:u32,item:u32,amount:i32)->u32 {
    let frame=FIRING.load(Relaxed);
    if frame==0 || amount!=-1 || !on_game_thread() {return original!(actor,item,amount);}
    let frame=frame as *mut Firing;
    let Firing{actor:owner,item:actual,slot,..}=*frame;
    if owner!=actor || u32::from(actual)!=item || (*frame).spawn.is_empty() {
        return original!(actor,item,amount);
    }
    let count=quantity(actor,slot,actual);
    let result=original!(actor,item,amount);
    let arrows=core::mem::take(&mut (*frame).spawn);
    let remaining=quantity(actor,slot,actual);
    if count>=2 && (remaining==count || remaining+1==count) {
        // The native stock call above rolls Ammo Saver. The second item goes
        // directly to the same native inventory operation with the stock flags.
        let subtract:unsafe extern "C" fn(u32,u32,i32,u32,u32)->u32=
            core::mem::transmute(read::<u32>(read(actor,0),864));
        subtract(actor,item,-1,1,0);
        if quantity(actor,slot,actual)+1==remaining {
            PAID.with(|paid|for (source,data) in arrows {
                if let Some(data)=data {paid.insert(source,data);}
            });
        }
    }
    result
}

pub fn release(source:u32) {
    PAID.with(|p|{p.remove(&source);});
    let frame=FIRING.load(Relaxed);
    if frame!=0 {
        unsafe {(*(frame as *mut Firing)).spawn.retain(|(p,_)|*p!=source);}
    }
}

pub fn clear() {PAID.with(|p|p.clear());}

pub unsafe fn coating_source(source:u32) {
    let frame=SPAWN.load(Relaxed);
    if frame!=0 && on_game_thread() {
        let frame=&mut *(frame as *mut Spawn);
        if read::<u32>(source,4972)==frame.shot {frame.source=source;}
    }
}

pub unsafe fn power(source:u32,shot:u32,base:u16)->Option<u16> {
    PAID.with(|p|p.get(&source).copied())
        .filter(|record|record.shot==shot && record.before==base).map(|record|record.after)
}

unsafe extern "C" fn capture(hit:u32,actor:u32,coefficient:u32,mode:u32)->u32 {
    let frame=SPAWN.load(Relaxed);
    if frame!=0 && on_game_thread() && mode!=4 {
        let frame=&mut *(frame as *mut Spawn);
        let shot=frame.shot;
        if frame.source!=0 && frame.source+5032==hit && read::<u32>(shot,12)==actor {
            let coating=match read::<u32>(shot,28) {0=>1.3,1=>1.5,_=>0.};
            if coating!=0. {
                // All modifiers after the initial coating coefficient are
                // multiplicative until 11B8674 takes the original motion value.
                let coat=f32::from_bits(coefficient);
                let unscaled=f32::from(read::<i16>(hit,56));
                let power=|factor:f32|(unscaled*factor).clamp(1.,700.) as u16;
                if unscaled>0. && coat.is_finite() && coat>0. {
                    frame.power=Some(Coated{shot,before:power(coat),after:power(coat+(coat/coating)*0.15)});
                }
            }
        }
    }
    addr(0x11b867c)
}

#[unsafe(naked)]
unsafe extern "C" fn capture_power() {
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "mov r0,r4","mov r1,r5","vmov r2,s22","mov r3,sb","bl {capture}",
        "mov ip,r0","vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "ldrsh r0,[r4,#0x38]","vmov.f32 s16,#1.","bx ip",capture=sym capture
    );
}

pub fn install(base:u32) {
    forge::install_hook!(base,normal);
    forge::install_hook!(base,side);
    forge::install_hook!(base,special);
    forge::install_hook!(base,follow);
    forge::install_hook!(base,consume);
    unsafe {
        forge::sys::hook::forge_hook_create((base+0x11b8674) as _,capture_power as _,core::ptr::null_mut());
    }
}
