//! GU 1.4 native map-request resolver. Never writes bank pointers or playback state.
#[allow(dead_code)]
#[path="../map_bgm.rs"]
mod rules;
use core::sync::atomic::{AtomicU32,Ordering};
use mhgu_sdk::{scene::Scene,service};
use rules::{Choice,M89D,ROYAL};

const RESOLVER:u32=0x4e5f40;
const PREFIX:[u32;3]=[0xe92d4010,0xe1a04002,0xe3510012];
const MAP_BANK:usize=6796;
const LOOKUP:u32=0xb6d72c;
const STOP:u32=19;
// Diagnostics only. No previous decision is reused by the resolver.
static LAST:AtomicU32=AtomicU32::new(u32::MAX);

fn verified_stop(sound:u32)->bool{
    // mpResStrmMap is owned by GU. Only inspect the ready table during its resolver.
    unsafe {
        let bank=((sound as usize+MAP_BANK) as *const u32).read();
        if bank==0{return false}
        let flags=AtomicU32::from_ptr((bank as usize+80) as *mut u32).load(Ordering::Acquire);
        if flags&0x51!=1{return false}
        let lookup:unsafe extern "C" fn(u32,u32)->*const u32=
            core::mem::transmute(forge::mem::text_addr()+LOOKUP);
        let row=lookup(bank,STOP);
        !row.is_null() && row.read()==STOP && row.add(2).read()==0 && row.add(4).read()==0
    }
}

#[forge::hook(offset = 0x4e5f40)]
unsafe fn resolve_map(sound:u32,map:u32,area:u32)->u32 {
    let native=original!(sound,map,area);
    if sound==0 || map!=89 || area>1 || !service::on_game_thread() || native>1 {
        return native
    }
    let Some(Scene::Quest(q))=Scene::current() else{return native};
    if q.map_id().0!=89 || q.is_night() || u32::from(q.area())!=area{return native}
    let quest=q.number();
    let tag=match quest{11023649=>1,11900132=>2,11921746=>3,_=>return native};
    let choice=rules::select(&ROYAL,quest,89,false,q.area(),native as u16);
    let output=match choice{
        Choice::Silence if verified_stop(sound)=>STOP,
        Choice::Play{bank:M89D,request:1} if native==1=>1,
        _=>native,
    };
    let token=(tag<<24)|(area<<16)|(native<<8)|output;
    if LAST.swap(token,Ordering::Relaxed)!=token{
        forge::log::prelude::info!("DS142 map quest={} m89d area={} original={} selected={}",quest,area,native,output);
    }
    output
}

pub(super) fn install(){
    let base=forge::mem::text_addr();
    if unsafe{((base+RESOLVER) as *const [u32;3]).read()}!=PREFIX{
        forge::log::prelude::error!("DS142 map resolver unavailable; native retained");
        return
    }
    forge::install_hook!(base,resolve_map);
    forge::log::prelude::info!("DS142 map resolver install requested");
}
