//! Only the local attack in progress receives a private copy of the selected zone.
//! No shared monster rows or stored resources are edited.
use super::*;
use mhgu_sdk::service::on_game_thread;
#[repr(C,align(16))]
struct Scope {target:u32, part:u8, phys:u8, element:u8, row:[u8;10],audit:Option<zone_audit::Info>}
static CURRENT:AtomicU32=AtomicU32::new(0);

unsafe fn scoped<R>(hit:u32,target:u32,part:u32,run:impl FnOnce()->R)->R {
    if !on_game_thread() {return run();}
    let state=snapshot();
    let old=CURRENT.swap(0,Relaxed);
    let resolve=state.active(RESOLVE);
    let phys=batch1::phys_zone(resolve,state.charged!=0.);
    let breakthrough=state.equip!=0 && points::has(state.equip+4,points::BREAKTHROUGH_EFFECT);
    let mut frame=Scope{target,part:0,phys,element:0,row:[0;10],audit:None};
    if hit!=0 && part!=0 && target!=0 && (phys!=0 || breakthrough || zone_audit::enabled()) && state.actor!=0 &&
        read::<u8>(hit,109)==1 && read::<u32>(hit,48)&0x21!=0 {
        let actor=if read::<u8>(hit,16)==0 {read::<u32>(hit,12)}
            else if read::<u8>(hit,110)==0 {read(hit,112)} else {0};
        if actor==state.actor && actor==local() {
            if resolve {
                frame.element=batch1::resolve_element(hunter::equipped_weapon(actor));
            }
            frame.part=read(part,6);
            if breakthrough {
                frame.phys+=breakthrough::bonus(actor,state.equip,target,read(part,8));
            }
            if zone_audit::enabled() && zone_audit::registered_monster(target) && let Some(ticket)=zone_audit::take() {
                frame.audit=Some(zone_audit::Info{ticket,action:(read(actor,9478),read(actor,9482)),
                    weapon:hunter::equipped_weapon(actor),kind:read(target,46576),slot:read(actor,4177),
                    part:read(part,8),charged:state.charged!=0.,resolve,reads:0,first:None,varying:false});
            }
            CURRENT.store(core::ptr::addr_of_mut!(frame) as u32,Relaxed);
        }
    }
    let value=lion::scoped(state.actor,state.equip,hit,||opening::scoped(hit,state.actor,state.equip,run));
    CURRENT.store(old,Relaxed);
    if let Some(a)=frame.audit {a.finish(frame.part);}
    value
}
#[forge::hook(offset=0x176ad0)]
unsafe fn normal(m:u32,h:u32,t:u32,p:u32,a:u32,b:u32,part:u32,flags:u32)->u32 {
    consumption::scoped(h,||scoped(h,t,part,||original!(m,h,t,p,a,b,part,flags)))
}
#[forge::hook(offset=0x173a24)]
unsafe fn alternate(m:u32,h:u32,t:u32,p:u32,a:u32,b:u32,part:u32)->u32 {
    scoped(h,t,part,||original!(m,h,t,p,a,b,part))
}
#[forge::hook(offset=0xbab60)]
unsafe fn zone(target:u32,part:u32)->u32 {
    let row=original!(target,part);
    let ptr=CURRENT.load(Relaxed);
    if row==0 || ptr==0 || !on_game_thread() {return row;}
    let ctx=&mut *(ptr as *mut Scope);
    if ctx.target!=target || u32::from(ctx.part)!=part {return row;}
    let before=read::<[u8;10]>(row,0);
    if ctx.phys==0 {if let Some(a)=&mut ctx.audit {a.sample(before,before);} return row;}
    ctx.row=before;
    for x in &mut ctx.row[..3] { *x=x.saturating_add(ctx.phys); }
    for x in &mut ctx.row[3..8] { *x=x.saturating_add(ctx.element); }
    if let Some(a)=&mut ctx.audit {a.sample(before,ctx.row);}
    ctx.row.as_ptr() as u32
}
pub fn install(base:u32){
    forge::install_hook!(base,normal);
    forge::install_hook!(base,alternate);
    forge::install_hook!(base,zone);
}
