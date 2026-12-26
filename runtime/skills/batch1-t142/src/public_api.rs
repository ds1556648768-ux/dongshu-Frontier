//! Versioned game-thread service. Native equipment tables remain read-only.
use super::*;
use alloc::vec::Vec;
use core::{ptr, slice};

const OK:u32=0;
const INVALID:u32=1;
const WRONG_THREAD:u32=2;
const NO_HUNTER:u32=3;
const UNKNOWN_SOURCE:u32=4;
const INACTIVE:u32=5;
const NEED_CONTEXT:u32=6;
const UNSUPPORTED:u32=7;
const NO_SPACE:u32=8;
const EQUIPPED:u32=1;
const GRANTED:u32=2;
const ACTIVE:u32=4;
const CONTEXTUAL:u32=8;
const CAN_TRIGGER:u32=16;
const RED_BUFF:u32=32;
const BLUE_BUFF:u32=64;
const TARGET_STATE:u32=128;

#[path="../interface/frontier_skills_v1.rs"]
mod wire;
use wire::{Api,Grant,SkillState,NAME,MAGIC};

#[derive(Clone,Copy,PartialEq,Eq)]
struct Scope {hunter:u32,equip:u32,quest:u32,number:u32}
struct Entry {group:u32,source:u32,index:usize,level:i32,remaining:f64,until_revoked:bool}
struct Ledger {next:u32,sources:Vec<u32>,entries:Vec<Entry>,scope:Option<Scope>,elapsed:u32}
static LEDGER:Shared<Ledger>=Shared::new(Ledger{next:1,sources:Vec::new(),entries:Vec::new(),scope:None,elapsed:0});
static LIVE_CALC:AtomicU32=AtomicU32::new(0);

fn thread()->bool {mhgu_sdk::service::on_game_thread()}
unsafe fn scope(h:u32,eq:u32)->Option<Scope> {
    if h==0 || eq==0 {return None;}
    let scene=read::<u32>(addr(0x188ca48),0);
    if scene==0 || !matches!(read::<u32>(scene,28),5|6|8) {return None;}
    let manager=read::<u32>(addr(0x188ad90),0);
    if manager==0 {return None;}
    let quest=read::<u32>(manager,164);
    if quest==0 {return None;}
    let number=read::<u32>(quest,8);
    if number==0 {return None;}
    Some(Scope{hunter:h,equip:eq,quest,number})
}

fn quest_elapsed()->u32 {
    unsafe {
        let manager=read::<u32>(addr(0x188ad90),0);
        if manager==0 {0}else{read(manager,28)}
    }
}
fn refresh_fast(l:&Ledger) {
    let calc=l.scope.filter(|_|!l.entries.is_empty()).map_or(0,|scope|scope.equip+4);
    LIVE_CALC.store(calc,Relaxed);
}
pub fn clear_quest() {
    LEDGER.with(|ledger|{ledger.scope=None;ledger.entries.clear();refresh_fast(ledger);});
}

fn synchronize(scope:Scope) {
    unsafe {
        let h=scope.hunter;
        let eq=scope.equip;
        let pts=points::equipped(h,eq);
        STATE.with(|s|{
            if s.actor!=h || s.equip!=eq {*s=State{actor:h,equip:eq,..EMPTY};}
            if !pts.active[DODGE] {s.boost=0.;}
            if !pts.active[BLOCK] {s.blocked=0;}
            if !pts.active[BLOOD] {s.blood=0;s.heal_pending=0;}
            if !pts.active[CHARGE] {s.gauge=0.;s.charged=0.;s.fx_age=-1.;}
            if !pts.active[10] {s.assault=assault::Combo::ZERO;}
            if !pts.active[12] {s.onslaught=0;}
            s.points=pts;
        });
        breakthrough::tick(h,eq,0.);
        ice_field::tick(h,eq,hunter::area(h),read(h,64),0.);
        provocation::tick(h,eq,0.);
        lion::tick(h,eq,0.);
        dominance::refresh(h,eq);
    }
}

pub unsafe fn tick(h:u32,eq:u32,frames:f32) {
    if LIVE_CALC.load(Relaxed)==0 {return;}
    let now=scope(h,eq);
    let elapsed=quest_elapsed();
    let changed=LEDGER.with(|l|{
        let old=l.entries.len();
        if l.scope!=now || now.is_none() || elapsed<l.elapsed {
            l.entries.clear();l.scope=now;
        } else if frames.is_finite() && frames>0. {
            l.entries.retain_mut(|g| {
                if g.until_revoked {return true;}
                g.remaining-=f64::from(frames);
                g.remaining>0.
            });
        }
        l.elapsed=elapsed;
        refresh_fast(l);
        old!=l.entries.len()
    });
    if changed && let Some(now)=now {synchronize(now);}
}

fn index(tree:u32)->Option<usize> {
    tree.checked_sub(u32::from(points::FIRST_TREE)).filter(|&i|i<20).map(|i|i as usize)
}
fn legal(i:usize,level:i32)->bool {
    match i {CHEER=>matches!(level,-1|1),4|8=>(1..=2).contains(&level),13=>(1..=3).contains(&level),_=>level==1}
}
fn frames(value:f32)->u32 {libm::ceilf(value.max(0.)) as u32}
fn best(calc:u32,index:usize)->(i32,u32) {
    LEDGER.with(|l|{
        if !l.scope.is_some_and(|s|s.equip.checked_add(4)==Some(calc)) {return (0,0);}
        l.entries.iter().filter(|e|e.index==index).map(|e|{
            (e.level,if e.until_revoked {u32::MAX}else{libm::ceil(e.remaining.max(0.)) as u32},e.source,e.group)
        }).max_by_key(|&(level,time,source,group)|(level.abs(),time,core::cmp::Reverse(source),core::cmp::Reverse(group)))
          .map_or((0,0),|(level,time,_,_)|(level,time))
    })
}
pub fn granted(calc:u32,index:usize)->i32 {
    if calc!=0 && LIVE_CALC.load(Relaxed)==calc && thread() {best(calc,index).0}else{0}
}
pub fn grants_effect(calc:u32,id:u32)->bool {
    let (index,min)=match id {
        338=>(BLOOD,2),343=>(HUNGER,2),349=>(REFLECTION,2),350=>(REFLECTION,3),
        _=>{
            let Some(i)=points::EFFECTS.iter().position(|&e|e==id) else {return false;};
            (i,1)
        }
    };
    granted(calc,index).abs()>=min
}

fn current(actor:u32)->Result<Scope,u32> {
    if !thread() {return Err(WRONG_THREAD);}
    let h=local();
    if h==0 || (actor!=0 && actor!=h) {return Err(NO_HUNTER);}
    unsafe {scope(h,read(h,5060))}.ok_or(NO_HUNTER)
}
fn in_scope(now:Scope) {
    let elapsed=quest_elapsed();
    let changed=LEDGER.with(|l|{
        let changed=l.scope!=Some(now) || elapsed<l.elapsed;
        let had=changed && !l.entries.is_empty();
        if changed {l.entries.clear();l.scope=Some(now);refresh_fast(l);}
        l.elapsed=elapsed;
        had
    });
    if changed {synchronize(now);}
}

unsafe extern "C" fn open_source(output:*mut u32)->u32 {
    if !thread() {return WRONG_THREAD;}
    if output.is_null() {return INVALID;}
    let id=LEDGER.with(|l|{
        let id=l.next;
        l.next=l.next.checked_add(1)?;
        l.sources.push(id);
        Some(id)
    });
    let Some(id)=id else {return NO_SPACE;};
    ptr::write_unaligned(output,id);
    OK
}

extern "C" fn close_source(id:u32)->u32 {
    if !thread() {return WRONG_THREAD;}
    let removed=LEDGER.with(|l|{
        let Some(i)=l.sources.iter().position(|&s|s==id) else {return None;};
        l.sources.swap_remove(i);
        let before=l.entries.len();l.entries.retain(|e|e.source!=id);refresh_fast(l);
        Some(before!=l.entries.len())
    });
    let Some(changed)=removed else {return UNKNOWN_SOURCE;};
    if changed && let Ok(now)=current(0) {synchronize(now);}
    OK
}

extern "C" fn revoke_group(id:u32,group:u32)->u32 {
    if !thread() {return WRONG_THREAD;}
    let removed=LEDGER.with(|l|{
        if !l.sources.contains(&id) {return None;}
        let before=l.entries.len(); l.entries.retain(|e|e.source!=id || e.group!=group);refresh_fast(l);
        Some(before!=l.entries.len())
    });
    let Some(changed)=removed else {return UNKNOWN_SOURCE;};
    if changed && let Ok(now)=current(0) {synchronize(now);}
    OK
}

unsafe extern "C" fn set_group(id:u32,group:u32,input:*const Grant,count:u32)->u32 {
    if !thread() {return WRONG_THREAD;}
    if count==0 {return revoke_group(id,group);}
    if input.is_null() || count>20 || !input.is_aligned() {return INVALID;}
    if !LEDGER.with(|l|l.sources.contains(&id)) {return UNKNOWN_SOURCE;}
    let mut seen=0u32;
    let mut entries=Vec::with_capacity(count as usize);
    for grant in slice::from_raw_parts(input,count as usize) {
        let Some(i)=index(grant.tree) else {return INVALID;};
        if !legal(i,grant.level) || seen&(1<<i)!=0 {return INVALID;}
        seen|=1<<i;
        entries.push(Entry{source:id,group,index:i,level:grant.level,
            remaining:f64::from(grant.frames),until_revoked:grant.frames==0});
    }
    let now=match current(0) {Ok(now)=>now,Err(e)=>return e};
    in_scope(now);
    LEDGER.with(|l|{
        l.entries.retain(|e|e.source!=id || e.group!=group);
        l.entries.extend(entries);
        refresh_fast(l);
    });
    synchronize(now);
    OK
}

unsafe fn equipped_level(calc:u32,i:usize)->i32 {
    if i==points::LION_INDEX {return i32::from(points::native_total_for(calc,points::LION_TREE)>=10);}
    if i==RESOLVE {return i32::from(points::native_resolve(calc));}
    if i==CHEER {
        if !points::native_has(calc,points::CHEER_EFFECT) {return 0;}
        let points=points::native_total_for(calc,points::CHEER_TREE);
        return if points>=10 {1}else if points<=-10 {-1}else{0};
    }
    for (id,level) in [(338,2),(343,2),(350,3),(349,2)] {
        if matches!((i,id),(BLOOD,338)|(HUNGER,343)|(REFLECTION,350|349)) && points::native_has(calc,id) {return level;}
    }
    i32::from(points::native_has(calc,points::EFFECTS[i]))
}
fn effective(equipped:i32,grant:i32)->i32 {
    if equipped.abs()>=grant.abs(){equipped}else{grant}
}

unsafe extern "C" fn query(actor:u32,tree:u32,target:u32,part:u32,output:*mut SkillState)->u32 {
    let Some(i)=index(tree) else {return INVALID;};
    if output.is_null() {return INVALID;}
    let now=match current(actor) {Ok(now)=>now,Err(e)=>return e};
    in_scope(now);
    let h=now.hunter;
    let eq=now.equip;
    let mut s=snapshot();
    if (s.actor,s.equip)!=(h,eq) {s=EMPTY;}
    let calc=eq+4;
    let equipped_level=equipped_level(calc,i);
    let (granted_level,grant_frames)=best(calc,i);
    let effective_level=effective(equipped_level,granted_level);
    let mut r=SkillState{tree,equipped_points:i32::from(points::native_total_for(calc,tree as u16)),equipped_level,
        granted_level,effective_level,grant_frames,multiplier_bps:10000,..SkillState::default()};
    if equipped_level!=0 {r.flags|=EQUIPPED;}
    if granted_level!=0 {r.flags|=GRANTED;}
    if matches!(i,DODGE|FLOW|BLOCK|BLOOD|CHARGE|10|12|ICE_FIELD|points::LION_INDEX) {r.flags|=CAN_TRIGGER;}
    if effective_level!=0 {r.flags|=ACTIVE;}
    match i {
        CHEER=>{
            let (red,blue)=cheer::public_timers(h);
            if red>0. {r.flags|=RED_BUFF|ACTIVE;}
            if blue>0. {r.flags|=BLUE_BUFF|ACTIVE;}
            r.remaining_frames=frames(red); r.auxiliary_frames=frames(blue);
            r.attack=10*i32::from(effective_level>0)+15*i32::from(red>0.);
            r.defense=30*i32::from(effective_level<0)+60*i32::from(blue>0.);
        }
        _ if effective_level==0=>{},
        FLASH=>{r.affinity=30;r.progress=s.overflow.max(0) as u32;r.attack=i32::from(overflow_bonus(s.overflow));}
        DODGE=>{r.remaining_frames=frames(s.boost);if s.boost>0.{r.attack=40;}else{r.flags&=!ACTIVE;}}
        FLOW=>{r.parameter=i32::from(batch1::flow(contact::weapon(h)).unwrap_or(0));r.auxiliary=2;r.flags|=CONTEXTUAL;}
        BLOCK=>{r.attack=i32::from(s.blocked);r.progress=(s.blocked/8) as u32;r.parameter=40;if s.blocked==0 {r.flags&=!ACTIVE;}}
        BLOOD=>{r.attack=i32::from(s.blood);r.progress=(s.blood/3) as u32;r.parameter=if effective_level==2 {30}else{20};r.auxiliary=10;r.flags|=CONTEXTUAL;}
        CHARGE=>{r.remaining_frames=frames(s.charged);r.progress=s.gauge.max(0.) as u32;if s.charged>0.{r.rank=1;r.physical_zone=5;}else{r.flags&=!ACTIVE;}}
        RESOLVE=>{r.attack=50;r.affinity=60;r.critical_add_bps=5000;r.physical_zone=3;r.element_zone=i32::from(batch1::resolve_element(hunter::equipped_weapon(h)));}
        7=>{if dominance::drawn(calc,h){r.multiplier_bps=12000;r.parameter=20;}else{r.flags&=!ACTIVE;}}
        HUNGER=>{let rank=hunger::rank(calc,h);r.rank=u32::from(rank);r.parameter=i32::from(rank);r.auxiliary=25;
            if rank>0 {r.affinity=50;r.critical_add_bps=if rank==2 {1000}else{0};}else{r.flags&=!ACTIVE;}}
        9=>{r.flags|=CONTEXTUAL;r.flags&=!ACTIVE;r.multiplier_bps=11200;}
        10=>{r.rank=u32::from(s.assault.rank);r.progress=u32::from(s.assault.hits);r.remaining_frames=frames(s.assault.remaining);
             r.affinity=i32::from(assault::affinity(s.assault.rank));r.critical_add_bps=[0,500,1000][r.rank as usize];if r.rank==0{r.flags&=!ACTIVE;}}
        11=>{r.flags|=CONTEXTUAL;r.parameter=150;r.flags&=!ACTIVE;
             if let Some((p,t))=breakthrough::public_progress(h,eq,target,part) {r.flags|=TARGET_STATE;r.progress=u32::from(p);r.remaining_frames=frames(t);if p>=150 {r.flags|=ACTIVE;r.physical_zone=5;}}}
        12=>{r.progress=u32::from(s.onslaught);r.attack=i32::from(onslaught::attack(s.onslaught));r.rank=if r.attack==50{2}else if r.attack==20{1}else{0};if r.rank==0{r.flags&=!ACTIVE;}}
        REFLECTION=>{r.parameter=10+10*effective_level;r.flags|=CONTEXTUAL;r.flags&=!ACTIVE;}
        ICE_FIELD=>{let (rank,hits,remaining)=ice_field::public_progress(h,eq);r.rank=rank as u32;r.progress=u32::from(hits);
             r.remaining_frames=frames(remaining);r.parameter=3*rank as i32;r.auxiliary=[0,350,500,650][rank];if rank==0{r.flags&=!ACTIVE;}}
        15=>{r.flags|=CONTEXTUAL;r.flags&=!ACTIVE;r.parameter=1000;}
        16=>{r.flags|=CONTEXTUAL;r.flags&=!ACTIVE;r.parameter=45;r.auxiliary=1500;}
        17=>{let (hits,time,cooldown,holding)=provocation::public_progress(h,eq,target);r.progress=u32::from(hits);
             r.remaining_frames=frames(time);r.auxiliary_frames=frames(cooldown);r.flags|=CONTEXTUAL;
             if holding {r.multiplier_bps=9000;}else{r.flags&=!ACTIVE;}}
        points::LION_INDEX=>{let (rank,offense,defense,time)=lion::public_progress(h,eq);r.rank=u32::from(rank);r.progress=u32::from(offense);r.parameter=i32::from(defense);
             r.remaining_frames=frames(time);r.attack=i32::from(lion::attack(rank));r.affinity=i32::from(lion::affinity(rank));
             r.multiplier_bps=10000+500*u32::from(rank);if rank==0{r.flags&=!ACTIVE;}}
        _=>{},
    }
    ptr::write_unaligned(output,r);
    OK
}

extern "C" fn trigger(source:u32,actor:u32,tree:u32,rank:u32)->u32 {
    let Some(i)=index(tree) else {return INVALID;};
    let now=match current(actor) {Ok(now)=>now,Err(e)=>return e};
    if !LEDGER.with(|l|l.sources.contains(&source)) {return UNKNOWN_SOURCE;}
    in_scope(now);
    let h=now.hunter;
    let eq=now.equip;
    unsafe {
        if effective(equipped_level(eq+4,i),granted(eq+4,i))==0 {return INACTIVE;}
        let valid=match i {10|12=>(1..=2).contains(&rank),ICE_FIELD|points::LION_INDEX=>(1..=3).contains(&rank),
            DODGE|FLOW|BLOCK|BLOOD|CHARGE=>rank==1,_=>return UNSUPPORTED};
        if !valid {return INVALID;}
        if i==12 && !onslaught::ready(h,eq) {return NEED_CONTEXT;}
        if snapshot().actor!=h || snapshot().equip!=eq {synchronize(now);}
        if i==FLOW {
            let Some(amount)=batch1::flow(contact::weapon(h)) else {return NEED_CONTEXT;};
            let before=read::<i32>(h,10100);
            if read::<i32>(h,10104)<=0 {return NEED_CONTEXT;}
            hunter::restore_sharpness(h,amount);
            return if read::<i32>(h,10100)>before {OK}else{NEED_CONTEXT};
        }
        if i==ICE_FIELD {ice_field::public_activate(h,eq,rank as usize);return OK;}
        if i==points::LION_INDEX {lion::public_activate(h,eq,rank as usize);return OK;}
        let weapon=contact::weapon(h);
        if i==10 && !weapon.is_some_and(|w|assault::thresholds(w).is_some()) {return NEED_CONTEXT;}
        STATE.with(|s|match i {
            DODGE=>s.boost=batch1::dodge_duration(weapon),
            BLOCK=>s.blocked=batch1::guard_add(s.blocked,false),
            BLOOD=>s.blood=batch1::blood_add(s.blood),
            CHARGE=>{s.gauge=0.;s.charged=batch1::THUNDER_DURATION;},
            10=>if let Some(w)=weapon {s.assault.public_activate(w,rank as u8);},
            12=>s.onslaught=s.onslaught.max(if rank==2{300}else{30}),
            _=>{},
        });
        dominance::refresh(h,eq);
        OK
    }
}

static API:Api=Api{version:1,size:core::mem::size_of::<Api>() as u32,open_source,close_source,
    set_group,revoke_group,query,trigger};
pub fn publish() {
    if !unsafe {mhgu_sdk::service::publish(NAME,MAGIC,&API)} {
        forge::log::prelude::warn!("FrontierSkillsV1 service name already registered");
    }
}
