from common import *
import shutil
def attach(c,out,src,replace):
    shutil.copytree(out/'generated',src/'hd')
    shutil.copy2(ROOT/'dispatch.rs',src/'hd/mod.rs')
    shutil.copy2(ROOT/'yaw.rs',src/'hd/yaw.rs')
    f=src/'lib.rs'
    s=f.read_text()
    def sub(a,b):
        nonlocal s
        s=replace(s,a,b)
    sub('extern crate alloc;', 'extern crate alloc;\n#[allow(dead_code)] mod hd;')
    sub('macro_target:Option<u8>,','macro_target:Option<u8>,pending_turn:Option<(u8,u8)>,')
    sub('macro_target:None,','macro_target:None,pending_turn:None,')
    sub(' b.ground.interrupt();',' b.pending_turn=None;\n b.ground.interrupt();')
    turn,=[b['slot'] for b in c['bindings'] if b.get('kind')=='turn']
    sub('const OPEN_FRAMES:',f'const TURN_SLOT:u8={turn};\nconst OPEN_FRAMES:')
    sub('&& (matches!(a.slot,INTRO_SLOT|SOURCE10_SLOT)||source_ground_spec(a.slot).is_some()) {',
        '&& (matches!(a.slot,INTRO_SLOT|SOURCE10_SLOT|TURN_SLOT)||source_ground_spec(a.slot).is_some()) {')
    sub('e.choice.store(if live {admitted(a.slot)} else {REJECTED},Ordering::Release);\n             return live;',
        'return e.choice.compare_exchange(queued_slot(a.slot),if live{admitted(a.slot)}else{REJECTED},Ordering::AcqRel,Ordering::Acquire).is_ok() && live;')
    sub('let _=ctx.request_action(ActionId::new(3,slot),TransitionMode::Normal);',
        'if !ctx.request_action(ActionId::new(3,slot),TransitionMode::Normal){ENTRIES[j].choice.store(REJECTED,Ordering::Release);return}')
    a=s.index('        let slot=match original_selector::select')
    b=s.index('        request_private(ctx,j,slot);',a)
    s=s[:a]+'''          let Some(id)=hd::draw(emd,state,choice.1,roll) else{return};
          let delta=ctx.target_yaw().map(|a|a.units().wrapping_sub(ctx.yaw()));
          let Some((slot,turn))=hd::action(id,delta,false) else{return};
          if turn && !hd::action(id,delta,true).is_some_and(|(next,_)|source_ground_spec(next).is_some()){return}
          if !matches!(slot,SOURCE10_SLOT|TURN_SLOT) && source_ground_spec(slot).is_none(){return}
          b.macro_target=Some(choice.0);
          b.pending_turn=turn.then_some((id,choice.0));
'''+s[b:]
    sub('if !matches!((a.group,a.slot),(3,MACRO_11|MACRO_1)){',
        'if !matches!((a.group,a.slot),(3,MACRO_11|MACRO_1|TURN_SLOT)){')
    sub('cleanup(ctx,b,i);start(ctx,b,i,j,a.slot);','''let pending=b.pending_turn.take();
       cleanup(ctx,b,i);
       if a.slot==TURN_SLOT{
          let Some((id,h))=pending else{ENTRIES[j].choice.store(REJECTED,Ordering::Release);return};
          if ctx.primary_hunter()!=Some(h){ENTRIES[j].choice.store(REJECTED,Ordering::Release);return}
          b.pending_turn=Some((id,h));
       }
       start(ctx,b,i,j,a.slot);''')
    sub('.filter(|&(slot,band)|band<2 && ctx.trap_frames()', '.filter(|&(slot,band)|(which==TURN_SLOT||band<2) && ctx.trap_frames()')
    sub('} else if n>=3641{','} else if which==TURN_SLOT||n>=3641{')
    sub('let continues=a.slot==MACRO_11', '''if a.slot==TURN_SLOT {
             let pending=b.pending_turn.take();
             cleanup(ctx,b,i);
             ENTRIES[j].choice.store(REJECTED,Ordering::Release);
             let Some((id,h))=pending else{return};
             if close>b.yaw_step||ctx.primary_hunter()!=Some(h)||ctx.detected_hunters()&(1<<h)==0{return}
             let delta=ctx.target_yaw().map(|a|a.units().wrapping_sub(ctx.yaw()));
             let Some((next,false))=hd::action(id,delta,true) else{return};
             if source_ground_spec(next).is_none()||!front20(ctx){return}
             b.macro_target=Some(h);
             request_private(ctx,j,next);
             return
         }
         let continues=a.slot==MACRO_11''')
    sub('let outcome=run.step(ctx,true,true);','''let target=b.macro_target.is_some_and(|h|ctx.primary_hunter()==Some(h)&&ctx.detected_hunters()&(1<<h)!=0);
    let outcome=run.step(ctx,true,target);''')
    sub('b.source_ground=None;\n       entry.striking', '''b.source_ground=None;
       if outcome!=extreme_routes::Outcome::Ended {
           entry.striking.store(false,Ordering::Release);native_rate(ctx);
           entry.choice.store(REJECTED,Ordering::Release);return
       }
       entry.striking''')
    sub('if ticket!=active(a.slot){return}', '''if ticket!=active(a.slot){return}
 if a.slot==TURN_SLOT && !b.pending_turn.is_some_and(|(_,h)|ctx.primary_hunter()==Some(h) &&
       ctx.detected_hunters()&(1<<h)!=0 && ctx.target_yaw().is_some()){
    cleanup(ctx,b,i);ENTRIES[j].choice.store(REJECTED,Ordering::Release);return
 }''')
    sub('if ticket==admitted(slot){','''if ticket==admitted(slot){
    if !b.macro_target.is_some_and(|h|ctx.primary_hunter()==Some(h)&&ctx.detected_hunters()&(1<<h)!=0){
        entry.choice.store(REJECTED,Ordering::Release);return
    }''')
    sub('if status==OpeningStep::FightReady{b.source_hp=', 'if status==OpeningStep::FightReady && ctx.character().packed_motion()&255==hd::OPEN{b.source_hp=')
    f.write_text(s)
