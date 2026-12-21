//! Per-client, per-spawn lifecycle and replication. Never hold a lock across user callbacks or send.
use super::{Actor,MonsterContext,Shared,BTreeMap,network,token};
use crate::bindings::lifecycle::*;
use crate::bindings::network::{Transfer,RECEIVE,PREPARE,RETRY,PEEK,CONSUME,RESET};
#[derive(Default)]
struct Stream{
    epoch:u32, order:network::ActionSequence, latest:Option<network::Words>,
    remote:bool,due:f32,controller:Option<u8>,last_sender:Option<u8>,
}
#[derive(Default)]
struct Entry{last:Sample,framed:bool,interrupted:bool,stream:Stream}
static SESSIONS:Shared<BTreeMap<(u32,u32),Entry>>=Shared::new(BTreeMap::new());
fn sample(c:&MonsterContext)->Sample{
    let s=c.spawn();let a=c.current_action();
    Sample{actor:c.actor_address(),kind:s.kind,set_id:s.set_id,revision:s.revision,
        group:a.group,slot:a.slot,area:c.character().area(),controller:c.network_controller().map_or(256,u16::from),
        local:c.locally_owned() as u8,dead:(c.health().0==0) as u8,ended:c.character().motion_ended() as u8,generation:0}
}
fn matches(x:Sample,y:Sample)->bool{
    x.kind==y.kind && x.set_id==y.set_id && x.revision==y.revision && x.actor==y.actor
}
pub(super) extern "C" fn observe(client:u32,actor:Actor,e:&mut Event){
    let flags=e.flags;e.flags=0;
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return};
    let mut now=sample(&c);
    now.group=e.current.group;now.slot=e.current.slot;
    let entering=c.entering_action();
    SESSIONS.with(|m|{
        let state=m.entry((client,now.actor)).or_default();
        if !matches(state.last,now){*state=Entry::default()}
        let fresh=state.last.generation==0;
        now.generation=if fresh{token()}else{state.last.generation};
        let old=if fresh{now}else{state.last};
        e.previous=old;
        if fresh{e.flags|=SPAWN;if flags!=SPAWN{e.flags|=INITIAL}}
        if flags==AREA{
            now.area=e.serial as u8;
            if fresh{e.previous.area=e.hunter as u8}
            e.hunter=0;e.serial=0;
        }
        if flags==FRAME || flags==AREA{
            if e.previous.area!=now.area{e.flags|=AREA}
        }else if !fresh{now.area=old.area}
        if flags==FRAME{
            e.flags|=FRAME;
            if state.framed && !state.interrupted && old.dead==0 && now.dead==0 && old.ended==0
                && old.area==now.area && (entering || (old.group,old.slot)!=(now.group,now.slot)){
                e.flags|=INTERRUPT;
            }
            state.interrupted=false;state.framed=true;
        }else{
            if flags==INTERRUPT && !state.interrupted{e.flags|=INTERRUPT;state.interrupted=true}
            if flags==HIT{e.flags|=HIT}
            if !fresh && flags!=INTERRUPT{now.group=old.group;now.slot=old.slot;now.ended=old.ended}
        }
        if !fresh && (old.local,old.controller)!=(now.local,now.controller){
            e.flags|=CONTROL;
            if now.local==0 && now.controller!=256 && state.stream.last_sender!=Some(now.controller as u8){
                state.stream=Stream::default()
            }
            if now.local!=0 || now.controller==256{state.stream.due=0.}
            if now.local==0 && now.controller==256{state.stream.controller=None}
        }
        if flags==FRAME && now.dead!=0 && (old.dead==0 || fresh){
            e.flags|=DEATH;state.stream=Stream::default();
        }
        if flags!=FRAME{now.dead=if fresh{0}else{old.dead}}
        if old.dead!=0 && !fresh{now.dead=1}
        state.last=now;e.current=now;
    });
}
pub(super) extern "C" fn finish(client:u32,actor:u32,e:&mut Event){
    let key=(client,actor);
    SESSIONS.with(|m|{
        let last=if e.flags==DESTROY{m.remove(&key).map(|v|v.last)}else{m.get(&key).map(|v|v.last)};
        if let Some(s)=last.filter(|s|s.generation!=0){e.previous=s;e.current=s}else{e.flags=0}
    });
}
pub(super) extern "C" fn transfer(client:u32,actor:Actor,op:u32,t:&mut Transfer)->bool{
    let Some(c)=(unsafe{MonsterContext::from_raw(actor.address())})else{return false};
    let now=sample(&c);
    let local=now.local!=0;
    if now.dead!=0 && op!=RESET{return false}
    if (op==PREPARE && (now.local==0 || now.controller==256)) || (op==RECEIVE && (now.local!=0 || now.controller==256)){return false}
    let controller=c.network_controller();
    SESSIONS.with(|m|{
        if !matches!(op,PREPARE|RECEIVE|RESET) && !m.get(&(client,now.actor)).is_some_and(|v|matches(v.last,now)){return false}
        let state=m.entry((client,now.actor)).or_default();
        if !matches(state.last,now){*state=Entry{last:now,..Default::default()}}
        let s=&mut state.stream;
        if s.epoch!=t.epoch || op==RESET{
            if op!=RESET && op!=PREPARE && op!=RECEIVE{return false}
            *s=Stream{epoch:t.epoch,..Default::default()}
        }
        match op{
            RESET=>true,
            PEEK=>{
                if !local && (controller.is_none() || s.last_sender!=controller){return false}
                let Some(w)=s.latest else{return false};
                t.words=w;t.remote=s.remote as u32;true
            }
            CONSUME if local && s.remote=>{s.remote=false;s.due=0.;true}
            RECEIVE if !local && controller.is_some()=>{
                if !s.order.accept(&c,t.words[0] as u16){return false}
                s.latest=Some(t.words);s.remote=true;s.last_sender=controller;s.controller=None;true
            }
            PREPARE if local && controller.is_some()=>{
                if !t.interval.is_finite() || t.interval<=0. || t.words[0]&65535!=0{return false}
                if t.dt.is_finite() && t.dt>0.{s.due-=t.dt}
                t.mask[0]&=0xffff0000;
                let changed=s.controller!=controller || s.latest.is_none_or(|old|
                    (0..4).any(|i|(old[i]^t.words[i])&t.mask[i]!=0));
                if !changed && s.due>0.{return false}
                t.changed=changed as u32;t.generation=state.last.generation;
                t.words[0]|=u32::from(s.order.issue());
                s.latest=Some(t.words);s.controller=controller;s.remote=false;s.last_sender=None;s.due=t.interval;true
            }
            RETRY if local && s.latest==Some(t.words) && t.generation==state.last.generation=>{
                s.due=t.interval;true
            }
            _=>false,
        }
    })
}
