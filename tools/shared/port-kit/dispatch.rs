// Source state lookup and two-step dispatch for a conditional prelude.
// Nonmatching target, unavailable branch, or failed admission never reroll.
pub struct State {
    pub table:u16, pub key:u8, pub main:Option<u8>, pub tickets:&'static [u8]
}
include!("generated.rs");

include!("yaw.rs");
pub fn query(id:u8,relative:Option<u16>)->Option<i32>{yaw_query(id,relative,VALID,YAW)}
pub fn draw(table:u16,key:u8,band:u8,ticket:u8)->Option<u8>{
    if ticket>=32{return None}
    let state=STATES.iter().find(|s|s.table==table && s.key==key)?;
    state.tickets.get(usize::from(band)*32+usize::from(ticket)).copied()
}
pub fn action(id:u8,relative:Option<u16>,after_turn:bool)->Option<(u8,bool)>{
    let &(_,code)=LEAVES.iter().find(|v|v.0==id)?;
    resolve_leaf(code,relative,after_turn,VALID,YAW)
}
