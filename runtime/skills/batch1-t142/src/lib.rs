//! MHGU 1.4.0 / FB08F1D20FD1204F. Local quest hunter only.
#![no_std]
#![allow(unsafe_op_in_unsafe_fn)]
extern crate alloc;
mod fhr;
use alloc::format;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use mhgu_sdk::{hunter, combat::damage, sync::Shared};
use forge::{imgui,sys::imgui::ImVec2};

mod benefits;
mod batch1;
mod dominance;
mod hunger;
mod status_pursuit;
mod assault;
mod breakthrough;
mod onslaught;
mod reflection;
mod ice_field;
mod opening;
mod provocation;
mod public_api;
mod cheer;
mod lion;

#[used]
#[unsafe(no_mangle)]
pub static FRONTIER_SKILLS_CREDIT:[u8;39]=*b"\xe5\x86\xbb\xe6\xa0\x91 | Frontier Skills T142 GU 1.4.0\x00";
mod consumption;
mod bow_consumption;
mod points;
mod native;
mod aura;
mod contact;
mod combat_events;
mod thunder;
mod zone_audit;
use points::Points;

unsafe fn read<T: Copy>(p:u32,offset:u32)->T {
    ((p+offset) as *const T).read_unaligned()
}
fn addr(offset:u32)->u32 {forge::mem::text_addr()+offset}
fn local()->u32 {
    unsafe {
        hunter::local().filter(|&h| hunter::is_quest(h) && hunter::is_alive(h)).unwrap_or(0)
    }
}
const FLASH:usize=0;
const DODGE:usize=1;
const FLOW:usize=2;
const BLOCK:usize=3;
const BLOOD:usize=4;
const CHARGE:usize=5;
const RESOLVE:usize=6;
const HUNGER:usize=8;
const REFLECTION:usize=13;
const ICE_FIELD:usize=14;
const CHEER:usize=(points::CHEER_TREE-points::FIRST_TREE) as usize;
const THRESHOLD:[i16;20]=[10,15,15,10,10,10,10,10,10,10,10,10,10,10,10,10,10,10,10,10];
const NAMES:[&str;20]=["闪转","巧击","巧流","雌伏","吸血","缠雷","不退","斗霸","断食","异常追击","幕无","一点突破","猛进","反射","冰界创生","空隙","消费特效","煽动","喝","狮子奋迅"];
const EMPTY:State=State{fx_age:-1.,actor:0,equip:0,points:Points::ZERO,pos:[0.;3],area:255,
    boost:0.,blocked:0,blood:0,gauge:0.,charged:0.,evaded:false,inv:0.,tick:0,
    hits:0,evades:0,guards:0,heals:0,overflow:0,heal_pending:0,dominance:false,hunger:0,assault:assault::Combo::ZERO,onslaught:0};
static STATE:Shared<State>=Shared::new(EMPTY);
static READY:AtomicU32=AtomicU32::new(0);
#[derive(Clone,Copy)]
struct State {
    fx_age:f32,
    actor:u32,equip:u32,points:Points,pos:[f32;3],area:u8,
    boost:f32,blocked:i16,blood:i16,gauge:f32,charged:f32,evaded:bool,inv:f32,tick:u32,
    hits:u32,evades:u32,guards:u32,heals:u32,overflow:i16,heal_pending:i32,
    dominance:bool,hunger:u8,assault:assault::Combo,onslaught:u16,
}
impl State {
    fn active(&self,i:usize)->bool {self.points.active[i]}
    fn charge(&mut self,n:f32) {
        if self.active(CHARGE) && self.charged==0. {
            self.gauge+=n;
            if self.gauge>=100. {self.gauge=0.;self.charged=batch1::THUNDER_DURATION;}
        }
    }
    fn knockback(&mut self) {
        self.blocked=0;self.blood=0;self.gauge=0.;self.charged=0.;self.fx_age=-1.;
    }
    fn bonus(&self)->i16 {self.blocked+self.blood+if self.boost>0. {batch1::DODGE_ATTACK}else{0}}
}
fn snapshot()->State {STATE.with(|s|*s)}

// Tick only during an active GU collision pass.
unsafe fn update(h:u32) {
    let eq=read::<u32>(h,5060);
    if eq==0 {STATE.with(|s|*s=EMPTY);return;}
    let advance=mhgu_sdk::combat::collision::scene_frames();
    public_api::tick(h,eq,advance);
    let prev=snapshot();
    let area=hunter::area(h);
    let pos=read::<[f32;3]>(h,64);
    let inv=read::<f32>(h,11072);
    let changed=prev.actor!=h || prev.equip!=eq;
    let pts=if changed || prev.tick%30==0 {points::equipped(h,eq)} else {prev.points};
    let dominant=dominance::drawn(eq+4,h);
    let hunger=hunger::rank(eq+4,h);
    let onslaught_ready=onslaught::ready(h,eq);
    let (heal,assault_rank,onslaught_attack)=STATE.with(|s|{
        if changed || pts!=s.points { *s=State{actor:h,equip:eq,points:pts,..EMPTY}; }
        s.tick=s.tick.wrapping_add(1);
        if inv<=0. || inv>s.inv+0.1 {s.evaded=false;}
        s.inv=inv;
        s.boost=batch1::decay(s.boost,advance);
        s.charged=batch1::decay(s.charged,advance);
        if s.area==area {
            let dx=pos[0]-s.pos[0];let dz=pos[2]-s.pos[2];
            let distance=libm::sqrtf(dx*dx+dz*dz);
            if distance<60. {s.charge(distance/250.);}
        }
        if s.charged==0. {s.fx_age=-1.;}
        s.pos=pos;s.area=area;
        s.dominance=dominant;
        s.hunger=hunger;
        s.assault.tick(h,advance);
        if !onslaught_ready {s.onslaught=0;}
        (core::mem::take(&mut s.heal_pending),s.assault.rank,onslaught::attack(s.onslaught))
    });
    breakthrough::tick(h,eq,advance);
    ice_field::tick(h,eq,area,pos,advance);
    provocation::tick(h,eq,advance);
    cheer::tick(h,eq,advance);
    lion::tick(h,eq,advance);
    dominance::drain(h,dominant,advance);
    if prev.dominance!=dominant || prev.hunger!=hunger || prev.assault.rank!=assault_rank ||
        onslaught::attack(prev.onslaught)!=onslaught_attack ||
        (changed && (dominant || hunger!=0)) {
        dominance::refresh(h,eq);
    }
    aura::tick(h,prev,snapshot());
    if heal>0 {
        let recover:unsafe extern "C" fn(u32,i32)->u32=core::mem::transmute(addr(0x2f4930));
        recover(h,heal);
    }
}

// GU calculates status, equipment previews and live hunters through E3FF8.
// Never require an actor for a passive effect. Only short-lived combat bonuses
// belong to the current quest hunter.
// Copy values on the game thread. A status preview may have no actor.
#[derive(Clone,Copy)]
struct Report { points:Points,base:i16,input:i16,attack:i16,before:i16,after:i16 }
static REPORTS:Shared<[Option<Report>;3]>=Shared::new([None;3]);
unsafe fn report(calc:u32,before:i16)->Report {
    Report{points:points::from_calc(calc),base:read(calc,332),input:weapon_stat_value(calc),
        attack:read(calc,826),before,after:read(calc,828)}
}
unsafe fn stat(calc:u32,offset:u32,value:i16){
    ((calc+offset) as *mut i16).write_unaligned(value);
    let base=read::<i16>(calc,offset-494);
    let flag:u32=if value>base {1}else if value<base {2}else{0};
    ((calc+944+2*(offset-826)) as *mut u32).write_unaligned(flag);
}
// Group A: return a boosted weapon raw, never edit the stored base or
// the previous result. E23C8 asks twice (input and colour comparison).
#[forge::hook(offset=0xe0b54)]
unsafe fn weapon_stat(calc:u32,index:u32)->i32 {
    let value=original!(calc,index);
    if index==0 && read::<u32>(calc,328)!=15 && points::resolve(calc) {
        value+batch1::RESOLVE_ATTACK
    } else {value}
}
unsafe fn flash_active(calc:u32)->bool {
    let has:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0xe0da0));
    has(calc,points::EFFECTS[FLASH])!=0 || public_api::grants_effect(calc,points::EFFECTS[FLASH])
}
fn overflow_bonus(excess:i16)->i16 {batch1::overflow(excess)}

// E3FF8 computes all native affinity contributions in s16 before comparing
// against the native upper bound in s0 at E43FC. Only observe the value;
// the displaced instructions and the original clamp execute unchanged.
#[derive(Clone,Copy)]
struct AffinityRead{calc:u32,hunter:u32,raw:Option<i16>}
static AFFINITY_CALL:Shared<Option<AffinityRead>>=Shared::new(None);
static AFFINITY_EARLY:Shared<Option<AffinityRead>>=Shared::new(None);
impl AffinityRead{
    fn new(calc:u32,hunter:u32)->Self{Self{calc,hunter,raw:None}}
    fn matches(self,calc:u32,hunter:u32)->bool{self.calc==calc && self.hunter==hunter}
}
extern "C" fn observe_affinity(calc:u32,bits:u32)->u32 {
    if mhgu_sdk::service::on_game_thread() {
        let raw=f32::from_bits(bits);
        if raw.is_finite() && (f32::from(i16::MIN)..=f32::from(i16::MAX)).contains(&raw) {
            AFFINITY_CALL.with(|entry| {
                if let Some(e)=entry.as_mut().filter(|e|e.calc==calc) {e.raw=Some(raw as i16);}
            });
        }
    }
    addr(0xe4404)
}
#[unsafe(naked)]
unsafe extern "C" fn native_affinity_before_cap(){
    core::arch::naked_asm!(
        "push {{r0-r3,r4,lr}}","vpush {{d0-d7}}","vmrs r2,fpscr","push {{r2,r3}}",
        "mov r0,r4","vmov r1,s16","bl {observe}","mov ip,r0",
        "pop {{r2,r3}}","vmsr fpscr,r2","vpop {{d0-d7}}","pop {{r0-r3,r4,lr}}",
        "vcmpe.f32 s0,s16","mov r1,#0x33c","bx ip",observe=sym observe_affinity
    );
}
fn affinity_at(native:i16,pre_cap:Option<i16>,resolve:bool,flash:bool,hunger:bool,assault:i16)->(i16,i16){
    let (display, fallback)=batch1::affinity(native,resolve,flash,hunger,assault);
    let overflow=pre_cap.map_or(fallback,|raw|batch1::affinity(raw,resolve,flash,hunger,assault).1);
    (display,overflow)
}

// Group B. GU has applied the horn song, but has not tested low HP yet.
// E1FE4 cleared attack to zero. Request the native affinity roll early
// only for Flash. E3FF8 does not read or change attack.
extern "C" fn after_song(calc:u32,h:u32,bits:u32)->u64 {
    let s=snapshot();
    let live=h!=0 && s.actor==h && s.equip+4==calc;
    let lion=lion::rank(calc,h);
    let mut bonus=if live {s.bonus()}else{0};
    bonus+=lion::attack(lion);
    if live && unsafe {onslaught::ready(h,s.equip)} {bonus+=onslaught::attack(s.onslaught);}
    unsafe {
        if flash_active(calc) {
            let roll:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0xe3ff8));
            let capture=mhgu_sdk::service::on_game_thread();
            let prior=if capture {
                AFFINITY_EARLY.with(|v|v.replace(AffinityRead::new(calc,h)))
            }else{None};
            roll(calc,h);
            let real=if capture {
                AFFINITY_EARLY.with(|v|core::mem::replace(v,prior))
                    .filter(|e|e.matches(calc,h)).and_then(|e|e.raw)
            }else{None};
            let (_,excess)=affinity_at(read(calc,828),real,points::resolve(calc),true,hunger::rank(calc,h)!=0,assault::affinity(assault::rank(calc,h))+lion::affinity(lion));
            bonus+=overflow_bonus(excess);
        }
    }
    let value=f32::from_bits(bits)+bonus as f32;
    let value=if dominance::drawn(calc,h) {value*dominance::ATTACK_RATE} else {value};
    ((addr(0xe2a84) as u64)<<32)|u64::from(value.to_bits())
}
#[unsafe(naked)]
unsafe extern "C" fn song_end(){
    core::arch::naked_asm!(
        "push {{r4,lr}}","mov r0,r9","mov r1,r11","vmov r2,s16",
        "bl {after_song}","vmov s16,r0","mov ip,r1","pop {{r4,lr}}",
        "movw r0,#0x13d6","cmp r8,#0","bx ip",after_song=sym after_song
    );
}

#[forge::hook(offset=0xe3ff8)]
unsafe fn stats(calc:u32,h:u32)->u32 {
    let capture=mhgu_sdk::service::on_game_thread();
    let prior=if capture {
        AFFINITY_CALL.with(|v|v.replace(AffinityRead::new(calc,h)))
    }else{None};
    let result=original!(calc,h);
    let raw=if capture {
        AFFINITY_CALL.with(|v|core::mem::replace(v,prior))
             .filter(|e|e.matches(calc,h)).and_then(|e|e.raw)
    }else{None};
    let atk=read::<i16>(calc,826);
    if atk==0 {
        if capture {
            AFFINITY_EARLY.with(|v| {
                if let Some(e)=v.as_mut().filter(|e|e.matches(calc,h)) {e.raw=raw;}
            });
        }
        return result; // early Flash query, leave the native output untouched
    }
    let flash=flash_active(calc);
    let resolve=points::resolve(calc);
    let before=read::<i16>(calc,828);
    let hunger=hunger::rank(calc,h)!=0;
    let assault=assault::affinity(assault::rank(calc,h))+lion::affinity(lion::rank(calc,h));
    if flash || resolve || hunger || assault!=0 {
        let (aff,excess)=affinity_at(before,raw,resolve,flash,hunger,assault);
        stat(calc,828,aff);
        if h!=0 {STATE.with(|s|if h==s.actor && s.equip+4==calc {s.overflow=excess;});}
        // Previews without an actor skip the entire song/multiplier block.
        let extra=if h==0 {overflow_bonus(excess)}else{0};
        stat(calc,826,atk.saturating_add(extra).min(1600));
    }
    {
        let actor=if mhgu_sdk::service::on_game_thread() && READY.load(Relaxed)!=0 {hunter::local().unwrap_or(0)}else{0};
        let src=if actor!=0 && read::<u32>(actor,5060)+4==calc {
            if hunter::is_quest(actor) {1}else{0}
        }else{2};
        if src!=2 || h==0 || actor==0 {
            let row=report(calc,before);
            REPORTS.with(|r|r[src]=Some(row));
        }
    }
    result
}
unsafe fn weapon_stat_value(calc:u32)->i16 {
    let get:unsafe extern "C" fn(u32,u32)->i32=core::mem::transmute(addr(0xe0b54));
    get(calc,0) as i16
}

extern "C" fn hit(event:&damage::HunterDamage) {
    if !event.local || event.amount==0 {return;}
    let h=local();let s=snapshot();
    if h==0 || s.actor!=h {return;}
    let rank=if s.points.blood2 {2} else if s.active(BLOOD){1}else{0};
    let heal=rank>0 && unsafe {mhgu_sdk::scene::random_u32()}%100 < if rank==2 {30}else{20};
    STATE.with(|s|{
        s.hits=s.hits.wrapping_add(1);
        s.charge(3.);
        if heal {
            s.heals=s.heals.wrapping_add(1);
            s.heal_pending=(s.heal_pending+(event.amount/10).clamp(1,10) as i32).min(150);
            s.blood=batch1::blood_add(s.blood);
        }
    });
}
extern "C" fn ready(){
    aura::bind();
    if damage::observe_hunter_damage(hit) { READY.store(1,Relaxed); }
}
#[forge::entry]
fn start(){
    mhgu_sdk::scene::when_ready(ready);
    let base=forge::mem::text_addr();
    forge::install_hook!(base,weapon_stat);
    forge::install_hook!(base,stats);
    unsafe {
        forge::sys::hook::forge_hook_create((base+0xe2a7c) as _,song_end as _,core::ptr::null_mut());
        if read::<u32>(base,0xe43fc)==0xeeb40ac8 && read::<u32>(base,0xe4400)==0xe3a01fcf {
            forge::sys::hook::forge_hook_create((base+0xe43fc) as _,native_affinity_before_cap as _,core::ptr::null_mut());
        }
    }
    native::install(base);
    contact::install(base);
    thunder::install(base);
    benefits::install(base);
    hunger::install(base);
    status_pursuit::install(base);
    assault::install(base);
    breakthrough::install(base);
    reflection::install(base);
    onslaught::install(base);
    cheer::install(base);
    ice_field::install(base);
    consumption::install(base);
    bow_consumption::install(base);
    public_api::publish();
}
#[forge::imgui_render]
fn menu(){
    if !imgui::tree_node(c"Frontier Skills / 边境技能"){return;}
    zone_audit::settings();
    let s=snapshot();
    imgui::text(if READY.load(Relaxed)!=0 {"GU 1.4  ·  命中服务已连接"}else{"命中服务未连接，请核对 SDK"});
    imgui::text("T142 第一批 · 各来源最近一次结算");
    let reports=REPORTS.with(|r|*r);
    for (i,label) in ["本机非任务","本机任务","其他配装（含试穿）"].iter().enumerate() {
        if let Some(r)=reports[i] {
            imgui::text(&format!("{}  不退 {} 点  {}  基础 {} → {}  攻击 {}  会心 {}% → {}%",
                label,r.points.total(RESOLVE),if r.points.active[RESOLVE] {"发动"}else{"未发动"},
                r.base,r.input,r.attack,r.before,r.after));
        }
    }
    imgui::text(&format!("缠雷资源 {}",["未绑定","已注册","预载","就绪"][aura::status() as usize]));
    let selected=if s.actor!=0 && reports[1].is_some() {1}else if reports[0].is_some(){0}else{2};
    let Some(r)=reports[selected] else {
        imgui::text("尚未取得对应装备数据");
        imgui::tree_pop();return;
    };
    let pts=r.points;
    imgui::text(["本机非任务技能点","本机任务技能点","其他配装技能点（含试穿）"][selected]);
    for i in 0..NAMES.len() {
        let tier2=(i==BLOOD && pts.blood2) || (i==HUNGER && pts.hunger2);
        let status=if i==CHEER && pts.active[i] && pts.total(i)<=-10 {"青魂"}
            else if i==CHEER && pts.active[i] && pts.total(i)>=10 {"赤魂"}
            else if tier2 {"发动 +2"}else if pts.active[i] {"发动"}else{"未发动"};
        imgui::text(&format!("{}    {} / {}   {}",NAMES[i],pts.total(i),if tier2 {20}else if i==CHEER && pts.total(i)<0 {-10}else{THRESHOLD[i]},status));
    }
    imgui::text(&format!("命中 {}   回避 {}   防御 {}   吸血触发 {}   溢出会心 {}%",s.hits,s.evades,s.guards,s.heals,s.overflow));
    if s.equip!=0 && pts.active[points::LION_INDEX] {
        imgui::text(&format!("狮子奋迅 {} 阶",lion::rank(s.equip+4,s.actor)));
    }
    if pts.active[ICE_FIELD] {
        let (stage,hits)=ice_field::progress();
        imgui::text(&format!("冰界创生 {} 阶，累计直接命中 {}",stage,hits));
    }
    if pts.active[12] {
        imgui::text(&format!("猛进 {} / 300，攻击 +{}",s.onslaught,onslaught::attack(s.onslaught)));
    }
    if pts.active[10] {
        imgui::text(&format!("幕无 {} 阶，连续命中 {}，剩余 {:.1} 秒",s.assault.rank,s.assault.hits,s.assault.remaining/60.));
    }
    imgui::tree_pop();
}
#[forge::imgui_free_render]
fn overlay(){
    let s=snapshot();
    if s.actor==0 || !(s.active(CHARGE)||s.bonus()!=0) {return;}
    let list=imgui::DrawList::background();
    let mut text=format!("巧击 {}f   雌伏 +{}   吸血 +{}",s.boost,s.blocked,s.blood);
    if s.active(CHARGE) {
        if s.charged!=0. { text.push_str(&format!("   缠雷 {}f",s.charged)); }
        else {text.push_str(&format!("   缠雷 {}%",s.gauge as u32));}
    }
    list.add_text(ImVec2::new(24.,156.),0xff80eaff,&text);
}
