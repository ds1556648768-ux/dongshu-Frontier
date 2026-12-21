use super::contact_api::{Contact,Life};

/// One per binding. Drain HP separately at the native HP reconciliation boundary.
/// Only the monster owner is allowed to interpret the components or change phase.
pub struct Ledger {
    life:Life, seq:u64, pending:u64, known:bool,
}
impl Ledger {
    pub fn new(life:Life)->Self{Self{life,seq:0,pending:0,known:true}}
    pub fn resume(life:Life,seq:u64)->Self{Self{life,seq,pending:0,known:true}}
    pub fn account(&mut self,c:&Contact)->bool{
        if c.life!=self.life || c.contact_seq<=self.seq{return false}
        self.known &= self.seq.checked_add(1)==Some(c.contact_seq) && c.accepted_queue_amount>0;
        self.seq=c.contact_seq;
        if let Some(total)=self.pending.checked_add(c.accepted_queue_amount.into()){
            self.pending=total;
        }else{self.known=false}
        self.known
    }
    pub fn contact(&mut self,c:&Contact,mut classify:impl FnMut(&Contact)->bool)->bool{
        if !self.account(c){return false}
        if self.known{
            self.known=match c.outcome{
                1=>classify(c),
                2=>true,
                _=>false,
            }
        }
        self.known
    }
    pub fn reconcile(&mut self,observed_loss:u64)->bool{
        self.known &= core::mem::take(&mut self.pending)==observed_loss;
        self.known
    }
}
