include!(concat!(env!("OUT_DIR"),"/team.rs"));
pub mod native;

// Enabled only for a measured source export. Keep the team's original
// default, influence count, bone lookup and finite/nonnegative checks.
fn skin_error_limit()->f32 {
    static LIMIT:std::sync::OnceLock<f32>=std::sync::OnceLock::new();
    *LIMIT.get_or_init(||std::env::var("SENYU_MAX_SKIN_ERROR").ok()
        .and_then(|v|v.parse::<f32>().ok()).filter(|v|*v>=1./1024. && *v<1.).unwrap_or(1./1024.))
}
pub fn inspect(elf:&Path,emd_path:&Path,species:u8,map:u8,counts:&[(u8,usize)])->Result<serde_json::Value>{
    use serde_json::json;
    let bytes=fs::read(elf)?;
    let vita=Vita::new(&bytes)?;
    let emd=fs::read(emd_path)?;
    let source=behavior::Source{vita:&vita,elf,emd:&emd,species,rank:None};
    let descriptor=source.map_descriptor(map)?;
    let proof=if species>0x83{
        let r=native::resolve(&vita,species)?;
        ensure!(r.descriptor==descriptor,"provider mismatch");
        json!({"case":r.case,"provider":r.provider,"kind":"constant_return"})
    }else{json!({"kind":"map_directory"})};
    let root=vita.at(descriptor)?;
    let mut dirs=Vec::new();
    for i in 0..=18 {
        let p=vita::word(root,4*i)?;
        if p!=0{dirs.push((i as u8,p))}
    }
    let mut tables=Vec::new();
    let mut routes=Vec::new();
    for &(group,count) in counts{
        ensure!(group<=18 && (1..=256).contains(&count),"invalid table span");
        let base=vita.ptr(descriptor+4*u32::from(group))?;
        ensure!(base!=0,"empty group {group}");
        let end=base+4*count as u32;
        ensure!(dirs.iter().map(|&(_,p)|p).chain([descriptor]).filter(|&p|p>base).min()==Some(end),
            "group {group} not bounded by next native directory");
        let mut entries=Vec::new();
        for i in 0..count{
            let p=vita.ptr(base+4*i as u32)?;
            if p==0{entries.push(json!(null));continue}
            let b=vita.at(p)?;
            if group==18 {
                let len=b.windows(2).position(|v|v==[255,2]).context("missing action end")?+2;
                let raw=&b[..len];
                let point=match raw {
                    [6,2,slot @ (1|7),index,5,group,action,0,255,2] =>
                        Some(json!({"mode":2,"slot":slot,"index":index,"next":[group,action]})),
                    _=>None,
                };
                let (steps,blocked)=match source.action_script(descriptor,i as u8){
                    _ if point.is_some()=>(vec![],Some("resolve stage target before action via point.py".to_owned())),
                    Ok(seq)=>(seq.iter().map(|s|format!("{s:?}")).collect::<Vec<_>>(),None),
                    Err(err)=>(vec![],Some(format!("{err:#}")))
                };
                let hex=raw.iter().map(|v|format!("{v:02x}")).collect::<String>();
                routes.push(json!({"macro":i,"address":p,"encoded_length":len,"source_steps":[{"raw":&hex[..hex.len()-4]}],
                    "steps":steps,"blocked":blocked,"point_control":point}));
            }
            entries.push(json!(p));
        }
        tables.push(json!({"group":group,"address":base,"entries":entries}));
    }
    Ok(json!({"species":species,"map":map,"descriptor":descriptor,"dispatch":proof,
        "directories":dirs,"tables":tables,"macro_routes":routes,"distances":source.distances(4)?}))
}
pub fn detached_tune(emd:&[u8],elf:&[u8],species:u8,rank:usize,banks:[u8;2],cut:Option<u8>,used:u8)->Result<Vec<u8>>{
    ensure!(cut.is_none_or(|p|p<8),"cut part");
    combat::detached(emd,&Vita::new(elf)?,species,rank,banks,cut,used)
}
