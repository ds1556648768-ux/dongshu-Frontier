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

use crate::bindings::map_audio::{self, Api, Cue, Key, Rule, Select, MAX_CUES};
use alloc::vec::Vec;
use mhgu_sdk::sync::Shared;

// Native committed carrier and room, as used by the resolver's caller.
const AREA_SYSTEM: u32 = 0x188ca48;
const ACTIVE_CARRIER_AREA: usize = 72;
const STREAM_MODE: usize = 6805;
type Lookup = unsafe extern "C" fn(u32, u32) -> *const u32;

#[derive(Clone, Copy)]
struct Binding {
    rule: Rule,
    select: Select,
}

static BINDINGS: Shared<Vec<Binding>> = Shared::new(Vec::new());
static API: Api = Api { register, unregister };

fn royal_scope(key: &Key) -> bool {
    key.logical_map == 89 && key.carrier == 89 && key.night == 0 && key.area <= 1 &&
        matches!(key.quest, 11023649 | 11900132 | 11921746)
}

extern "C" fn register(rule: &Rule, select: Select) -> bool {
    let key = &rule.key;
    let count = rule.cue_count as usize;
    if !service::on_game_thread() || key.quest == 0 || key.logical_map >= 100 ||
        key.night > 1 || key.carrier >= 255 || key.area >= 255 ||
        rule.stream_mode > 255 || !(1..=MAX_CUES).contains(&count) || royal_scope(key) {
        return false
    }
    let cues = &rule.cues[..count];
    if cues.iter().enumerate().any(|(i, cue)| {
        cues[..i].iter().any(|prev| prev.request == cue.request)
    }) {
        return false
    }
    BINDINGS.with(|bindings| {
        if let Some(existing) = bindings.iter().find(|entry| entry.rule.key == *key) {
            return existing.rule == *rule && core::ptr::fn_addr_eq(existing.select, select)
        }
        bindings.push(Binding { rule: *rule, select });
        true
    })
}

extern "C" fn unregister(key: &Key, select: Select) -> bool {
    if !service::on_game_thread() {
        return false
    }
    BINDINGS.with(|bindings| {
        let Some(index) = bindings.iter().position(|b| {
            b.rule.key == *key && core::ptr::fn_addr_eq(b.select, select)
        }) else { return false };
        bindings.remove(index);
        true
    })
}

fn ready_bank(sound: u32) -> Option<u32> {
    // GU owns this pointer. It is only read within the native resolver call.
    let bank = unsafe { ((sound as usize + MAP_BANK) as *const u32).read() };
    if bank == 0 {
        return None
    }
    let flags = unsafe { AtomicU32::from_ptr((bank as usize + 80) as *mut u32) }
        .load(Ordering::Acquire);
    (flags & 0x51 == 1).then_some(bank)
}

fn lookup(bank: u32, request: u32) -> *const u32 {
    let find: Lookup = unsafe { core::mem::transmute(forge::mem::text_addr() + LOOKUP) };
    unsafe { find(bank, request) }
}

fn verified_cue(bank: u32, cue: &Cue) -> bool {
    let row = lookup(bank, cue.request);
    !row.is_null() && unsafe {
        row.read() == cue.request && row.add(1).read() == cue.kind &&
        row.add(2).read() == cue.tracks && row.add(23).read() == cue.wave
    }
}

fn registered_output(sound: u32, key: &Key) -> u32 {
    let binding = BINDINGS.with(|bindings| {
        bindings.iter().find(|b| b.rule.key == *key).copied()
    });
    let Some(binding) = binding else { return key.original };
    let system = unsafe { ((forge::mem::text_addr() + AREA_SYSTEM) as *const u32).read() };
    if system == 0 || unsafe {
        ((system as usize + ACTIVE_CARRIER_AREA) as *const [u8; 2]).read()
    } != [key.carrier as u8, key.area as u8] {
        return key.original
    }
    let mode = unsafe { ((sound as usize + STREAM_MODE) as *const u8).read() };
    if u32::from(mode) != binding.rule.stream_mode {
        return key.original
    }
    let Some(bank) = ready_bank(sound) else { return key.original };
    let cues = &binding.rule.cues[..binding.rule.cue_count as usize];
    if !cues.iter().all(|cue| verified_cue(bank, cue)) {
        return key.original
    }
    let selected = (binding.select)(key);
    if cues.iter().any(|cue| cue.request == selected) {
        selected
    } else {
        key.original
    }
}

fn verified_stop(sound: u32) -> bool {
    let Some(bank) = ready_bank(sound) else { return false };
    let row = lookup(bank, STOP);
    !row.is_null() && unsafe { row.read() == STOP && row.add(2).read() == 0 && row.add(4).read() == 0 }
}

#[forge::hook(offset = 0x4e5f40)]
unsafe fn resolve_map(sound:u32,map:u32,area:u32)->u32 {
    let native=original!(sound,map,area);
    if sound == 0 || !service::on_game_thread() {
        return native
    }
    let Some(Scene::Quest(q)) = Scene::current() else { return native };
    if u32::from(q.area()) != area {
        return native
    }
    let quest = q.number();
    let key = Key {
        quest,
        logical_map: u32::from(q.map_id().0),
        night: u32::from(q.is_night()),
        carrier: map,
        area,
        original: native,
    };
    if !royal_scope(&key) {
        return registered_output(sound, &key)
    }
    if native > 1 {
        return native
    }
    let tag = match quest { 11023649 => 1, 11900132 => 2, _ => 3 };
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
    if !unsafe { service::publish(map_audio::NAME, map_audio::MAGIC, &API) } {
        forge::log::prelude::error!("MBG1 service publication failed");
    }
    forge::log::prelude::info!("DS142 map resolver install requested");
}
