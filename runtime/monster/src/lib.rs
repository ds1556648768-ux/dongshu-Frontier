#![no_std]
extern crate alloc;
#[path="../../dongshu-Frontier-SDK/src/origin.rs"] mod origin;
use core::sync::atomic::{AtomicBool,Ordering};
#[path="../../GU共享开发包/port-kit/contact_api.rs"] mod contact_api;
#[path="../../GU共享开发包/port-kit/contact.rs"] mod contact;
#[used]
#[unsafe(no_mangle)]
pub static FRONTIER_CONTACT_PROVENANCE:[u8;include_bytes!("author.txt").len()]=*include_bytes!("author.txt");
/// GU's switch/recomp ARM path just before the accepted hit is queued. The saved
/// contact pointer, physical float and elemental float are live at this caller;
/// the resulting combined HP integer is used only for reconciliation.
const SITE:u32=0x177778;
const CONTINUATION:u32=0x177780;
const QUEUE:u32=0x9d6f8;
static LINKED:AtomicBool=AtomicBool::new(false);

const _:()=assert!(SITE+8==CONTINUATION);
#[unsafe(naked)]
unsafe extern "C" fn trampoline() {
 core::arch::naked_asm!(
   // Replay mov r0,r5. Original r1=part, r2=damage and r3=mode.
   "mov r0,r5",
   "push {{r4,lr}}",
   "sub sp,sp,#16",
   "str r6,[sp]",
   "ldr r4,[sp,#0xe8]", // Original sp+0xd0 after 24-byte bridge spill.
   "str r4,[sp,#4]",
   "vmov r4,s16",
   "str r4,[sp,#8]",
   "vmov r4,s20",
   "str r4,[sp,#12]",
   "bl {call}",
   // The return is split as r0=original i32 and r1=continuation.
   "add sp,sp,#16",
   "pop {{r4,lr}}",
   "bx r1",
   call=sym accepted,
 );
}

extern "C" fn install() {
 
 {
    use crate::contact_api::{Api,Coordinator,NAME,MAGIC,COORD,COORD_MAGIC};
    use mhgu_sdk::service::{find_on_game_thread,on_game_thread};
    if !on_game_thread() || unsafe{
        find_on_game_thread::<Api>(NAME,MAGIC).is_some() ||
        find_on_game_thread::<Coordinator>(COORD,COORD_MAGIC).is_some()
    }{forge::log::prelude::error!("HCM1: wrong thread or occupied service");return}
 }
 let base=forge::mem::text_addr();
 let at=(base+SITE) as *const [u32;2];
 if unsafe{at.read()} != [0xe1a00005,0xebfc97dd] {forge::log::prelude::error!("HCM1: queue site unavailable");return}
 // Same inline-hook pattern as the team runtime, pinned to its two validated
 // instructions; skip all other builds without patching anything.
 let mut original=core::ptr::null();
 let ok=unsafe{forge::sys::hook::forge_hook_create((base+SITE) as _,trampoline as _,&mut original)};
 if !ok.target.is_null() && !ok.detour.is_null() && !ok.original.is_null() {
    LINKED.store(true,Ordering::Release);
    
    crate::contact::publish();
 } else {forge::log::prelude::error!("HCM1: queue registration failed");}
}

extern "C" fn accepted(actor:u32,part:u32,amount:i32,mode:i32,hit:u32,shape:u32,p:u32,e:u32)->u64{
 let base=forge::mem::text_addr();
 let queue:unsafe extern "C" fn(u32,u32,i32,i32)->i32=unsafe{core::mem::transmute((base+QUEUE) as usize)};
 // Preserve one original queue call. The optional service captures finite
 // typed data before native submit and uses only its accepted result.
 
 let contact=LINKED.load(Ordering::Acquire)
    .then(||crate::contact::capture(actor,part,hit,shape,p,e)).flatten();
 let ret=unsafe{queue(actor,part,amount,mode)};
 if let Some(c)=contact {crate::contact::deliver(c,ret)}
 u64::from(ret as u32)|(u64::from(base+CONTINUATION)<<32)
}
#[forge::entry]
fn start(){mhgu_sdk::monster::when_ready(install);}
