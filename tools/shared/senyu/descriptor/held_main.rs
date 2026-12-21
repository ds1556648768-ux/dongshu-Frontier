use mhfz_resource::{fmod,image,model,pac};
use anyhow::{Result,Context};
use std::{fs,path::PathBuf};
include!(concat!(env!("OUT_DIR"),"/probe_modules.rs"));
fn log(_:serde_json::Value){}
fn hex(b:&[u8])->String{b.iter().map(|x|format!("{x:02x}")).collect()}
fn main()->Result<()>{
    let dir=PathBuf::from(std::env::args_os().nth(1).context("expected prepared layer directory")?);
    let doc:serde_json::Value=serde_json::from_slice(&fs::read(dir.join("native-input.json"))?)?;
    let root=PathBuf::from(std::env::var_os("MHGU_ROMFS").context("MHGU_ROMFS")?);
    let wep=fs::read(root.join("nativeNX/arc/player/quest/w00.arc"))?;
    let entries=mhgu_resource::arc::entries(&wep)?;
    let mut compiler=effects::native::Compiler::new(&entries,effects::particle_proof(&entries)?,doc["namespace"].as_str().context("namespace")?)?;
    for j in doc["layers"].as_array().context("layers")?{
        let bytes=compiler.held_layer(j)?;
        fs::write(dir.join(format!("layer-{}.efl",j["index"])),bytes)?;
    }
    Ok(())
}
