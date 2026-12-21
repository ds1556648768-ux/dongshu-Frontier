//! Multiple native actors share one quest coordinator.
use mhgu_sdk::{scene::Scene,monster::context::MonsterContext,sync::Shared};
use crate::{contact_consumer as sink,contact_api as api};
use crate::ds_sdk::network::Roster;
static ACTIVE:Shared<Roster<{crate::CAPACITY}>>=Shared::new(Roster::new());
pub fn spawn(ctx:&MonsterContext){
    if !ctx.locally_owned(){return}
    let Some(Scene::Quest(q))=Scene::current() else{return};
    let old=ACTIVE.with(|a|a.epoch);
    let epoch=if old!=0{old}else{
        let Some(owner)=crate::DS_PORT.coordinator() else{return};
        let id=(owner.start)(q.number());
        if id==0{return}
        if !enter(id,q.number()){
            if let Some(bus)=find(){(bus.end)(id);}
            return
        }
        id
    };
    if sink::on_spawn(ctx){
        if ACTIVE.with(|a|a.add(epoch,ctx.actor_address())){return}
        sink::retire(ctx.actor_address());
    }
    if old==0{leave(epoch);if let Some(bus)=find(){(bus.end)(epoch);}}
}
pub fn destroy(actor:u32){
    let Some(epoch)=ACTIVE.with(|v|v.remove(actor)) else{return};
    leave(epoch);
    if let Some(api)=find(){(api.end)(epoch);}
}

use crate::contact_consumer::{gu_elzelion_extreme_contact_quest_enter as enter,
    gu_elzelion_extreme_contact_quest_leave as leave};
fn find()->Option<&'static api::Api>{crate::DS_PORT.contacts()}
