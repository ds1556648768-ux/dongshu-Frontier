//! Presentation-only adapter for an independently verified, non-fixture bank.
use mhgu_sdk::{archive,hunter::Hunter,service,weapon::style::action};

#[derive(Clone,Copy)]
pub(crate) enum Phase { Freeze=0, Recovery=1 }

#[derive(Clone,Copy)]
pub(crate) struct FreezeClips([u16;2]);
impl FreezeClips {
    pub(crate) fn packed(self,phase:Phase)->u16{self.0[phase as usize]}
}

static BANK:action::MotionBanks<1>=action::MotionBanks::new([cr"player\mot\dongshu_freeze\hunter"]);

fn local(h:u32)->Option<Hunter<'static>>{
    if h==0 || !service::on_game_thread(){return None}
    unsafe{Hunter::local()}.filter(|a|a.actor_address()==h && a.is_quest() && unsafe{a.is_alive()})
}

// Resource presence never authenticates a hit, freeze state or an owner. The
// caller must independently validate same Life/area and control ownership.
pub(crate) fn resolve(h:u32)->Option<FreezeClips>{
    local(h)?;
    if !archive::bind(archive::Route{namespace:c"dongshu_freeze",
        archive:cr"arc\dongshu\elzelion_freeze_hunter",dependency:None}) {return None}
    let slot=|id:u8|->Option<u16>{
        let v=unsafe{BANK.encode(h,0,id)}?;
        (unsafe{BANK.group(h,v)}==Some(0)).then_some(v)
    };
    let (a,b)=(slot(0)?,slot(1)?);
    (a!=b).then_some(FreezeClips([a,b]))
}

pub(crate) fn play(h:u32,clips:FreezeClips,phase:Phase,start:f32,blend:f32)->bool{
    let Some(a)=local(h)else{return false};
    if !start.is_finite() || start<0. || !blend.is_finite() || blend<0. {return false}
    let packed=clips.packed(phase);
    let request=u32::from(packed>>8)*1000+u32::from(packed&255);
    (unsafe{BANK.group(h,packed)})==Some(0) &&
        (unsafe{action::play_motion(h,request,start,blend)})==Some(packed) &&
        a.character().packed_motion()==packed && !a.character().motion_ended()
}

pub(crate) fn is_current(h:u32,clips:FreezeClips,phase:Phase)->bool{
    let expected=clips.packed(phase);
    local(h).is_some_and(|a|unsafe{BANK.group(h,expected)}==Some(0) &&
        a.character().packed_motion()==expected)
}

pub(crate) fn completed(h:u32,clips:FreezeClips,phase:Phase)->bool{
    is_current(h,clips,phase) && local(h).is_some_and(|a|a.character().motion_ended())
}
