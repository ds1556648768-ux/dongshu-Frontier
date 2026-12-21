#![allow(dead_code)]
// Hall routing. The owner supplies native investigation, modal and scheduler receipts.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Route {
    pub quest:u32, pub map:u8, pub hall:u8, pub arena:u8,
    pub source_stage:u16, pub gate_base:[i32;3], pub radius:u16, pub height:u16,
}
pub const ORDINARY:Route=Route {
    quest:11900132,map:89,hall:0,arena:1,source_stage:399,
    gate_base:[7334,-64,15987],radius:1333,height:1545,
};
// Thunder's existing private SIS uses a separate hall and arena.
pub const THUNDER:Route=Route {
    quest:11023649,map:89,hall:0,arena:1,source_stage:414,
    gate_base:[7334,-64,15987],radius:1333,height:1545,
};
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Session { pub quest:u32, pub map:u8, pub epoch:u64, pub hunter:u32 }
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Investigation { pub session:Session, pub area:u8, pub serial:u64 }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choice { Pending, No, Yes, Closed }
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action { None, OpenDefaultNo, Close, SubmitNative{area:u8,link:u8}, ReturnToHall, Arrived }
#[derive(Clone, Copy, PartialEq, Eq)]
enum State { Idle, Dialog, Submitted, Arrived, Returning }
pub struct Hall {
    route:Route, session:Session, last:u64, state:State,
}
impl Hall {
    pub fn new(route:Route,session:Session)->Option<Self>{
        if session.quest!=route.quest || session.map!=route.map ||
           session.epoch==0 || session.hunter==0 {return None}
        Some(Self{route,session,last:0,state:State::Idle})
    }
    // Called with a genuine, debounced native investigation of the selected
    // hall object. Native SIS from-hall link 0 must be verified by the owner.
    pub fn investigate(&mut self,receipt:Investigation,sis_verified:bool,modal_idle:bool)->Action{
        if self.state!=State::Idle || receipt.session!=self.session ||
           receipt.area!=self.route.hall || receipt.serial<=self.last ||
           !sis_verified || !modal_idle {return Action::None}
        self.last=receipt.serial; self.state=State::Dialog; Action::OpenDefaultNo
    }
    // Invoke on the owned native modal result, never on raw button state.
    pub fn choice(&mut self,session:Session,area:u8,choice:Choice)->Action{
        if self.state!=State::Dialog {return Action::None}
        if session!=self.session || area!=self.route.hall {
            self.state=State::Idle;return Action::Close
        }
        match choice {
            Choice::Pending=>Action::None,
            Choice::Yes=>{self.state=State::Submitted;
                Action::SubmitNative{area:self.route.arena,link:0}},
            Choice::No|Choice::Closed=>{self.state=State::Idle;Action::Close}
        }
    }
    // Submission must be acknowledged independently from actual SIS arrival.
    pub fn rejected(&mut self){
        if self.state==State::Submitted {self.state=State::Idle}
    }
    pub fn arrival(&mut self,session:Session,area:u8,settled:bool)->Action{
        if session!=self.session || self.state!=State::Submitted ||
           area!=self.route.arena || !settled {return Action::None}
        self.state=State::Arrived;Action::Arrived
    }
}

impl Hall {
    // Called only by the successful native homeward-item effect consumer.
    // No proximity, death or ordinary return-to-camp event calls this.
    pub fn homeward(&mut self,session:Session,area:u8,successful_item_effect:bool)->Action {
        if session!=self.session || area!=self.route.arena || !successful_item_effect ||
           self.state!=State::Arrived {return Action::None}
        self.state=State::Returning; Action::ReturnToHall
    }
    // Separate native arrival acknowledgement for the homeward request.
    pub fn hall_arrival(&mut self,session:Session,area:u8,settled:bool)->Action {
        if session!=self.session || self.state!=State::Returning || area!=self.route.hall || !settled {return Action::None}
        self.state=State::Idle;Action::Arrived
    }
}

