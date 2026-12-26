#![no_std]
//! Example integration for an existing Forge NRO. Invoke these from the GU game thread.
mod frontier_skills_v1;
use frontier_skills_v1::{Api,Grant,SkillState,MAGIC,NAME};

fn api() -> Option<&'static Api> {
    let api = unsafe { mhgu_sdk::service::find_on_game_thread::<Api>(NAME, MAGIC) }?;
    (api.version == 1 && api.size as usize >= core::mem::size_of::<Api>()).then_some(api)
}

pub fn open() -> Result<u32, u32> {
    let api = api().ok_or(u32::MAX)?;
    let mut source = 0;
    let code = unsafe { (api.open_source)(&mut source) };
    if code == 0 { Ok(source) } else { Err(code) }
}

/// Call on equip or quest start. Keep the source handle in the caller's state.
pub fn equip_set(source:u32) -> Option<u32> {
    let api = api()?;
    let set = [Grant { tree:217, level:1, frames:0 }, Grant { tree:229, level:1, frames:600 }];
    Some(unsafe { (api.set_group)(source, 100, set.as_ptr(), set.len() as u32) })
}

pub fn lion(source:u32) -> Option<(SkillState,u32)> {
    let api = api()?;
    let mut state = SkillState::default();
    if unsafe { (api.query)(0,229,0,u32::MAX,&mut state) } != 0 { return None; }
    let code = (api.trigger)(source,0,229,1);
    Some((state,code))
}

pub fn unequip(source:u32) -> Option<u32> {
    Some((api()?.revoke_group)(source,100))
}

pub fn shutdown(source:u32) -> Option<u32> {
    Some((api()?.close_source)(source))
}
