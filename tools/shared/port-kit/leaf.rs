use anyhow::{Result,Context,ensure,bail};
use std::{fs,collections::BTreeMap};
#[allow(dead_code)]
mod hd {
    use super::*;
    include!(concat!(env!("OUT_DIR"),"/behavior.rs"));
    include!("hd.rs");
    pub fn lower_one(raw:&[u8])->Result<(Vec<u8>,Vec<Action>,BTreeMap<u8,u8>)>{
        let mut s=Script(raw);
        let mut seq=BTreeMap::new();
        let mut actions=vec![];
        let mut queries=BTreeMap::new();
        while !s.0.is_empty(){
            match s.0[0]{
                5=>{
                    let a=s.action()?;
                    if !seq.contains_key(&a){
                        let id=u8::try_from(actions.len())?;
                        seq.insert(a,vec![0,ACTION_GROUP,id]);actions.push(a);
                    }
                }
                0x42=>{
                    s.take()?;
                    if s.take()?==0{
                        let deg=s.take()?;
                        ensure!((1..=180).contains(&deg),"angle outside 1..180");
                        let id=u8::try_from(queries.len())?;
                        queries.entry(deg).or_insert(id);
                    }
                }
                255=>break,
                op=>bail!("unsupported readback opcode {op:02x}"),
            }
        }
        Ok((lower(Script(raw),&seq,255,&queries,0)?,actions,queries))
    }
}
include!("yaw.rs");
fn main()->Result<()>{
    let mut args=std::env::args().skip(1);
    let hex=args.next().context("hex macro followed by unsigned GU angle deltas")?;
    ensure!(hex.is_ascii() && hex.len()%2==0,"hex");
    let bytes=(0..hex.len()).step_by(2).map(|i|u8::from_str_radix(&hex[i..i+2],16)).collect::<Result<Vec<_>,_>>()?;
    let (code,actions,queries)=hd::lower_one(&bytes)?;
    let thresholds:Vec<_>=queries.iter().map(|(&deg,&q)|(q,((u32::from(deg)*65536+180)/360) as u16)).collect();
    for a in args{
        let delta=a.parse::<u16>()?;
        let resolve=|resume|resolve_leaf(&code,Some(delta),resume,255,&thresholds).context("not a supported action continuation");
        let (id,turn)=resolve(false)?;
        let (g,s)=actions[id as usize];
        let mut chain=format!("{g}:{s}");
        if turn{
            let (next,again)=resolve(true)?;
            ensure!(!again,"loop");
            let (g,s)=actions[next as usize];
            chain.push_str(&format!(" -> {g}:{s}"));
        }
        println!("{delta} {chain}");
    }
    Ok(())
}