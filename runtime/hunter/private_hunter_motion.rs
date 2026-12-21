//! Paired MOT and FSKL inputs must already be plain standalone resources.
//! No package/container reader or decoder is called.
use std::{collections::BTreeSet,env,fs,path::Path};
use anyhow::{bail,ensure,Context,Result};
use glam::{Quat,Vec4};
use mhfz_resource::{fskl::Fskl,lmt::{bake,finish_loop},motion::{Motion,MotionArchive},rig::Rig};
use mhgu_resource::{arc,lmt::{Track,Usage,Writer}};
include!(concat!(env!("OUT_DIR"),"/team_human_layer_mix.rs"));

// PAIRED_MIXER_SEAM

fn word(b:&[u8],i:usize)->Result<u32>{
    Ok(u32::from_le_bytes(b.get(i..i+4).context("truncated word")?.try_into()?))
}

fn read_rig(p:&Path)->Result<Rig>{
    let b=fs::read(p)?;
    ensure!(word(&b,0)?==0xc0000000,"expected standalone plain FSKL");
    let checked=Fskl::parse(&b)?;
    ensure!(checked.trailing.is_empty() && checked.root_trailing.is_empty(),"incomplete FSKL boundary");
    checked.validate_hierarchy()?;
    let r=Rig::parse(&b)?;
    ensure!(r.joints.len()==21 && (0..21).all(|i|r.by_id.get(&(i as u16))==Some(&i)),
            "unexpected human rig IDs");
    let (lo,hi)=(r.bind(9,Some(0),Some(0))?,r.bind(12,Some(1),Some(0))?);
    ensure!(lo.iter().all(|bone|!hi.contains(bone)),"overlapping human rig groups");
    Ok(r)
}

fn clip<'a>(a:&MotionArchive<'a>,group:usize,slot:usize,tracks:usize)->Result<Motion<'a>>{
    let m=a.motion(group,slot)?.context("empty native clip slot")?;
    let end=m.offset.checked_add(m.header.byte_size as usize).context("invalid record span")?;
    let raw=a.as_bytes().get(m.offset..end).context("truncated native clip")?;
    ensure!(m.tracks.len()==tracks,"wrong native clip layer");
    let _=Motion::probe(raw)?;
    Ok(m)
}

fn main()->Result<()>{
    let args:Vec<_>=env::args().skip(1).collect();
    ensure!(args.len()>6,"plain.mot male.fskl female.fskl output.lmt output.arc resource pairs...");
    let b=fs::read(&args[0])?;
    let end=word(&b,4)? as usize;
    ensure!(end>=8 && end<=256*8 && end<=b.len() && end%8==0,"not a plain standalone MOT directory");
    let a=MotionArchive::from_directory(&b)?;
    let count=128+args.len()-6;
    let (mr,fr)=(read_rig(Path::new(&args[1]))?,read_rig(Path::new(&args[2]))?);
    let mut writer=Writer::new(count)?;
    let mut expected=Vec::new();
    for (i,spec) in args.iter().skip(6).enumerate(){
        let [g,s,ug,us]:[usize;4]=spec.split(':').map(str::parse::<usize>)
            .collect::<Result<Vec<_>,_>>()?.try_into().ok().context("bad native layer address")?;
        let lo=clip(&a,g,s,9)?;
        let hi=clip(&a,ug,us,12)?;
        let (duration,m,loop_,frames)=pair(&mr,&lo,&hi)?;
        let (other,f,wrap,end)=pair(&fr,&lo,&hi)?;
        ensure!((duration,loop_,frames)==(other,wrap,end),"inconsistent rig timeline");
        writer.clip_with_loop(i,frames,&m,loop_)?;
        expected.push((i,frames,loop_,m.len()));
        let different=!same_tracks(&m,&f);
        if different{
            writer.clip_with_loop(i+128,frames,&f,loop_)?;
            expected.push((i+128,frames,loop_,f.len()));
        }
        println!("source={g}:{s}/{ug}:{us} raw_tracks=9/12 raw_bytes={}/{} frames={}/{} output={i}:{frames},loop={loop_:?},female={different}",
                 lo.header.byte_size,hi.header.byte_size,duration.0,duration.1);
    }
    let lmt=writer.finish();
    ensure!(lmt.get(..6)==Some(b"LMT\0\x43\0") && usize::from(u16::from_le_bytes(lmt[6..8].try_into()?))==count,"invalid LMT");
    for i in 0..count{
        let pos=word(&lmt,8+i*4)? as usize;
        if let Some((_,frames,wrap,tracks))=expected.iter().find(|x|x.0==i){
            ensure!(pos>=8+count*4 && word(&lmt,pos+4)?==*tracks as u32 &&
                    word(&lmt,pos+8)?==*frames && word(&lmt,pos+12)?==wrap.unwrap_or(u32::MAX),
                    "LMT readback does not match {i}");
        }else{ensure!(pos==0,"unexpected output slot {i}")}
    }
    fs::write(&args[3],&lmt)?;
    ensure!(fs::read(&args[3])?==lmt,"LMT disk readback diverged");
    let member=&args[5];
    fs::write(&args[4],arc::encode(&[arc::Asset{name:member.clone(),kind:arc::MOTION,data:lmt.clone()}])?)?;
    let archive=fs::read(&args[4])?;
    let entries=arc::entries(&archive)?;
    ensure!(entries.len()==1 && entries[0].kind==0x76820d81 && entries[0].name==*member &&
            entries[0].unpack()?==lmt,"ARC member readback differs");
    Ok(())
}
