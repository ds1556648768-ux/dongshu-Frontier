//! Static constant-return providers in the Vita species dispatcher.
//! Map-dependent functions are not interchangeable with this provider class.
use crate::Vita;
use anyhow::{ensure,Context,Result};
pub struct Binding {pub case:u32,pub provider:u32,pub descriptor:u32}

fn half(b:&[u8],at:usize)->Result<u16>{
    Ok(u16::from_le_bytes(b.get(at..at+2).context("short Thumb instruction")?.try_into()?))
}
fn immediate(b:&[u8],at:usize,op:u16)->Result<u32>{
    let x=half(b,at)?;
    let y=half(b,at+2)?;
    ensure!(x&0xfbf0==op && y&0x8f00==0,"not a constant return in r0");
    Ok((u32::from(x&15)<<12)|(u32::from(x&0x400)<<1)|(u32::from(y&0x7000)>>4)|u32::from(y&255))
}
fn call(pc:u32,b:&[u8])->Result<u32>{
    let x=u32::from(half(b,0)?);
    let y=u32::from(half(b,2)?);
    ensure!(x&0xf800==0xf000 && y&0xd000==0xd000,"unsupported provider call");
    let s=x>>10&1;
    let i1=1^(y>>13&1)^s;
    let i2=1^(y>>11&1)^s;
    let rel=(s<<24)|(i1<<23)|(i2<<22)|((x&1023)<<12)|((y&2047)<<1);
    Ok((pc+4).wrapping_add_signed(((rel<<7) as i32)>>7))
}
pub fn resolve(v:&Vita<'_>,species:u8)->Result<Binding>{
    const DISPATCH:u32=0x816b031c;
    let code=v.at(DISPATCH)?;
    ensure!(code.starts_with(&[0x10,0xb5,0xc9,0xb2,0x84,0x39,0xc2,0xb2,0x2c,0x29,
        0x4f,0xf0,0,0,0x31,0xd8,0xdf,0xe8,0x11,0xf0]),"unsupported Vita species dispatch");
    let index=species.checked_sub(code[4]).context("not a native species")?;
    ensure!(index<=code[8],"no native descriptor case");
    let table=DISPATCH+20;
    let case=table+2*u32::from(half(code,20+2*usize::from(index))?);
    let branch=v.at(case)?;
    ensure!(branch.starts_with(&[0x10,0x1c]),"no dedicated constant getter for species {species}");
    let provider=call(case+2,&branch[2..])?;
    let getter=v.at(provider)?;
    ensure!(half(getter,8)?==0x4770,"map-dependent or dynamic provider {provider:#x}");
    let descriptor=immediate(getter,0,0xf240)? | (immediate(getter,4,0xf2c0)?<<16);
    ensure!(descriptor!=0 && descriptor%4==0,"unaligned descriptor");
    for offset in [0,72] {
        let directory=v.ptr(descriptor+offset)?;
        ensure!(directory!=0 && directory%4==0,"absent or unaligned directory");
        v.at(v.ptr(directory)?)?;
    }
    Ok(Binding{case,provider,descriptor})
}