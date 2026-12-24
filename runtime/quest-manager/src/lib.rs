#![no_std]
extern crate alloc;
use alloc::{vec::Vec,collections::BTreeMap};
mod classification;
use core::ffi::{CStr,c_void};
use mhgu_sdk::{quest::is_valid_custom_quest_id,scene,sync::Shared};

fn read<T:Copy>(addr:u32)->T {unsafe{(addr as *const T).read_volatile()}}
fn byte(addr:u32)->u8{read(addr)}
fn set(addr:u32,v:u8){unsafe{(addr as *mut u8).write_volatile(v)}}
fn base()->u32{forge::mem::text_addr()}
macro_rules! call {
 ($off:expr,$($a:expr),+) => {{
 let args=[$($a as u32),+];
 native($off,&args)
 }};
}
fn native(off:u32,args:&[u32])->u32{
 let f=(base()+off) as usize;
 unsafe{match *args{
 [a,b]=>core::mem::transmute::<usize,unsafe extern "C" fn(u32,u32)->u32>(f)(a,b),
 [a,b,c]=>core::mem::transmute::<usize,unsafe extern "C" fn(u32,u32,u32)->u32>(f)(a,b,c),
 [a,b,c,d]=>core::mem::transmute::<usize,unsafe extern "C" fn(u32,u32,u32,u32)->u32>(f)(a,b,c,d),
 _=>unreachable!()
 }}
}

const SOURCES:[&CStr;8]=[c"全部扩展任务",c"边境",c"探索",c"怪物猎人 4G",c"怪物猎人 Online",c"曙光",c"原创任务",c"其他来源"];
const STARS:[&CStr;4]=[c"G1",c"G2",c"G3",c"G4"];
// GU 1.4 content packs. Named exceptions precede the project ID ranges.
fn source(id:u32,classes:&BTreeMap<u32,usize>)->usize{if let Some(&row)=classes.get(&id){return row}match id{
 11009970=>6,
 10011585|10010295=>2,
 10011398=>4,
 10011496..=10011499=>5,
 11000000..=11999999=>1,
 12000000..=12999999=>2,
 14000000..=14999999=>3,
 _=>7
}}
#[derive(PartialEq,Clone,Copy)]
enum Page{Stock,Sources,Stars,List}
struct Menu{
 panel:u32,stock:u8,page:Page,
 classes:BTreeMap<u32,usize>,quests:[Vec<u32>;4],sources:Vec<usize>,stars:Vec<usize>,
 src_row:usize,star_row:usize,selected:Vec<u32>,
}
static MENU:Shared<Option<Menu>>=Shared::new(None);
fn cursor(ui:u32,n:u8,row:u8){
 call!(0x54edec,ui+0x1370,n,1,0);
 set(ui+0x137d,row.min(n-1));
}
impl Menu{
 fn open(ui:u32)->Option<Self>{
 let p=ui+0x3c;
 let stock=byte(p+0x60);
 if byte(p+0x59)!=4||stock==0||stock>=8{return None}
 let mgr=read::<u32>(base()+0x188ae38);
 if mgr==0{return None}
 let mut classes=classification::load();
 let mut seen=[false;8];
 let quests=core::array::from_fn(|star|{
 let mut v=Vec::new();
 let category=10+star as u32;
 if !(0..stock).any(|i|byte(p+0x61+i as u32)==category as u8){return v}
 let n=call!(0x3bc9f8,mgr,category+1);
 let ptr=call!(0x3bc96c,mgr,category+1);
 if ptr!=0{
 for i in 0..n{
 let id=read::<u32>(ptr+4*i);
 if is_valid_custom_quest_id(id)&&call!(0x54af8c,id,255,0)&255!=0{
 classification::resolve(id,&mut classes,source(id,&BTreeMap::new()));
 seen[source(id,&classes)]=true;
 v.push(id);
 }
 }
 }
 v
 });
 if !seen.contains(&true){return None}
 seen[0]=true;
 let sources=(0..8).filter(|i|seen[*i]).collect();
 let row=byte(ui+0x137d);
 cursor(ui,stock+1,row);
 Some(Self{panel:p,stock,page:Page::Stock,classes,quests,sources,stars:Vec::new(),src_row:0,star_row:0,selected:Vec::new()})
 }
 fn activate(&mut self,page:Page){
 self.page=page;
 let(n,row)=match page{
 Page::Stock=>(self.stock+1,self.stock),
 Page::Sources=>(self.sources.len()as u8,self.src_row as u8),
 Page::Stars=>(self.stars.len()as u8,self.star_row as u8),
 Page::List=>return,
 };
 cursor(self.panel-0x3c,n,row);
 }
 fn input(&mut self,ui:u32)->Option<u32>{
 let p=self.panel;
 if byte(p+1)!=1{return None}
 let row=byte(ui+0x137d)as usize;
 let pad=read::<u32>(base()+0x188c670);
 if pad==0{return None}
 let key=read::<u32>(pad+0x6bfc);
 if key&0x2000!=0{
 match self.page{
 Page::Stock=>{
 if row!=self.stock as usize{return None}
 self.src_row=0;
 self.activate(Page::Sources);
 }
 Page::Sources=>{
 let &src=self.sources.get(row)?;
 self.src_row=row;
 self.stars=(0..4).filter(|&s|self.quests[s].iter().any(|&q|src==0||source(q,&self.classes)==src)).collect();
 self.star_row=0;
 self.activate(Page::Stars);
 }
 Page::Stars=>{
 let &star=self.stars.get(row)?;
 let src=self.sources[self.src_row];
 self.selected=self.quests[star].iter().copied().filter(|&q|src==0||source(q,&self.classes)==src).collect();
 self.star_row=row;
 self.page=Page::List;
 set(p+7,10+star as u8);
 call!(0x54f260,1,0x9a);
 return Some(1)
 }
 Page::List=>return None,
 }
 call!(0x54f260,1,0x9a);
 return Some(0)
 }
 if key&0x4000!=0{
 match self.page{
 Page::Sources=>self.activate(Page::Stock),
 Page::Stars=>self.activate(Page::Sources),
 _=>return None,
 }
 call!(0x54f260,0,2);
 return Some(0)
 }
 None
 }
 fn draw(&self,ui:u32){
 let view=call!(0x65cb3c,ui,2);
 if view==0{return}
 let focus=byte(ui+0x137d)as usize;
 for (i,w) in [8,9,10,11,12,13,14,24].into_iter().enumerate(){
 let label=match self.page{
 Page::Stock if i==self.stock as usize=>Some(c"扩展任务"),
 Page::Stock|Page::List=>continue,
 Page::Sources=>self.sources.get(i).map(|&s|SOURCES[s]),
 Page::Stars=>self.stars.get(i).map(|&s|STARS[s]),
 };
 call!(0x56e528,view,36+i,0);
 call!(0x56e528,view,w,label.is_some()as u32);
 if let Some(text)=label{
 // Same text-only row variant and focus translation as 0x616a3c.
 call!(0x56e530,view,w,2,0);
 call!(0x56ea08,view,w,4,text.as_ptr());
 call!(0x56e538,view,w,1_000_007);
 call!(0x56e530,view,w,7,(focus!=i)as u32);
 unsafe{shift(read(view+0x24),w,if focus==i{0xc2000000}else{0},base()+0x545a40)}
 }
 }
 }
}

#[unsafe(naked)]
unsafe extern "C" fn shift(_layout:u32,_widget:u32,_bits:u32,_target:u32){
 core::arch::naked_asm!("vmov s0,r2","bx r3")
}

#[forge::hook(offset=0x781e60)]
unsafe fn update(ui:u32)->u32{
 let panel=ui+0x3c;
 let before=byte(panel);
 let result=original!(ui);
 let after=byte(panel);
 if before!=after{
 MENU.with(|slot|{
 if after==2{
 if let Some(m)=slot.as_mut().filter(|m|m.panel==panel&&m.page==Page::List){
 m.activate(Page::Stars);
 }else if before==1{*slot=Menu::open(ui)}
 }else if after<=1||before==1{*slot=None}
 });
 }
 result
}
#[forge::hook(offset=0x784288)]
unsafe fn input(ui:u32,p:u32)->u32{
 let handled=MENU.with(|m|m.as_mut().filter(|s|s.panel==p).and_then(|s|s.input(ui)));
 if let Some(r)=handled{return r}
 original!(ui,p)
}
#[forge::hook(offset=0x782af8)]
unsafe fn draw(ui:u32)->u32{
 let r=original!(ui);
 if byte(ui+0x3c)==2{
 MENU.with(|m|if let Some(s)=m.as_ref().filter(|s|s.panel==ui+0x3c){s.draw(ui)});
 }
 r
}

// Only the normal list's bucket read. Keep the SDK's existing page,
// urgent, unlock, resource and quest-accept hooks in the call chain.
extern "C" fn bucket(mgr:u32,index:u32,panel:u32,n:u32)->u64{
 let filtered=MENU.with(|m|m.as_ref().filter(|s|s.panel==panel&&s.page==Page::List&&
 byte(panel)==5&&index==11+s.stars[s.star_row] as u32)
 .map(|s|(s.selected.as_ptr()as u32,s.selected.len()as u32)));
 let(ptr,len)=filtered.unwrap_or_else(||(call!(0x3bc96c,mgr,index),n));
 (len as u64)<<32|ptr as u64
}
extern "C" fn resume()->u32{base()+0x54bba4}
#[unsafe(naked)]
unsafe extern "C" fn bridge(){
 core::arch::naked_asm!(
 "mov r2,r4","mov r3,r9","bl {bucket}","mov r9,r1",
 "push {{r0,r1}}","bl {resume}","mov ip,r0","pop {{r0,r1}}",
 "mov r11,#0","bx ip",bucket=sym bucket,resume=sym resume)
}
extern "C" fn install(){
 let b=base();
 if read::<[u32;2]>(b+0x54bb9c)!=[0xebf9c372,0xe3a0b000]||
 read::<u32>(b+0x781e60)!=0xe92d48f0||read::<u32>(b+0x784288)!=0xe92d4070||
 read::<u32>(b+0x782af8)!=0xe92d47f0{return}
 let mut displaced:*const c_void=core::ptr::null();
 let h=unsafe{forge::sys::hook::forge_hook_create((b+0x54bb9c)as *const c_void,
 bridge as *const c_void,&raw mut displaced)};
 if h.original.is_null()&&displaced.is_null(){return}
 forge::install_hook!(b,input);
 forge::install_hook!(b,draw);
 forge::install_hook!(b,update);
 forge::log::prelude::info!("GU Quest Manager 0.2.0 installed");
}
#[forge::entry]
fn start(){scene::when_ready(install)}
