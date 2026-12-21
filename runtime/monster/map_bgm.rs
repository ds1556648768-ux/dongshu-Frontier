//! Host-side map music adapter. No battle resolver, global bank edits or hooks.
//! One Router per map sound owner. Always supply the unmodified native request.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Room {
    pub epoch:u32, pub quest:u32, pub map:u16, pub night:bool, pub area:u8,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Choice { Native, Play {bank:&'static str, request:u16}, Silence }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Event { Enter, Area, Farcaster, Reenter, Request, Leave }
#[derive(Clone,Copy)]
pub struct Rule {
    pub quest:u32, pub map:u16, pub night:bool, pub area:u8,
    pub original:u16, pub choice:Choice,
}
pub const M89D:&str=r"sound\bgm\map\m89d\bgm_m89d";
pub const ROYAL:[Rule;2]=[
    Rule{quest:11023649,map:89,night:false,area:0,original:0,choice:Choice::Silence},
    Rule{quest:11023649,map:89,night:false,area:1,original:1,choice:Choice::Play{bank:M89D,request:1}},
];
pub fn resolve(rules:&[Rule],room:Room,original:u16)->Choice{
    if room.epoch==0{return Choice::Native}
    select(rules,room.quest,room.map,room.night,room.area,original)
}
/// Stateless selection at GU's own resolver. No cached owner survives a map change.
pub fn select(rules:&[Rule],quest:u32,map:u16,night:bool,area:u8,original:u16)->Choice{
    if map==89 && matches!(original,19|20){return Choice::Native}
    let mut found=rules.iter().filter(|r|r.quest==quest && r.map==map &&
        r.night==night && r.area==area && r.original==original);
    match (found.next(),found.next()){
        (Some(rule),None)=>rule.choice,
        _=>Choice::Native,
    }
}
/// Restore releases only our previous override, without resuming an old track.
/// Native forwards the original request exactly once. Silence is local to this map.
pub trait Host {
    fn restore(&mut self,owner:Room)->bool;
    fn native(&mut self,room:Room,request:u16)->bool;
    fn play(&mut self,room:Room,bank:&'static str,request:u16)->bool;
    fn silence(&mut self,room:Room)->bool;
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Outcome { Native, Applied, Fallback, Released, Stale, Failed }
#[derive(Default)]
pub struct Router { current:Option<Room>, active:Option<(Room,Choice)> }
impl Router {
    fn release(&mut self,host:&mut impl Host)->bool{
        if let Some((owner,_))=self.active {
            if !host.restore(owner){return false}
            self.active=None;
        }
        true
    }
    /// Area/Farcaster/Reenter use confirmed destination, not the door request.
    pub fn handle(&mut self,host:&mut impl Host,rules:&[Rule],event:Event,room:Room,original:u16)->Outcome{
        let same=self.current.is_some_and(|r|r.quest==room.quest && r.epoch==room.epoch);
        if event==Event::Leave {
            if !same{return Outcome::Stale}
            if !self.release(host){return Outcome::Failed}
            self.current=None;
            return Outcome::Released
        }
        if event!=Event::Enter && (!same || (event==Event::Request && self.current!=Some(room))){
            return Outcome::Stale
        }
        let choice=resolve(rules,room,original);
        if (event!=Event::Request || self.active!=Some((room,choice))) && !self.release(host){
            return Outcome::Failed
        }
        self.current=Some(room);
        let accepted=match choice{
            Choice::Native=>return if host.native(room,original){Outcome::Native}else{Outcome::Failed},
            Choice::Play{bank,request}=>host.play(room,bank,request),
            Choice::Silence=>host.silence(room),
        };
        if accepted{self.active=Some((room,choice));return Outcome::Applied}
        if !self.release(host){return Outcome::Failed}
        if host.native(room,original){Outcome::Fallback}else{Outcome::Failed}
    }
}

