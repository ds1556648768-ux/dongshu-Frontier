//! Source and pre-encoding observations only. No output game assets.
use anyhow::{Context,Result,ensure};
use std::{fs,path::PathBuf,collections::{BTreeMap,BTreeSet},cell::RefCell};
use mhfz_resource::{fmod,fmod::Fmod,image,model,pac,rig::Rig,motion::MotionArchive};
use serde_json::{Value,json};
use clap::Parser;
include!(concat!(env!("OUT_DIR"),"/probe_modules.rs"));
use effects::{particle_proof,half,native::{self,Compiler,MonsterEmitter,monster_emitters}};
struct ParticleBank{id:u16,data:Vec<u8>,emitters:BTreeMap<u16,MonsterEmitter>}
include!(concat!(env!("OUT_DIR"),"/banks.rs"));

thread_local!{static EVENTS:RefCell<Vec<Value>>=const{RefCell::new(Vec::new())};}
fn log(value:Value){EVENTS.with(|v|v.borrow_mut().push(value))}
fn hex(bytes:&[u8])->String{bytes.iter().map(|b|format!("{b:02x}")).collect()}

#[derive(Parser)]
struct Options{
    /// Team PAC input, or supply a directory of readable intermediate members.
    #[arg(long,conflicts_with="parts",required_unless_present="parts")]pac:Option<PathBuf>,
    /// rig.fskl, motion.mot, bank-<id>.bin and optional effects.fmod
    #[arg(long)]parts:Option<PathBuf>,
    #[arg(long)]romfs:PathBuf,
    #[arg(long)]clip:usize,
    #[arg(long)]bank:u16,
    #[arg(long)]selector:u16,
    #[arg(long)]namespace:String,
    #[arg(long)]out:PathBuf,
}

fn motion(rig:&Rig,bytes:&[u8],clip:usize)->Result<Value>{
    ensure!(clip<200,"clip must be a local MOT slot");
    let bank=MotionArchive::from_directory(bytes)?;
    let ids=rig.by_id.iter().map(|(&id,&i)|(i,id)).collect::<BTreeMap<_,_>>();
    let mut groups=vec![];
    for (root,&start) in rig.roots.iter().enumerate(){
        let mut first=BTreeMap::new();
        for i in rig.motion_nodes(start,None){first.entry(rig.joints[i].tag).or_insert(i);}
        for (tag,joint) in first{
            let order=rig.motion_nodes(joint,Some(tag)).collect::<Vec<_>>();
            let bones=order.iter().map(|i|ids[i]).collect::<Vec<_>>();
            groups.push(json!({"root":root,"root_joint":start,"tag":tag,"first":joint,
                "count":order.len(),"order":order,"bone_ids":bones}));
        }
    }
    let mut layers=vec![];
    let mut coverage=BTreeMap::<usize,BTreeMap<usize,Vec<usize>>>::new();
    for (group,dir) in bank.groups.iter().enumerate(){
        ensure!(dir.motion_offsets.len()<=100,"overlapping groups");
        let channel=group/2;
        for (local,off) in dir.motion_offsets.iter().enumerate(){
            if off.is_none(){continue}
            let id=group*100+local;
            let mot=bank.motion_by_native_id(id)?.context("missing motion")?;
            let n=mot.tracks.len();
            coverage.entry(channel).or_default().entry(n).or_default().push(id%200);
            if id%200!=clip{continue}
            let by_count=groups.iter().enumerate().filter(|(_,g)|g["count"]==n).map(|(i,_)|i).collect::<Vec<_>>();
            let by_tag=groups.iter().enumerate().filter(|(_,g)|g["tag"]==channel).map(|(i,_)|i).collect::<Vec<_>>();
            let both=by_count.iter().filter(|i|by_tag.contains(i)).copied().collect::<Vec<_>>();
            let candidates=by_tag.iter().map(|&i|{
                let size=groups[i]["count"].as_u64().unwrap() as usize;
                json!({"group":i,"track_minus_joint":n as i64-size as i64,
                    "tag":groups[i]["tag"],"root":groups[i]["root"],"joint_count":size,
                    "first":groups[i]["first"],"candidate_track_nodes":(0..n).map(|j|groups[i]["order"].get(j)).collect::<Vec<_>>(),
                    "missing_tracks":size.saturating_sub(n),"unassigned_tracks":n.saturating_sub(size)})
            }).collect::<Vec<_>>();
            let tracks=mot.tracks.iter().map(|t|json!({"offset":t.offset,"mask":t.header.kind,
                "channels":t.channels.iter().map(|c|json!({"offset":c.offset,"kind":c.header.kind,
                "slot":c.target_slot(),"key_count":c.native_key_count(),"block":hex(c.as_bytes())})).collect::<Vec<_>>()})).collect::<Vec<_>>();
            layers.push(json!({"channel":channel,"directory":group,"native_slot":id,
                "offset":mot.offset,"track_count":n,"tracks":tracks,"count_matches":by_count,
                "native_order_candidates":candidates,"tag_matches":by_tag,"tag_and_count_matches":both,"binding":null}));
        }
    }
    ensure!(!layers.is_empty(),"no authored channel for this clip");
    let joints=rig.joints.iter().enumerate().map(|(i,j)|json!({"index":i,"bone_id":ids[&i],
        "parent":j.parent,"child":j.child,"sibling":j.sibling,"motion_tag":j.tag})).collect::<Vec<_>>();
    Ok(json!({"clip":clip,"roots":rig.roots,"joints":joints,"groups":groups,
        "coverage_by_channel_and_track_count":coverage,"layers":layers}))
}
fn main()->Result<()>{
    let o=Options::parse();
    let mut secondary=vec![];
    let (rig,mot,fx,mut bank)=if let Some(dir)=&o.parts{
        let data=fs::read(dir.join(format!("bank-{}.bin",o.bank)))?;
        let b=ParticleBank{id:o.bank,emitters:monster_emitters(&data)?,data};
        if dir.join("effects.fskl").exists(){secondary.push(("effects",fs::read(dir.join("effects.fskl"))?));}
        let mesh=dir.join("effects.fmod");
        (fs::read(dir.join("rig.fskl"))?,fs::read(dir.join("motion.mot"))?,
          mesh.exists().then(||fs::read(mesh)).transpose()?,b)
    }else{
        let source=pac::decode(fs::read(o.pac.as_ref().context("PAC input")?)?)?;
        let pair=pac::member(&source,0)?;
        let aux=pac::optional_member(&source,3)?;
        if let Some(bytes)=&aux {
            let entries=effects::half(bytes,0)?;
            if entries>1 {
                if let Some(other)=pac::optional_member(bytes,1)?{
                    secondary.push(("effects",other));
                }
            }
        }
        let geo=aux.map(|p|pac::optional_member(&p,0)).transpose()?.flatten();
        let b=particle_banks(&source)?.into_iter().find(|b|b.id==o.bank).context("missing particle bank")?;
        (pac::member(&pair,1)?,pac::member(&source,2)?,geo,b)
    };
    fs::create_dir_all(&o.out)?;
    let mut m=motion(&Rig::parse(&rig)?,&mot,o.clip)?;
    for (kind,bytes) in secondary{
        m["other_skeletons"][kind]=match Rig::parse(&bytes){
            Ok(rig)=>motion(&rig,&mot,o.clip)?,
            Err(e)=>json!({"parse_error":format!("{e:#}"),"bytes":bytes.len()}),
        };
    }
    fs::write(o.out.join("motion.json"),serde_json::to_vec(&m)?)?;
    let wep=fs::read(o.romfs.join("nativeNX/arc/player/quest/w00.arc"))?;
    let entries=mhgu_resource::arc::entries(&wep)?;
    let mut compiler=Compiler::new(&entries,particle_proof(&entries)?,&o.namespace)?;
    let local=fx.as_deref().map(Fmod::parse).transpose()?;
    compiler.use_monster_meshes(local.as_ref().map_or(0,|f|f.objects().count()));
    let emitter=bank.emitters.remove(&o.selector).context("missing selector")?;
    let repeat=emitter.repeat_interval;
    let records=native::source_records(&bank.data,o.selector)?;
    let result=compiler.monster_emitter(&bank.data,bank.id,o.selector,emitter);
    let events=EVENTS.with(|v|v.take());
    let error=result.err().map(|e|format!("{e:#}"));
    println!("roots={} groups={} selector={} err={error:?}",m["roots"],m["groups"].as_array().unwrap().len(),o.selector);
    for e in &events{
        if e["stage"]=="vector_check" && e["status"]!="in_range"{println!("{} {} {}",e["component"],e["count"],e["status"]);}
    }
    let report=json!({"bank":bank.id,"selector":o.selector,"repeat_interval":repeat,"source":records,
        "events":events,"encoder_error":error,"game_assets_written":false});
    fs::write(o.out.join("curves.json"),serde_json::to_vec(&report)?)?;
    Ok(())
}