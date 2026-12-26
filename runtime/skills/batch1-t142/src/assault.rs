//! Assault advances only on the native per-contact positive damage queue.
use super::*;
use alloc::vec::Vec;
use batch1::Weapon;

#[derive(Clone,Copy)]
pub struct Combo {
    weapon:Option<Weapon>,
    pub hits:u8,
    pub rank:u8,
    pub remaining:f32,
}

impl Combo {
    pub const ZERO:Self=Self{weapon:None,hits:0,rank:0,remaining:0.};

    pub fn tick(&mut self,h:u32,frames:f32){
        if self.remaining==0. {return;}
        self.remaining=batch1::decay(self.remaining,frames);
        if self.remaining==0. || self.weapon!=contact::weapon(h) {*self=Self::ZERO;}
    }

    pub fn public_activate(&mut self,weapon:Weapon,rank:u8) {
        let Some((first,second))=thresholds(weapon) else {return;};
        if self.weapon!=Some(weapon) {*self=Self::ZERO;}
        self.weapon=Some(weapon);
        self.rank=self.rank.max(rank);
        self.hits=self.hits.max(if rank>=2 {second}else{first});
        self.remaining=600.;
    }

    fn landed(&mut self,weapon:Weapon,first:u8,second:u8){
        if self.weapon!=Some(weapon) {*self=Self::ZERO;}
        self.weapon=Some(weapon);
        self.hits=self.hits.saturating_add(1).min(second);
        self.rank=if self.hits>=second {2}else if self.hits>=first {1}else{0};
        self.remaining=600.;
    }
}

// FZ thresholds per weapon. Charge Blade, Insect Glaive and Accel Axe use GU
// adapted rows. Kinsect contact and world followups are not direct damage.
pub fn thresholds(weapon:Weapon)->Option<(u8,u8)> {
    Some(match weapon {
        Weapon::Native(0)=>(7,21),
        Weapon::Native(1)=>(20,46),
        Weapon::Native(2)=>(8,28),
        Weapon::Native(3|9)=>(13,36),
        Weapon::Native(4)=>(28,76),
        Weapon::Native(6)=>(36,98),
        Weapon::Native(7)=>(14,38),
        Weapon::Native(8|14)|Weapon::Custom(18)=>(13,36),
        Weapon::Native(10)=>(16,48),
        Weapon::Native(11|13)=>(16,38),
        Weapon::Native(12)=>(11,32),
        Weapon::Custom(16)=>(11,30),
        Weapon::Custom(17)=>(15,36),
        _=>return None,
    })
}

pub fn rank(calc:u32,h:u32)->u8 {
    if h==0 || !mhgu_sdk::service::on_game_thread() {return 0;}
    STATE.with(|s|if s.actor==h && s.equip.checked_add(4)==Some(calc) {s.assault.rank}else{0})
}

pub fn actor_rank(h:u32)->u8 {
    if h==0 || !mhgu_sdk::service::on_game_thread() {return 0;}
    STATE.with(|s|if s.actor==h {s.assault.rank}else{0})
}

pub fn affinity(rank:u8)->i16 {match rank {1=>20,2=>30,_=>0}}
pub fn critical(rank:u8)->f32 {match rank {1=>0.05,2=>0.10,_=>0.}}

static ACCEPTED:Shared<Vec<(u32,u16,u32)>>=Shared::new(Vec::new());

pub fn begin_pass(){
    if mhgu_sdk::service::on_game_thread() {ACCEPTED.with(|contacts|contacts.clear());}
}

unsafe fn landed(hit:u32,target:u32,part:u32,queued:i32){
    if queued<=0 || hit==0 || target==0 || part==0 || !mhgu_sdk::service::on_game_thread() ||
        read::<u8>(hit,109)!=1 {return;}
    let h=local();
    if h==0 {return;}
    let eq=read::<u32>(h,5060);
    if eq==0 {return;}
    let assault=points::has(eq+4,points::ASSAULT_EFFECT);
    let breakthrough=points::has(eq+4,points::BREAKTHROUGH_EFFECT);
    let onslaught=points::has(eq+4,points::ONSLAUGHT_EFFECT);
    let ice_field=points::has(eq+4,points::ICE_FIELD_EFFECT);
    let provocation=points::has(eq+4,points::PROVOCATION_EFFECT);
    let lion=lion::active(eq);
    if !assault && !breakthrough && !onslaught && !ice_field && !provocation && !lion {return;}
    let Some(weapon)=contact::weapon(h) else {return;};
    if !status_pursuit::direct_contact(h,hit,weapon) {return;}
    let contact=(hit,read::<u16>(hit,52),target);
    if !ACCEPTED.with(|contacts|{
        if contacts.contains(&contact) {return false;}
        contacts.push(contact);
        true
    }) {return;}
    if breakthrough {breakthrough::landed(h,eq,hit,target,read(part,8));}
    if ice_field {ice_field::landed(h,eq);}
    if provocation {provocation::landed(h,eq,target);}
    if (onslaught || lion) && let Some(motion)=breakthrough::points_for_hit(h,hit) {
        if onslaught {onslaught::advance(h,eq,motion);}
        if lion {lion::landed(h,eq,motion);}
    }
    if !assault {return;}
    let Some((first,second))=thresholds(weapon) else {return;};
    let refresh=STATE.with(|s|{
        if s.actor!=h || s.equip!=eq {return false;}
        let rank=s.assault.rank;
        s.assault.landed(weapon,first,second);
        rank!=s.assault.rank
    });
    if refresh {dominance::refresh(h,eq);}
}

extern "C" fn accepted(hit:u32,target:u32,queued:i32,resume:u32,part:u32)->u32 {
    unsafe {landed(hit,target,part,queued); }
    addr(resume)
}

macro_rules! queue_return {
    ($name:ident,$target:literal,$part:literal,$resume:literal)=>{
        #[unsafe(naked)]
        unsafe extern "C" fn $name(){
            core::arch::naked_asm!(
                $part,"push {{r0-r4,lr}}","vpush {{d0-d7}}","sub sp,sp,#8","str ip,[sp]",
                "mov r2,r0","mov r0,r6",$target,
                "movw r3,#{low}","movt r3,#{high}","bl {accepted}","mov ip,r0",
                "add sp,sp,#8","vpop {{d0-d7}}","pop {{r0-r4,lr}}",
                "ldr r0,[r6,#0x40]","tst r0,#0x10000","bx ip",
                accepted=sym accepted,low=const ($resume&65535),high=const ($resume>>16)
            );
        }
    }
}
queue_return!(normal,"mov r1,r5","ldr ip,[sp,#0xd0]",0x177788);
queue_return!(alternate,"mov r1,sb","mov ip,fp",0x174214);

pub fn install(base:u32){
    unsafe {
        use forge::sys::hook::forge_hook_create;
        forge_hook_create((base+0x177780) as _,normal as _,core::ptr::null_mut());
        forge_hook_create((base+0x17420c) as _,alternate as _,core::ptr::null_mut());
    }
}
