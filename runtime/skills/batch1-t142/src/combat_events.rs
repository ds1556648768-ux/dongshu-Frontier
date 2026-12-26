use mhgu_sdk::service;

pub const GUARD:u32=2;
pub const HURT:u32=3;
pub const PRECISE:u32=6;
pub const COUNTER:u32=7;
pub const EVADE:u32=8;
pub const NATIVE:u32=1;
pub const REPORTED:u32=2;
pub const EXPANDED:u32=5;
const NATIVE_SERIAL:u32=0x8000_0000;

#[repr(C)]
#[derive(Default)]
pub struct Event {
    pub seq:u32,pub scope:u32,pub kind:u32,pub evidence:u32,pub source:u32,
    pub source_kind:u32,pub serial:u32,pub amount:u32,pub species:u32,pub part:u32,
    pub hunter_slot:u32,pub weapon:u32,pub style:u32,pub area:u32,
}
impl Event {
    pub fn native_serial(&self)->Option<u16> {
        (self.evidence==NATIVE || self.evidence==REPORTED && self.source_kind&NATIVE_SERIAL!=0)
            .then(||u16::try_from(self.serial).ok()).flatten()
    }
}
#[repr(C)]
#[derive(Default)]
struct Snapshot { scope:u32,newest:u32,oldest:u32,capabilities:u32 }
#[repr(C)]
struct Api {
    size:u32,version:u32,snapshot:extern "C" fn(&mut Snapshot)->i32,
    next:extern "C" fn(u32,u32,&mut Event)->i32,
    report:unsafe extern "C" fn(*const core::ffi::c_void)->i32,
}
#[derive(Clone,Copy)]
pub struct Mark {pub scope:u32,seq:u32}
fn api()->Option<&'static Api> {
    unsafe {service::find_on_game_thread::<Api>(
        c"dongshu::CombatEventsV1",u32::from_le_bytes(*b"CBE1"))}
        .filter(|a|a.version==1 && a.size>=core::mem::size_of::<Api>() as u32)
}
pub fn mark()->Option<Mark> {
    let api=api()?;
    let mut state=Snapshot::default();
    ((api.snapshot)(&mut state)==1 && state.scope!=0).then_some(Mark{scope:state.scope,seq:state.newest})
}
pub fn any_after(mark:Option<Mark>,mut matches:impl FnMut(&Event)->bool)->bool {
    let Some(mark)=mark else{return false};
    let Some(api)=api() else{return false};
    let mut state=Snapshot::default();
    if (api.snapshot)(&mut state)!=1 || state.scope!=mark.scope ||
        state.oldest.saturating_sub(1)>mark.seq {return false;}
    let mut seq=mark.seq;
    while seq<state.newest {
        let mut event=Event::default();
        if (api.next)(mark.scope,seq,&mut event)!=1 || event.scope!=mark.scope ||
            event.seq!=seq+1 {return false;}
        if matches(&event) {return true;}
        seq=event.seq;
    }
    false
}
pub fn settled(mark:Option<Mark>,kind:u32,serial:u32,allow_report:bool)->bool {
    let Ok(serial)=u16::try_from(serial) else{return false};
    any_after(mark,|e|e.kind==kind && (allow_report || e.evidence==NATIVE) &&
        e.native_serial()==Some(serial))
}
