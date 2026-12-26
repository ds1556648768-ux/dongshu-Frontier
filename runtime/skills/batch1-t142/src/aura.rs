//! Frontier HD A67290 and A67380 (activation), A66F80 (every fourth tick).
use super::*;
use mhgu_sdk::{archive,character::Character,particle::{Anchor,Bank}};
static FX:Bank=Bank::new(cr"effect\frontier_thunder\particles",include_bytes!("thunder_routes.bin"));
static BOUND:AtomicU32=AtomicU32::new(0);
pub fn bind(){
    let ok=archive::bind(archive::Route{
        namespace:c"frontier_thunder",archive:cr"arc\frontier\thunder",dependency:None
    });
    BOUND.store(u32::from(ok),Relaxed);
}
pub fn status()->u32 {BOUND.load(Relaxed)}
pub unsafe fn tick(h:u32,prev:State,now:State){
    if !now.active(CHARGE) || status()==0 {return;}
    if status()==1 {
        FX.preload();
        BOUND.store(2,Relaxed);
    }
    if now.charged==0. || FX.resource()==0 {return;}
    let Some(ch)=Character::from_raw(h) else {return;};
    let Some(parent)=ch.particle_parent() else {return;};
    BOUND.store(3,Relaxed);
    let first=prev.actor!=h || prev.charged==0. || prev.area!=now.area || prev.fx_age<0.;
    let age=if first {0.}else{prev.fx_age+mhgu_sdk::combat::collision::scene_frames()};
    // MHF nodes 10, 2, 5, 8 map to GU 2, 0, 16, 19.
    let joint=|joint|Anchor::Joint{parent,joint,offset:None};
    if first && prev.area==now.area {FX.emit(0,joint(2));}
    if !first && prev.fx_age<8. && age>=8. {
        if let Some(at)=ch.direct_joint_position(2) {
            FX.emit(1,Anchor::World(at,read(h,4076)));
        }
    }
    if first || (age/8.) as u32 > (prev.fx_age/8.) as u32 {
        FX.emit(2,joint(0));
        FX.emit(3,joint(16));
        FX.emit(3,joint(19));
    }
    // All layers are finite. No new submissions after loss, cart or expiry.
    STATE.with(|s|s.fx_age=age);
}
