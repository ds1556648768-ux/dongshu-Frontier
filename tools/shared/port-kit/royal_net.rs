//! Royal quest events on GU's position update. Preserve GU's 4..7 nibble.
//! Bits 31,30,27 are zero so the SDK style codecs ignore these events.
use super::royal_rescue::{royal_quest, word, byte};
use core::{mem::transmute,sync::atomic::{AtomicBool,AtomicU32,Ordering}};
use mhgu_sdk::{sync::Shared,weapon::style::remote::Roster};

pub const DOWN:u8=0;
pub const WOKE:u8=1;
pub const RETURN:u8=2;
pub const AID:u8=3;
pub const BALL:u8=7;
pub const PRESS:u8=11;
pub const STOP:u8=15;
const TAG:u32=0x25ab0000;
static READY:AtomicBool=AtomicBool::new(false);
static SENDING:AtomicU32=AtomicU32::new(0);
#[derive(Clone,Copy)]
pub struct Event {
    pub actor:u32, pub slot:usize, pub kind:u8, pub episode:u8, pub pos:[f32;3],
}
static INBOX:Shared<[Option<Event>;16]>=Shared::new([None;16]);
pub fn drain()->[Option<Event>;16] {INBOX.with(|s|core::mem::replace(s,[None;16]))}
pub fn local_slot(h:u32)->Option<u8>{
    let manager=word(forge::mem::text_addr()+0x1885b58);
    if manager==0 || h==0 {return None}
    (0..4u8).find(|i|word(manager+28+u32::from(*i)*4)==h)
}
pub fn send(actor:u32,kind:u8,episode:u8){
    if episode!=0 {send_tag(actor,TAG|(u32::from(episode)<<8)|u32::from(kind));}
}

// Cosmetic channel only. Preserve the native player coordinates and attributes.
// Two halves carry X11 Y10 Z11, quantized in 8-unit steps around st398.
const FX:u32=0x24000000;
static SERIAL:AtomicU32=AtomicU32::new(0);
#[derive(Default,Copy,Clone)]
struct Blast { actor:u32, seq:u32, mask:u8, bits:u32 }
static FX_IN:Shared<[Blast;4]>=Shared::new([Blast{actor:0,seq:0,mask:0,bits:0};4]);
pub fn clear_fx(){FX_IN.with(|s|*s=[Blast::default();4]);}
pub fn blast(actor:u32,[x,y,z]:[f32;3]){
    let mut bits=0u32;
    for (offset,width,value) in [(0,11,x-10958.),(11,10,y-3072.),(21,11,z-15993.)] {
        let n=value/8.+(1u32<<(width-1)) as f32+0.5;
        if !(0.0..(1u32<<width) as f32).contains(&n){return}
        bits|=(n as u32)<<offset;
    }
    let seq=SERIAL.fetch_add(1,Ordering::Relaxed)&7;
    for half in 0..2 {
        let part=(bits>>(16*half))&65535;
        send_tag(actor,FX|(seq<<21)|(half<<20)|((part&0xfff0)<<4)|(part&15));
    }
}
pub fn drain_fx(){
    let Some(roster)=(unsafe{Roster::current()}) else{return};
    for (slot,b) in FX_IN.with(|s|{
        let copy=*s;
        for v in s {if v.mask==3 {v.mask=7;}}
        copy
    }).into_iter().enumerate(){
        if b.mask==3 && roster.peer(slot)==Some(b.actor) {
            let coord=|v:u32,origin:f32|origin+8.*v as f32;
            let point=[coord(b.bits&2047,10958.-8192.),coord((b.bits>>11)&1023,-1024.),
                       coord(b.bits>>21,15993.-8192.)];
            crate::royal_ball::play_blast(b.actor,point);
        }
    }
}
fn send_tag(actor:u32,tag:u32){
    if !READY.load(Ordering::Acquire) || !mhgu_sdk::service::on_game_thread() {return}
    let base=forge::mem::text_addr();
    let network=word(base+0x18843f0);
    if network==0 || royal_quest(base)==0 {return}
    let Some(roster)=(unsafe{Roster::current()}) else{return};
    if actor!=roster.local() || !(0..4).any(|i|roster.peer(i).is_some()) {return}
    unsafe{
        let find:unsafe extern "C" fn(u32,u32)->u32=transmute(base+0x227b3c);
        let process=find(network,6);
        if process==0 || byte(process+16)==0 || word(process+36)==0 {return}
        let emit:unsafe extern "C" fn(u32,u32)=transmute(base+0x200438);
        SENDING.store(tag,Ordering::Release);
        emit(process,actor);
        SENDING.store(0,Ordering::Release);
    }
}

// GU has already filled the position, HP, yaw and native attribute nibble.
// Only explicit royal updates use the final native dispatch from 9FC400.
// Other packets stay on GU's standard style-aware route.
extern "C" fn outgoing(packet:u32,target:u32)->u32 {
    let b=forge::mem::text_addr();
    let tag=SENDING.swap(0,Ordering::AcqRel);
    if tag==0 {return b+0x200520}
    let manager=word(b+0x21268dc);
    if manager!=0 && target!=0 && word(packet)==b+0x17423e4 {
        unsafe{
            ((packet+44) as *mut u32).write((word(packet+44)&0xf0)|tag);
            let dispatch:unsafe extern "C" fn(u32,u32,u32,u32,u32)->u32=transmute(b+0xbbabf4);
            dispatch(manager,packet,4160,4,target);
        }
    }
    b+0x20052c
}
extern "C" fn incoming(packet:u32,actor:u32)->u32 {
    let b=forge::mem::text_addr();
    let flags=word(packet+44);
    if (flags&0xffff0000==TAG || flags&0xff000000==FX) && word(packet)==b+0x17423e4 && royal_quest(b)!=0
        && mhgu_sdk::service::on_game_thread()
        && let Some(slot)=unsafe{Roster::current()}.and_then(|r|r.peer_index(actor)) {
        if flags&0xff000000==FX {
            let seq=(flags>>21)&7;
            let half=(flags>>20)&1;
            let part=((flags>>4)&0xfff0)|(flags&15);
            FX_IN.with(|all|{
                let v=&mut all[slot];
                if v.actor!=actor || v.seq!=seq {*v=Blast{actor,seq,..Default::default()};}
                if v.mask&(1<<half)==0 {
                    v.bits|=part<<(16*half);
                    v.mask|=1<<half;
                }
            });
            return b+0x20000c
        }
        let episode=(flags>>8) as u8;
        let kind=(flags&15) as u8;
        let pos=unsafe{((packet+16) as *const [f32;3]).read()};
        if episode!=0 && pos.iter().all(|v|v.is_finite()){
            INBOX.with(|inbox|if let Some(e)=inbox.iter_mut().find(|e|e.is_none()){
                *e=Some(Event{actor,slot,kind,episode,pos});
            });
        }
    }
    b+0x20000c
}
#[unsafe(naked)]
unsafe extern "C" fn emit_position(){
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}","vpush {{d0-d7}}",
        "add r0,sp,#104","bl {outgoing}",
        "vpop {{d0-d7}}","ldr lr,[sp,#20]","str r0,[sp,#20]",
        "pop {{r0-r3,r12}}","add r2,sp,#20","mov r3,#4","pop {{pc}}",
        outgoing=sym outgoing)
}
#[unsafe(naked)]
unsafe extern "C" fn read_position(){
    core::arch::naked_asm!(
        "push {{r0-r3,r12,lr}}","vpush {{d0-d7}}",
        "mov r0,r5","mov r1,r4","bl {incoming}",
        "vpop {{d0-d7}}","ldr lr,[sp,#20]","str r0,[sp,#20]",
        "pop {{r0-r3,r12}}","ldr r0,[r5,#16]","str r0,[r4,r1]","pop {{pc}}",
        incoming=sym incoming)
}
pub fn install(){
    let b=forge::mem::text_addr();
    // Both hooks are inside the functions, beyond the SDK's entry trampolines.
    let sites=[(0x200518,[0xe28d2010,0xe3a03004],emit_position as unsafe extern "C" fn()),
               (0x200004,[0xe5950010,0xe7840001],read_position as unsafe extern "C" fn())];
    for (site,expected,_) in sites {
        if unsafe{((b+site) as *const [u32;2]).read()}!=expected{return}
    }
    for (site,_,hook) in sites {
        let mut old=core::ptr::null();
        let link=unsafe{forge::sys::hook::forge_hook_create((b+site) as _,hook as _,&mut old)};
        if link.target.is_null() || link.detour.is_null() || link.original.is_null(){return}
    }
    READY.store(true,Ordering::Release);
}
