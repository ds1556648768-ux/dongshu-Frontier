//! GU DF824 produces the authoritative totals and active flags, including jewel
//! penalties, Torso Up and the two tiers of Vampirism. Never sum gear twice.
use super::*;
pub const DOMINANCE_EFFECT:u32=341;
pub const HUNGER_EFFECT:u32=342;
pub const HUNGER_2_EFFECT:u32=343;
pub const STATUS_PURSUIT_EFFECT:u32=344;
pub const ASSAULT_EFFECT:u32=345;
pub const BREAKTHROUGH_EFFECT:u32=346;
pub const ONSLAUGHT_EFFECT:u32=347;
pub const REFLECTION_EFFECTS:[u32;3]=[348,349,350];
pub const ICE_FIELD_EFFECT:u32=351;
pub const OPENING_EFFECT:u32=329;
pub const CONSUMPTION_EFFECT:u32=330;
pub const PROVOCATION_EFFECT:u32=331;
pub const CHEER_EFFECT:u32=332;
pub const CHEER_TREE:u16=228;
pub const EFFECTS:[u32;19]=[333,334,335,336,337,339,340,DOMINANCE_EFFECT,HUNGER_EFFECT,STATUS_PURSUIT_EFFECT,ASSAULT_EFFECT,BREAKTHROUGH_EFFECT,ONSLAUGHT_EFFECT,REFLECTION_EFFECTS[0],ICE_FIELD_EFFECT,OPENING_EFFECT,CONSUMPTION_EFFECT,PROVOCATION_EFFECT,CHEER_EFFECT];
pub fn registered_effect(id:u32)->bool {
    EFFECTS.contains(&id) || [338,HUNGER_2_EFFECT,REFLECTION_EFFECTS[1],REFLECTION_EFFECTS[2]].contains(&id)
}
pub const FIRST_TREE:u16=210;
pub const LION_TREE:u16=229;
pub const LION_INDEX:usize=(LION_TREE-FIRST_TREE) as usize;
pub const LAST_TREE:u16=LION_TREE;
const TREE_COUNT:usize=(LAST_TREE-FIRST_TREE+1) as usize;
#[derive(Clone,Copy,PartialEq)]
pub struct Points { totals:[i16;TREE_COUNT],pub active:[bool;TREE_COUNT],pub blood2:bool,pub hunger2:bool }
impl Points {
    pub const ZERO:Self=Self{totals:[0;TREE_COUNT],active:[false;TREE_COUNT],blood2:false,hunger2:false};
    pub fn total(&self,i:usize)->i16 {self.totals[i]}
}
// DF824 stores 20 active effects and a derived bitset. Check both
// representations of GU's active result, never grant from a loose jewel.
pub unsafe fn native_resolve(calc:u32)->bool {
    let rows=read::<u32>(calc,392);
    if rows==0 {return false;}
    let id=EFFECTS[RESOLVE];
    read::<u32>(rows,988+4*(id/32)) & (1<<(id%32)) != 0 ||
        (0..20).any(|i|read::<u16>(rows,928+2*i)==id as u16)
}
pub unsafe fn native_has(calc:u32,id:u32)->bool {
    let rows=read::<u32>(calc,392);
    rows!=0 && read::<u32>(rows,988+4*(id/32)) & (1<<(id%32)) != 0
}
pub unsafe fn native_total_for(calc:u32,tree:u16)->i16 {
    let rows=read::<u32>(calc,392);
    if rows!=0 {
        for i in 0..77 {
            let id=read::<u16>(rows,6+12*i);
            if id==0 || id==206 {break;}
            if id==tree {return i16::from(read::<i8>(rows,15+12*i));}
        }
    }
    0
}

pub unsafe fn resolve(calc:u32)->bool {
    native_resolve(calc) || public_api::grants_effect(calc,EFFECTS[RESOLVE])
}
pub unsafe fn has(calc:u32,id:u32)->bool {
    native_has(calc,id) || public_api::grants_effect(calc,id)
}
pub unsafe fn total_for(calc:u32,tree:u16)->i16 {
    let native=native_total_for(calc,tree);
    if !(FIRST_TREE..=LAST_TREE).contains(&tree) {return native;}
    let i=(tree-FIRST_TREE) as usize;
    let grant=public_api::granted(calc,i) as i16;
    if grant==0 {return native;}
    if tree==CHEER_TREE {
        if native_has(calc,CHEER_EFFECT) && (native<=-10 || native>=10) {native}else{10*grant}
    } else {
        let floor=match (i,grant) {(REFLECTION,2)=>15,(_,2)=>20,(REFLECTION,3)=>20,_=>THRESHOLD[i]};
        native.max(floor)
    }
}

unsafe fn totals(calc:u32)->Points {
    let rows=read::<u32>(calc,392);
    let mut pts=Points::ZERO;
    for index in 0..77 {
        if rows==0 {break;}
        let p=rows+12*index;
        let id=read::<u16>(p,6);
        if id==0 || id==206 {break;}
        if (FIRST_TREE..=LAST_TREE).contains(&id) {
            pts.totals[(id-FIRST_TREE) as usize]=i16::from(read::<i8>(p,15));
        }
    }
    for i in 0..TREE_COUNT {
        if public_api::granted(calc,i)!=0 {pts.totals[i]=total_for(calc,FIRST_TREE+i as u16);}
    }
    pts
}
pub unsafe fn from_calc(calc:u32)->Points {
    let mut pts=totals(calc);
    let has=|id:u32|has(calc,id);
    for (i,&id) in EFFECTS.iter().enumerate() {
        pts.active[i]=if i==RESOLVE {resolve(calc)}else{has(id)};
    }
    pts.active[LION_INDEX]=pts.total(LION_INDEX)>=10;
    pts.blood2=has(338);
    pts.hunger2=has(HUNGER_2_EFFECT);
    pts.active[REFLECTION]|=REFLECTION_EFFECTS[1..].iter().any(|&id|has(id));
    pts.active[HUNGER]|=pts.hunger2;
    pts.active[BLOOD]|=pts.blood2;
    pts
}
pub unsafe fn equipped(actor:u32,equip:u32)->Points {
    let mut pts=totals(equip+4);
    let has=|id:u32|hunter::has_skill(actor,id)||public_api::grants_effect(equip+4,id);
    for (i,&id) in EFFECTS.iter().enumerate() {
        pts.active[i]=if i==RESOLVE {resolve(equip+4)}else{has(id)};
    }
    pts.active[LION_INDEX]=pts.total(LION_INDEX)>=10;
    pts.blood2=has(338);
    pts.hunger2=has(HUNGER_2_EFFECT);
    pts.active[REFLECTION]|=REFLECTION_EFFECTS[1..].iter().any(|&id|has(id));
    pts.active[HUNGER]|=pts.hunger2;
    pts.active[BLOOD]|=pts.blood2;
    pts
}
