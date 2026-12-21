//! Original Zenith venom dose/period policy. It cannot start from a visual,
//! a generic poison slot, a monster species alone, or an unverified cloud.
use crate::api::{EffectProbe,EffectRequest,Event,Life,Probe,Protection,Receipt,StatusApplication,ZENITH_VENOM_TICK};
use crate::independent::fx;
use crate::independent::status_guard::{ZENITH_DOSES,ZENITH_RESIST_PERIOD,ZENITH_RESIST_DAMAGE,ZENITH_TIERS};

#[derive(Clone,Copy)]
pub(crate) struct Profile { pub tier: usize, period: u16, damage: u16 }

pub(crate) fn profile(life:Life,p:&Protection)->Option<Profile>{
    if p.confirmed!=1 || p.life!=life || p.protection_owner!=life.hunter {return None}
    let tier=match p.environment.try_into().ok()? {
        b'@'=>0, b'A'=>1, b'B'=>2, b'C'=>3, _=>return None,
    };
    let (period,damage)=ZENITH_TIERS[tier];
    let (period,damage)=match p.resistance {
        0=>(period,damage),
        1=>(period*ZENITH_RESIST_PERIOD,damage/ZENITH_RESIST_DAMAGE),
        _=>return None,
    };
    (period!=0 && damage!=0).then_some(Profile{tier,period,damage})
}

#[derive(Clone,Copy)]
pub(crate) enum Driver { Fhl(Probe), Effect(EffectProbe,EffectRequest), Shared(StatusApplication) }
#[derive(Clone,Copy)]
pub(crate) struct Run {
    pub receipt:Receipt, driver:Driver,
    pub tier:usize, pub doses:i16, left:u16, pub elapsed:u32,
}

pub(crate) fn apply(old:Option<Run>,receipt:Receipt,p:Profile,driver:Driver)->Option<Run>{
    let elapsed=old.map_or(0,|r|r.elapsed);
    let doses=old.map_or(0,|r|r.doses).wrapping_add(ZENITH_DOSES);
    (doses>0).then_some(Run{receipt,driver,tier:p.tier,doses,left:p.period,elapsed})
}

impl Run {
    pub(crate) fn current(&self,life:Life)->Option<(Profile,u32)>{
        if self.receipt.life!=life {return None}
        let e=Event{phase:ZENITH_VENOM_TICK,hunter:life.hunter,
            owner:self.receipt.event.owner,row:self.receipt.event.row,
            effect:self.receipt.rule.effect,input:self.receipt.rule.mask,..Event::default()};
        let s=match self.driver{
            Driver::Fhl(p)=>p(&life,&e,&self.receipt.rule),
            Driver::Effect(p,r)=>p(&r,&fx::tick_fact(&r)),
            Driver::Shared(call)=>fx::shared_protection(&call)?,
        };
        if s.blocked!=0{return None}
        let p=profile(life,&s)?;
        (p.tier==self.tier).then_some((p,s.effect_timer))
    }
    pub(crate) fn step(&mut self,p:Profile)->Option<u16>{
        self.elapsed=self.elapsed.saturating_add(1);
        self.left=self.left.saturating_sub(1);
        if self.left!=0||self.doses<=0{return None}
        self.left=p.period;
        self.doses-=1;
        Some(p.damage)
    }
}
