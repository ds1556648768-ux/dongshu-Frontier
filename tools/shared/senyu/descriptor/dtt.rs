use anyhow::{Result,Context,ensure};
use std::{fs,path::PathBuf};
use clap::Parser;
#[derive(Parser)]
struct Args {
    #[arg(long)] emd:PathBuf, #[arg(long)] vita:PathBuf,
    #[arg(long)] manifest:PathBuf, #[arg(long)] output:PathBuf,
}
#[derive(serde::Deserialize)]
struct Group {ranks:Vec<usize>}
#[derive(serde::Deserialize)]
struct Zones {original_ids:[u8;2]}
#[derive(serde::Deserialize)]
struct Input {
    source_species:u8, rank_equivalence:Vec<Group>, hitzones:Zones,
    cut_part:Option<u8>, used_parts:Option<u8>,
}
fn main()->Result<()>{
    let a=Args::parse();
    let m:Input=serde_json::from_slice(&fs::read(a.manifest)?)?;
    let e=fs::read(a.emd)?;
    let v=fs::read(a.vita)?;
    fs::create_dir_all(&a.output)?;
    for (i,g) in m.rank_equivalence.iter().enumerate(){
        let mut candidate=None;
        for &rank in &g.ranks{
            let data=senyu_monster_port::detached_tune(&e,&v,m.source_species,rank,m.hitzones.original_ids,m.cut_part,m.used_parts.unwrap_or(0))?;
            ensure!(candidate.as_ref().is_none_or(|d|d==&data),"rank group {i} not byte equivalent");
            candidate=Some(data);
        }
        fs::write(a.output.join(format!("group-{i}.dtt")),candidate.context("empty rank group")?)?;
    }
    Ok(())
}