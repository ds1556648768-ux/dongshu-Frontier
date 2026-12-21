//! Register the selected attack bank before its first native HDE is constructed.
use crate::{fhr::native_rules,settlement,state_rows::RULES};
pub fn begin(ctx:&mhgu_sdk::monster::context::MonsterContext){
    let Some(bus)=native_rules() else{return};
    settlement::begin_with(ctx,|quest,owner,_|{
        let ok=!RULES.is_empty() && RULES.iter().all(|rule|(bus.bind)(quest,owner,rule));
        if ok{forge::log::prelude::info!("BRKP active bank rows={}",RULES.len());}
        ok
    });
}
