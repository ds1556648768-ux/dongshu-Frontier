//! The original Darkness clock and two-layer blend, not a substitute vignette.
use super::*;
use super::independent::{SESSION,remove,status_guard::DARK_LAYERS};

#[derive(Clone,Copy)]
pub(crate) struct Run{remaining:u32,level:u16,area:u8}
fn present(l:&Life,phase:u32,run:Run)->bool{
    let Some(s)=(unsafe{mhgu_sdk::service::find_on_game_thread::<DarkPresentation>(
        DARK_PRESENT_NAME,DARK_PRESENT_MAGIC)}) else{return false};
    // The active alpha caps and period come from the original 999:1/2 rows.
    (s.present)(l,&DarkFrame{phase,remaining:run.remaining,
        black_alpha:(DARK_LAYERS[0].0*u32::from(run.level)/DARK_LAYERS[0].1) as u8,
        white_alpha:(DARK_LAYERS[1].0*u32::from(run.level)/DARK_LAYERS[1].1) as u8})
}
pub(crate) fn start(l:Life,mut receipt:Receipt,p:&Protection)->u32{
    if !matches!(p.effect_stacks,300|900){return EFFECT_NO_DRIVER}
    let Some(a)=(unsafe{Hunter::local()}).filter(|a|a.actor_address()==l.hunter && a.is_quest() && unsafe{a.is_alive()}) else{
        return EFFECT_REJECTED
    };
    let previous=SESSION.with(|s|s.players.get(&l.hunter).filter(|p|p.life==l).and_then(|p|p.clock.darkness));
    let run=Run{remaining:p.effect_stacks,area:a.area(),level:previous.map_or(0,|r|r.level)};
    if !present(&l,if previous.is_some(){DARK_FRAME}else{DARK_BEGIN},run){return EFFECT_NO_DRIVER}
    SESSION.with(|s|{
        let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l && p.managed) else{return EFFECT_REJECTED};
        let result=if previous.is_some(){EFFECT_REFRESHED}else{EFFECT_STARTED};
        receipt.event.phase=if previous.is_some(){RETAINED}else{APPLIED};
        p.active.insert(DARKNESS,receipt);p.clock.darkness=Some(run);
        result
    })
}
pub(crate) fn clear(l:Life){
    let old=SESSION.with(|s|s.players.get_mut(&l.hunter).filter(|p|p.life==l).and_then(|p|p.clock.darkness.take()));
    if let Some(o)=old{let _=present(&l,DARK_END,Run{remaining:0,level:0,..o});}
}
pub(crate) fn end(q:u32){
    let ids=SESSION.with(|s|s.players.values().filter(|p|p.life.quest==q && p.clock.darkness.is_some())
        .map(|p|p.life).collect::<Vec<_>>());
    for id in ids{clear(id)}
}
pub(super) fn step(l:Life){
    let old=SESSION.with(|s|s.players.get(&l.hunter).filter(|p|p.life==l && p.managed)
        .and_then(|p|p.clock.darkness));
    let Some(mut r)=old else{return};
    if unsafe{Hunter::local()}.is_none_or(|a|a.actor_address()!=l.hunter || a.area()!=r.area || !a.is_quest()){
        remove(&l,DARKNESS);return
    }
    if r.remaining>0{
        r.remaining-=1;
        r.level=(r.level+1).min(DARK_LAYERS[0].1 as u16);
    }else{
        r.level=r.level.saturating_sub(1);
        if r.level==0{remove(&l,DARKNESS);return}
    }
    if !present(&l,DARK_FRAME,r){remove(&l,DARKNESS);return}
    SESSION.with(|s|if let Some(p)=s.players.get_mut(&l.hunter).filter(|p|p.life==l && p.clock.darkness.is_some()){
        p.clock.darkness=Some(r);
    });
}
