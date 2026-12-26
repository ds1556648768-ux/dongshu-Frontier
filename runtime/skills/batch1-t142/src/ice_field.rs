//! Independent periodic HP damage for the local Ice Field.
use super::*;
use alloc::vec::Vec;
use mhgu_sdk::combat::collision::hurt::{HurtScene,MonsterSpawn};

const HITS:[u8;4]=[0,5,10,20];
const RADII:[f32;4]=[0.,350.,500.,650.];

struct Field {
    hunter:u32,
    equip:u32,
    area:u8,
    hits:u8,
    since_hit:f32,
    since_pulse:f32,
    pulse:Option<Pulse>,
}

struct Pulse {
    origin:[f32;3],
    radius:f32,
    power:f32,
    targets:Vec<MonsterSpawn>,
}

impl Field {
    const ZERO:Self=Self{hunter:0,equip:0,area:255,hits:0,since_hit:0.,since_pulse:0.,pulse:None};

    fn stage(&self)->usize {
        if self.hits>=20 {3}else if self.hits>=10 {2}else if self.hits>=5 {1}else{0}
    }

    fn identity(&mut self,h:u32,eq:u32,area:u8){
        if (self.hunter,self.equip,self.area)!=(h,eq,area) {
            *self=Self{hunter:h,equip:eq,area,..Self::ZERO};
        }
    }
}

static FIELD:Shared<Field>=Shared::new(Field::ZERO);

pub fn clear(){FIELD.with(|field|*field=Field::ZERO);}
pub fn public_progress(h:u32,eq:u32)->(usize,u8,f32) {
    FIELD.with(|f|if (f.hunter,f.equip)==(h,eq) {
        (f.stage(),f.hits,if f.hits>0 {(480.-f.since_hit).max(0.)}else{0.})
    } else {(0,0,0.)})
}
pub unsafe fn public_activate(h:u32,eq:u32,rank:usize) {
    FIELD.with(|f|{
        f.identity(h,eq,hunter::area(h));
        f.hits=f.hits.max(HITS[rank]);
        f.since_hit=0.;
    });
}
pub fn progress()->(usize,u8){FIELD.with(|field|(field.stage(),field.hits))}

pub unsafe fn landed(h:u32,eq:u32){
    let area=hunter::area(h);
    FIELD.with(|field|{
        field.identity(h,eq,area);
        field.hits=field.hits.saturating_add(1).min(HITS[3]);
        field.since_hit=0.;
    });
}

fn in_radius(origin:[f32;3],target:[f32;3],radius:f32)->bool {
    let [x,y,z]=core::array::from_fn(|i|origin[i]-target[i]);
    x*x+y*y+z*z<=radius*radius
}

unsafe fn sleeping(target:u32,status:u32)->bool {
    let asleep:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0x81c6c));
    read::<u8>(status,24072)&1!=0 || asleep(target,1)!=0
}

pub unsafe fn tick(h:u32,eq:u32,area:u8,origin:[f32;3],frames:f32){
    if !points::has(eq+4,points::ICE_FIELD_EFFECT) {clear();return;}
    if !frames.is_finite() || frames<=0. {return;}
    let stage=FIELD.with(|field|{
        field.identity(h,eq,area);
        if field.hits==0 {return 0;}
        field.since_hit+=frames;
        while field.since_hit>=480. && field.hits!=0 {
            field.since_hit-=480.;
            field.hits=HITS[field.stage().saturating_sub(1)];
        }
        let stage=field.stage();
        if stage==0 {
            field.since_pulse=0.;
            field.pulse=None;
            return 0;
        }
        field.since_pulse+=frames;
        if field.since_pulse<60. {return 0;}
        field.since_pulse%=60.;
        stage
    });
    if stage==0 {return;}
    let Some(scene)=HurtScene::from_raw(h) else {return;};
    let radius=RADII[stage];
    let power=f32::from(read::<i16>(eq,336).max(0))*(0.03*stage as f32);
    let targets=scene.monsters().filter_map(|monster|{
        let ch=monster.character();
        let actor=ch.actor_address();
        let status=read::<u32>(actor,5160);
        (status!=0 && monster.locally_owned() && in_radius(origin,ch.position(),radius) &&
            !sleeping(actor,status)).then(||monster.spawn())
    }).collect();
    FIELD.with(|field|field.pulse=Some(Pulse{origin,radius,power,targets}));
}

unsafe fn damage(actor:u32)->i32 {
    let h=local();
    if h==0 || actor==0 {return 0;}
    let eq=read::<u32>(h,5060);
    if eq==0 || !points::has(eq+4,points::ICE_FIELD_EFFECT) {return 0;}
    let area=hunter::area(h);
    let Some(spawn)=MonsterSpawn::from_owned_damage_target(h,actor) else {return 0;};
    FIELD.with(|field|{
        if (field.hunter,field.equip,field.area)!=(h,eq,area) {return 0;}
        let Some(pulse)=field.pulse.as_mut() else {return 0;};
        let Some(index)=pulse.targets.iter().position(|&target|target==spawn) else {return 0;};
        pulse.targets.swap_remove(index);
        let status=read::<u32>(actor,5160);
        if status==0 || sleeping(actor,status) ||
            !in_radius(pulse.origin,read::<[f32;3]>(actor,64),pulse.radius) {return 0;}
        let rate=read::<f32>(status,904);
        if !rate.is_finite() || rate<=0. {return 0;}
        (pulse.power*rate) as i32
    })
}

// GU already processed its native poison/periodic field on this route.
// Blend the independent amount into the HP subtraction only. Keep the
// original r6 contact subtotal for any downstream reaction/credit logic.
extern "C" fn merge(actor:u32,native:i32)->u64 {
    let extra=if mhgu_sdk::service::on_game_thread() {unsafe {damage(actor)}}else{0};
    let total=native.saturating_add(extra);
    let resume=if total==0 {0x98be4}else{0x98bc8};
    (u64::from(addr(resume))<<32)|u64::from(total as u32)
}

#[unsafe(naked)]
unsafe extern "C" fn merge_return(){
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "mov r0,sb","mov r1,r6","bl {merge}","mov ip,r1","mov r4,r0",
        "vpop {{d0-d7}}","cmp r4,#0","beq 2f",
        "ldr r1,[sp,#4]","ldr r0,[r1,#0x370]","ldr r2,[r1,#0x374]",
        "sub r3,r0,r4","cmp r0,r2","str r3,[r1,#0x370]","movgt r2,r0",
        "str r0,[sp]","str r2,[sp,#8]","str r3,[sp,#12]",
        "2:","pop {{r0-r4,lr}}","bx ip",
        merge=sym merge
    );
}

pub fn install(base:u32){
    unsafe {
        forge::sys::hook::forge_hook_create((base+0x98ba8) as _,merge_return as _,core::ptr::null_mut());
    }
}
