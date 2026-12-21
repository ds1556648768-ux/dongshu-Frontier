from common import *
import shutil

def attach(c,out,src,replace):
    r=c['event']
    proof=read(out/'projection.json')
    start=proof['starts'][r['source']]
    check(start['required_map']==c['map'] and start['player_start_area']==r['from'] and
          r['from']!=r['to'] and r['to']<len(proof['areas']),'event areas')
    check(r['action']==[6,3] and r['terminal_clip']==160 and r['from']==1 and r['to']==2 and c['map']==71,
          'host needs its own authenticated route adapter')
    def edit(file,*items):
        p=src/file
        s=p.read_text()
        for a,b in items: s=replace(s,a,b)
        p.write_text(s)
    from event import generate
    files=generate(c,out,src)
    files.extend([f"loc/arc/stage/map_com/m{c['map']:02}.arc",f"arc/stage/m{c['map']:02}d/m{c['map']:02}d.arc",
                  f"arc/stage/m{c['map']:02}d/a{r['to']:02}.arc", "arc/stage/"+r['carrier_key'].split(chr(92))[1]+".arc"])
    f=src/'private_host.rs'
    text=f.read_text()
    a=text.index(' FINAL_FILES.store([')
    b=text.index(' HOST.with(',a)
    checks=','.join('"nativeNX/'+p+'"' for p in files)
    f.write_text(text[:a]+' FINAL_FILES.store(['+checks+'''].into_iter().all(|p|{
        let file=format!("{}:/{}",forge::fs::romfs::mount_point(),p);
        forge::fs::file_exists(&file)
    }),Ordering::Relaxed);
'''+text[b:])
    edit('lib.rs',('mod runtime;','mod runtime;\nmod transition;'))
    edit('crash_route.rs',('const ANCHOR:[f32;3]=[8214.599609375,-16.100000381469727,10012.900390625];',
        'const ANCHOR:[f32;3]=crate::transition::ROUTE.hunter;'),('row+0x22)!=36800','row+0x22)!=crate::transition::ROUTE.yaw'))
    edit('volcano_opening.rs',('const ARRIVAL:[f32;3]=[8000.,0.,7000.];','const ARRIVAL:[f32;3]=crate::transition::ROUTE.actor;'),
         ('if id.phase!=3||id.lease!=lease','if !crate::final_live::arrival(ctx,id)||id.phase!=3||id.lease!=lease'))
    edit('final_live.rs',
        ('const CLIP:u16=160;', 'use crate::transition::{Identity,Transfer,Receipt,ROUTE};\nconst CLIP:u16=ROUTE.terminal;'),
        ('struct State{','struct State{\n transfer:Transfer,'),
        ('const EMPTY:State=State{','const EMPTY:State=State{transfer:Transfer::EMPTY,'),
        ('if phase!=2||midphase_core::target_phase(hp,max)!=Some(3)||',
         'if !ROUTE.eligible(phase,hp,max,ctx.character().area())||midphase_core::target_phase(hp,max)!=Some(ROUTE.next_phase)||'),
        ('s.report=if handoff::request_original(id){4}else{5};',
         '''s.report=if s.transfer.submit(&ROUTE,identity(id),ctx.health(),ctx.character().area(),
      ctx.character().packed_motion(),pose.ended,||handoff::request_original(id)){4}else{5};'''))
    with (src/'final_live.rs').open('a') as file:
        file.write('''
fn identity(id:AuditScope)->Identity {
    Identity{actor:id.actor,lease:id.lease,hunter:id.hunter,epoch:id.epoch}
}
pub(super) fn arrival(ctx:&MonsterContext,id:AuditScope)->bool{
    let mut s=get();
    if s.actor!=id.actor||s.lease!=id.lease||id.phase!=3{return false}
    if s.transfer.receipt==Receipt::Arrived{return true}
    let status=unsafe{rd::<u32>(id.actor+0x1428)};
    if status==0{return false}
    let ok=s.transfer.commit(&ROUTE,identity(id),ctx.health(),unsafe{rd(status+704)},
        ctx.character().area(),unsafe{rd(id.hunter+0x1054)},ctx.in_active_area());
    if ok{s.report=8}else if s.transfer.receipt==Receipt::Rejected{s.report=9}
    save(s);ok
}
''')

