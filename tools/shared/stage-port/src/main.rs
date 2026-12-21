#![allow(dead_code, unused_imports)]
include!(concat!(env!("OUT_DIR"),"/shared.rs"));

use mhfz_resource::{pac,stage::NsoBundle};

fn compare(path:&Path, expected:&[Asset])->Result<()> {
    let back=read_arc(path)?;
    ensure!(back.len()==expected.len(),"{} member count mismatch",path.display());
    for (a,b) in back.iter().zip(expected) {
        ensure!(a.kind==b.kind && a.name==b.name && a.data==b.data,
            "{} mismatch at {}",path.display(),b.name);
    }
    Ok(())
}

fn convert(stage:u16, dat:&Path,templates:&[&[u8]],reference:Option<PathBuf>)->Result<()> {
    let stem=format!("st{stage:03}");
    let prefix=format!(r"stage\unassigned_{stem}\{stem}");
    let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("out");
    let raw=fs::read(dat.join(format!("stage/{stem}.pac")))?;
    let clear=pac::decode(raw)?;
    let mut source=StagePac::parse(clear.clone())?;
    let textures=pac::optional_member(&clear,3)?.unwrap_or_default();
    let count=if textures.is_empty(){0}else{u32::from_le_bytes(textures.get(..4).context("short texture directory")?.try_into()?)};
    let bundle=source.nso_bundle.get_or_insert_with(||NsoBundle{
        stage_slot:0,placements:vec![],environment:vec![],nsos:BTreeMap::new()
    });
    let mut placed = 0;
    for (&id, nso) in &bundle.nsos {
        let instances = bundle.placements.iter()
            .filter(|p| u32::from(p.nso_id) == id).count();
        let Some(bytes) = &nso.fmod_bytes else { continue };
        if instances == 0 || nso.has_chunk_type(13) {
            println!("{stem}: excluded NSO {id} instances={instances} destructible={}", nso.has_chunk_type(13));
            continue;
        }
        ensure!(instances == 1, "NSO {id} needs multiple transforms");
        let mesh = Fmod::parse(bytes)?;
        println!("{stem}: NSO {id} objects={} materials={} textures={}",
            mesh.objects().count(), mesh.materials().count(), nso.texture_count()?);
        placed += 1;
    }
    println!("{stem}: textures={count} placed_nso={placed} env={} ground={} walls={}",
        source.entry0.as_ref().map_or(0,|m|m.env_bytes.len()),source.ground_hits.triangles.len(),source.wall_hits.triangles.len());
    // The main FMOD has no placement. Use an ID outside the u16 placement range.
    const MAIN:u32=u32::MAX;
    if let Some(main)=source.entry0.as_ref().filter(|_|count>0) {
        let mesh=Fmod::parse(&main.fmod_bytes)?;
        println!("{stem}: objects={} materials={}",mesh.objects().count(),mesh.materials().count());
        if mesh.objects().next().is_some() && mesh.materials().next().is_some() {
            ensure!(!bundle.nsos.contains_key(&MAIN),"reserved carrier in use");
            bundle.nsos.insert(MAIN,NsoArchive{header_id:0,chunk_types:vec![],fmod_bytes:Some(main.fmod_bytes.clone()),fskl_bytes:None,textures_pac:Some(textures),meta:None});
        }
    }
    ensure!(bundle.nsos.contains_key(&MAIN)||placed>0,"no supported main model or placed NSO");
    let bundle=source.nso_bundle.as_ref().unwrap();
    let visual=convert_nso_visual_subset(&source,0,&prefix,&stem,&stem,[0.;3],templates,
        |id,nso| id == MAIN || (!nso.has_chunk_type(13) && bundle.placement_for(id).is_some()))?;
    for kind in [MODEL,MATERIAL,TEXTURE] {
        ensure!(visual.iter().any(|a|a.kind==kind&&!a.data.is_empty()),"missing visual {kind:x}");
    }
    let mut collision=Vec::new();
    raw_collision(&source,&stem,&prefix,&mut collision)?;
    let mut files=vec![];
    for (part,assets) in [("visual",&visual),("collision",&collision)] {
        let file=format!("{stem}-{part}.unassigned.arc");
        let path=root.join(&file);
        let tmp=path.with_extension("arc.next");
        write_arc(&tmp,assets)?;
        compare(&tmp,assets)?;
        if let Some(dir)=&reference {compare(&dir.join(&file),assets)?;}
        files.push((tmp,path));
    }
    for (tmp,path) in files {fs::rename(tmp,path)?;}
    println!("{stem}: visual={} collision={} readback=OK reference={}",visual.len(),collision.len(),reference.is_some());
    Ok(())
}

fn main()->Result<()> {
    let mut args=std::env::args_os().skip(1);
    let stage=args.next().context("stage number required")?.to_string_lossy().parse()?;
    let reference=args.next().map(PathBuf::from);
    ensure!(args.next().is_none(),"unexpected arguments");
    let dat=PathBuf::from(std::env::var_os("MHFZ_DAT").context("MHFZ_DAT")?);
    let romfs=PathBuf::from(std::env::var_os("MHGU_ROMFS").context("MHGU_ROMFS")?);
    let m=material_sources(&romfs)?;
    convert(stage,&dat,&[&m[0],&m[1]],reference)
}

