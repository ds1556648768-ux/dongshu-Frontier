use anyhow::{Context,Result,ensure,bail};
use std::{fs,path::PathBuf,collections::BTreeMap};
use mhfz_resource::image as mhf_image;
use mhgu_resource::{tex,stage::AreaInfo};
include!(concat!(env!("OUT_DIR"),"/map.rs"));

#[allow(dead_code)]
mod hd {
    use super::*;
    include!(concat!(env!("OUT_DIR"),"/behavior.rs"));
    include!("hd.rs");
}
fn main()->Result<()> {
    let mut a=std::env::args().skip(1);
    let mode=a.next().context("mode")?;
    let dir=PathBuf::from(a.next().context("output")?);
    match mode.as_str(){
        "map"=>{
            let src=mhf_image::decode(&fs::read(a.next().context("atlas")?)?)?;
            let mut num=||->Result<f32>{Ok(a.next().context("projection parameter")?.parse()?)};
            let step=(num()?,num()?);
            let center=(num()?,num()?);
            let pix=resample_minimap_from_source(&src,None,
                (src.width as f32/2.,src.height as f32/2.),step,center);
            fs::write(dir.join("overview.tex"),tex::rgba8_unmipped(256,256,&pix)?)?;
            let bytes=fs::read(dir.join("projection.input"))?;
            let area=AreaInfo::from_bytes(&bytes)?;
            ensure!(area.to_bytes()==bytes,"area codec");
            fs::write(dir.join("projection-only.area"),area.to_bytes())?;
        }
        "carve"=>{
            use monster_port::{carve::{CarveGeometry,BodyCarve},gathering::Gathering};
            use mhgu_resource::arc;
            let tag=a.next().context("species tag")?;
            let bank:u8=a.next().context("bank")?.parse()?;
            let joint=a.next().context("joint")?.parse()?;
            let radius=a.next().context("body radius")?.parse()?;
            let tail:u16=a.next().context("tail radius")?.parse()?;
            let geometry=CarveGeometry{body:Some(BodyCarve{joint,radius}),tail_radius:(tail!=0).then_some(tail)};
            let drops=Gathering::load(&dir.join("port.toml"),"body",20000..=39999)?.context("manifest")?;
            let mut assets=vec![];
            geometry.assets(&tag,&drops,&[],&mut assets)?;
            assets.retain(|a|a.kind==arc::PARTS||a.name.ends_with(&format!("hagi_s{bank}_{tag}")));
            ensure!(assets.len()==2,"bank");
            fs::write(dir.join("bank.arc"),arc::encode(&assets)?)?;
        }
        "hd"=>hd::compile(&dir)?,
        _=>bail!("unknown mode")
    }
    Ok(())
}
