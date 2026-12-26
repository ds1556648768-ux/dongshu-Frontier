//! Lion's Roar uses its own state and the native signed tree total.
use super::*;

const STEPS:[(u16,u8);3]=[(60,1),(180,3),(360,6)];
const PRESSURE:f32=12.*60.;
#[derive(Clone,Copy)]
struct Combo {actor:u32,equip:u32,offense:u16,defense:u8,remaining:f32}
const EMPTY:Combo=Combo{actor:0,equip:0,offense:0,defense:0,remaining:0.};
static COMBO:Shared<Combo>=Shared::new(EMPTY);

impl Combo {
    fn rank(self)->u8 {
        STEPS.iter().filter(|&&(a,d)|self.offense>=a && self.defense>=d).count() as u8
    }
}
pub const fn attack(stage:u8)->i16 {20*stage as i16}
pub const fn affinity(stage:u8)->i16 {match stage {1=>5,2=>10,3=>20,_=>0}}
pub fn clear() {COMBO.with(|c|*c=EMPTY);}
pub unsafe fn active(eq:u32)->bool {eq!=0 && points::total_for(eq+4,points::LION_TREE)>=10}

pub fn rank(calc:u32,h:u32)->u8 {
    if h==0 || !mhgu_sdk::service::on_game_thread() || local()!=h {return 0;}
    COMBO.with(|c|{
        if c.actor==h && c.equip!=0 && c.equip+4==calc &&
            unsafe {read::<u32>(h,5060)==c.equip && active(c.equip)} {c.rank()}else{0}
    })
}

fn change(h:u32,eq:u32,mutate:impl FnOnce(&mut Combo)) {
    let changed=COMBO.with(|c|{
        if c.actor!=h || c.equip!=eq {return false;}
        let before=c.rank();
        mutate(c);
        c.rank()!=before
    });
    if changed {unsafe {dominance::refresh(h,eq);}}
}

pub unsafe fn tick(h:u32,eq:u32,frames:f32) {
    if !active(eq) {
        let expired=COMBO.with(|c|{let expired=c.actor==h && c.equip==eq && c.rank()>0;*c=EMPTY;expired});
        if expired {dominance::refresh(h,eq);}
        return;
    }
    COMBO.with(|c|if c.actor!=h || c.equip!=eq {*c=Combo{actor:h,equip:eq,..EMPTY};});
    change(h,eq,|c|{
        c.remaining=batch1::decay(c.remaining,frames);
        if c.remaining==0. {c.offense=0;}
    });
}

pub fn public_progress(h:u32,eq:u32)->(u8,u16,u8,f32) {
    COMBO.with(|c|if (c.actor,c.equip)==(h,eq) {(c.rank(),c.offense,c.defense,c.remaining)}else{(0,0,0,0.)})
}
pub fn public_activate(h:u32,eq:u32,rank:usize) {
    COMBO.with(|c|if (c.actor,c.equip)!=(h,eq) {*c=Combo{actor:h,equip:eq,..EMPTY};});
    let (offense,defense)=STEPS[rank-1];
    change(h,eq,|c|{
        c.offense=c.offense.max(offense);c.defense=c.defense.max(defense);c.remaining=PRESSURE;
    });
}

pub fn landed(h:u32,eq:u32,value:u16) {
    change(h,eq,|c|{
        c.offense=c.offense.saturating_add(value).min(STEPS[2].0);
        c.remaining=PRESSURE;
    });
}
pub fn defend(h:u32,eq:u32) {change(h,eq,|c|c.defense=c.defense.saturating_add(1).min(STEPS[2].1));}
pub fn knockdown(h:u32) {
    let eq=unsafe {read(h,5060)};
    change(h,eq,|c|{c.offense=0;c.defense=0;c.remaining=0.;});
}

pub unsafe fn scoped<R>(h:u32,eq:u32,hit:u32,run:impl FnOnce()->R)->R {
    if h==0 || eq==0 || hit==0 {return run();}
    let stage=rank(eq+4,h);
    if stage==0 || read::<u8>(hit,109)!=1 {return run();}
    let before=read::<u16>(hit,80);
    if before==0 || !contact::weapon(h).is_some_and(|w|status_pursuit::direct_contact(h,hit,w)) {
        return run();
    }
    let after=(u32::from(before)*(100+5*u32::from(stage))/100).min(u32::from(u16::MAX)) as u16;
    let value=(hit+80) as *mut u16;
    value.write_unaligned(after);
    let result=run();
    if value.read_unaligned()==after {value.write_unaligned(before);}
    result
}
