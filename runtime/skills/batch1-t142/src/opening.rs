//! Native projectile distance bands, evaluated individually for each contact.
use super::*;

type IntParam=unsafe extern "C" fn(u32,u32,i32)->i32;
type ShellInt=unsafe extern "C" fn(u32,u32)->i32;
type Mode=unsafe extern "C" fn(u32,u32,u32,u32)->u32;

// These native readers return in s0 even though the plugin uses soft-float ABI.
core::arch::global_asm!(
    ".syntax unified",
    ".arm",
    ".fpu vfpv3",
    ".text",
    ".align 2",
    ".hidden t142_range_param",
    ".type t142_range_param,%function",
    "t142_range_param:",
    "push {{r4,lr}}",
    "blx r3",
    "vmov r0,s0",
    "pop {{r4,pc}}",
);
unsafe extern "C" {
    fn t142_range_param(source:u32,index:u32,subtype:i32,reader:u32)->u32;
}

unsafe fn int_param(source:u32,index:u32)->i32 {
    let get:IntParam=core::mem::transmute(addr(0x4a30dc));
    get(source,index,-1)
}

unsafe fn float_param(source:u32,index:u32,reader:u32)->f32 {
    f32::from_bits(t142_range_param(source,index,-1,addr(reader)))
}

fn center(progress:f32,first:f32,last:f32)->bool {
    let third=(last-first)/3.;
    first>=0. && third>0. && progress>=first+third && progress<last-third
}

unsafe fn gun(source:u32,shot:u32,progress:f32,ballistics:bool)->Option<(f32,f32)> {
    // 118772C receives 16AD280[2FF984 - 1] or the default 0 for Normal 1.
    let subtype=read::<u8>(shot,8);
    if !matches!(subtype,0..=5|9..=11|47|48) || read::<u8>(source,5584)!=1 {return None;}
    // Crag's impact enters the same range calculation as Normal and Pierce.
    // 46CFFC clears flight age and marks the attached fuse after impact.
    if matches!(subtype,9..=11) && (read::<u8>(source,6)!=0 ||
        read::<u32>(source,5652)&0x10!=0) {return None;}
    let mut first=int_param(source,6);
    let mut span=int_param(source,7);
    if first<0 || span<=0 {return None;}
    if ballistics {
        if matches!(subtype,47|48) {first=(first-4).max(0);}
        span+=int_param(source,11).max(0);
    }
    let last=first+span;
    let first=if read::<u8>(shot,44)&2!=0 {0}else{first};
    if !center(progress,first as f32,last as f32) {return None;}
    let multiplier=if read::<u8>(source,5613)&0x20!=0 {1.75}
        else if read::<u8>(source,5611)&0x40!=0 {1.7}else{1.5};
    Some((read(source,5556),multiplier))
}

unsafe fn arrow_center(source:u32,shot:u32,progress:f32,ballistics:bool)->Option<()> {
    if read::<u8>(shot,32)!=0 || read::<u32>(source,5624)!=1 ||
        int_param(source,0)<1 {return None;}
    let mut first=float_param(source,6,0x4a3164);
    let mut last=float_param(source,7,0x4a3164);
    if first<0. || last<=first {return None;}
    if ballistics {
        first+=float_param(source,12,0x4a3164);
        last+=float_param(source,11,0x4a3164);
    }
    if read::<u8>(shot,18)&2!=0 {first=0.;}
    let projectile_type=read::<u8>(shot,8);
    let shell_int:ShellInt=core::mem::transmute(addr(0x4a2e90));
    let speed_already_adjusted=matches!(projectile_type,17..=21) && shell_int(source,4)==1;
    if read::<u8>(shot,16)==2 && !speed_already_adjusted {
        let speed=float_param(source,3,0x4a2ed0);
        if speed<=0. {return None;}
        first/=speed;
        last/=speed;
    }
    center(progress,first,last).then_some(())
}

unsafe fn arrow_range(source:u32,shot:u32,actor:u32,hit:u32)->Option<f32> {
    let current=read::<u32>(source,5624);
    if current>4 {return None;}
    let stage=if read::<u8>(shot,32)!=0 {1}else{current};
    let row=addr(0x162b5e4)+8*stage;
    if read::<u8>(row,0)!=read::<u8>(hit,58) {return None;}
    if stage!=1 {return Some(read(row,4));}
    let method=read::<u32>(read(actor,0),432);
    let query:Mode=core::mem::transmute(method);
    let multiplier=if !matches!(read::<u8>(shot,8),35..=39) && query(actor,method,0,512)==1 {1.75}
        else if query(actor,method,0x4000,0)==1 {1.7}else{1.5};
    Some(multiplier)
}

fn power(base:f32,range:f32)->u16 {
    (base*range).clamp(1.,700.) as u16
}

unsafe fn replacement(hit:u32,actor:u32,equip:u32)->Option<(u16,u16)> {
    if hit==0 || actor==0 || local()!=actor || read::<u8>(hit,109)!=1 {return None;}
    let opening=equip!=0 && read::<u32>(actor,5060)==equip && points::has(equip+4,points::OPENING_EFFECT);
    let (source,shot)=status_pursuit::direct_projectile(actor,hit)?;
    let progress=read::<f32>(source,4984);
    let native_skill:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0x2864c4));
    let ballistics=opening && [136,277,295].into_iter().any(|id|native_skill(actor,id)!=0);
    let before=read::<u16>(hit,56);
    let after=match read::<u32>(shot,4) {
        42 if opening && read::<u8>(hit,58)==12=>{
            let (base,range)=gun(source,shot,progress,ballistics)?;
            if !base.is_finite() || base<=0. || before!=power(base,range) {return None;}
            power(base,range+0.10)
        }
        52=>{
            let base=read::<u16>(source,5632);
            let paid=bow_consumption::power(source,shot,base);
            let new_range=opening && arrow_center(source,shot,progress,ballistics).is_some();
            if paid.is_none() && !new_range {return None;}
            let range=arrow_range(source,shot,actor,hit)?;
            if base==0 || before!=power(f32::from(base),range) {return None;}
            power(f32::from(paid.unwrap_or(base)),range+if new_range {0.10}else{0.})
        }
        _=>return None,
    };
    (before!=after).then_some((before,after))
}

pub unsafe fn scoped<R>(hit:u32,actor:u32,equip:u32,run:impl FnOnce()->R)->R {
    let Some((before,after))=replacement(hit,actor,equip) else {return run();};
    let field=(hit+56) as *mut u16;
    field.write_unaligned(after);
    let result=run();
    if field.read_unaligned()==after {field.write_unaligned(before);}
    result
}
