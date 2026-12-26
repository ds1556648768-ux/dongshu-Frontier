//! One token is one qualified local collision handler invocation, not a damage receipt.
use super::*;
use core::sync::atomic::Ordering::{Acquire,Release};
const LIMIT:u8=32;
#[derive(Default,Debug,Clone,Copy,PartialEq,Eq)]
pub struct Ticket { pub session:u32, pub seq:u8 }
#[derive(Default)]
struct Book { session:u32, used:u8, active:bool }
static BOOK:Shared<Book>=Shared::new(Book{session:0,used:0,active:false});
static LAST:Shared<Option<(Info,u8)>>=Shared::new(None);
static ENABLED:AtomicU32=AtomicU32::new(0);
pub fn enabled()->bool {ENABLED.load(Acquire)!=0}
// GU 1.4 roster from SDK entity/roster.rs. Do not dereference an arbitrary
// collision target as a monster merely to print a debug description.
pub unsafe fn registered_monster(target:u32)->bool{
    let roster:u32=read(addr(0x1851fe0),0);
    roster!=0 && read::<u8>(roster,9492)&1!=0 &&
        (0..mhgu_sdk::scene::MONSTER_CAPACITY as u32).any(|i|read::<u32>(roster,28+4*i)==target)
}
pub fn settings(){
    let mut on=enabled();
    if imgui::checkbox(c"Trace local hitzone rows (32 contacts, no damage estimate)",&mut on) {
        BOOK.with(|b|{
            if on {b.session=b.session.wrapping_add(1).max(1);b.used=0;LAST.with(|v|*v=None);}
            b.active=on;ENABLED.store(on as u32,Release);
        });
    }
    if let Some((last,z))=LAST.with(|v|*v) {
        if let (Some((a,b)),false)=(last.first,last.varying) {
            imgui::text(&format!("Last #{}.{} monster {} part {} row {} action {}:{} charged={} resolve={} | cut/blunt/shot: {}/{}/{} -> {}/{}/{}",last.ticket.session,last.ticket.seq,last.kind,last.part,z,last.action.0,last.action.1,last.charged,last.resolve,a[0],a[1],a[2],b[0],b[1],b[2]));
        }else{imgui::text("Last contact: no unique hitzone row. See GU_ZONE_ROW in Forge log.");}
    }
}
pub fn take()->Option<Ticket>{
    if !enabled(){return None;}
    BOOK.with(|b|{
        if !b.active{return None;}
        b.used+=1;let t=Ticket{session:b.session,seq:b.used};
        if b.used>=LIMIT {b.active=false;ENABLED.store(0,Release);}
        Some(t)
    })
}
#[derive(Clone,Copy)]
pub struct Info{
    pub ticket:Ticket,pub action:(u16,u16),pub weapon:Option<u8>,pub kind:u16,pub slot:u8,pub part:u8,
    pub charged:bool,pub resolve:bool, pub reads:u16,
    pub first:Option<([u8;10],[u8;10])>,pub varying:bool,
}
impl Info{
    pub fn sample(&mut self,a:[u8;10],b:[u8;10]){
        let pair=(a,b);self.reads=self.reads.saturating_add(1);
        if let Some(p)=self.first{self.varying|=p!=pair;} else{self.first=Some(pair);}
    }
    pub fn finish(&self,zone:u8){
        let t=self.ticket;
        BOOK.with(|b|if b.session==t.session{
            LAST.with(|v|if v.as_ref().is_none_or(|(old,_)|old.ticket.session!=t.session || old.ticket.seq<=t.seq){*v=Some((*self,zone));});
        });
        match(self.first,self.varying){
            (Some((a,b)),false)=>forge::log::prelude::info!("GU_ZONE_ROW session={} seq={} hunter={} monster={} part={} zone_row={} weapon={:?} action={}:{} charged={} resolve={} lookups={} before={:?} after={:?}",t.session,t.seq,self.slot,self.kind,self.part,zone,self.weapon,self.action.0,self.action.1,self.charged,self.resolve,self.reads,a,b),
            _=>forge::log::prelude::info!("GU_ZONE_ROW session={} seq={} status={} lookups={} part={} zone_row={}",t.session,t.seq,if self.varying{"mixed"}else{"no_lookup"},self.reads,self.part,zone),
        }
    }
}
