// Host-side extension of the team's Script, Traces and Program codecs.
use std::path::Path;
use std::fmt::Write;
fn lower(mut s:Script<'_>, seq:&BTreeMap<Action,Vec<u8>>, valid:u8,
         query:&BTreeMap<u8,u8>, target:u8)->Result<Vec<u8>> {
    let guard=s.0.starts_with(&[0x42,0]);
    let mut code=if guard {vec![0x6f,0,valid,0x6f,1,1]} else {vec![]};
    let mut stack=vec![];
    while !s.0.is_empty() {
        match s.0[0] {
            5=>{let key=s.action()?;code.extend(seq.get(&key).with_context(||format!("missing binding {key:?}"))?);}
            0x42=>{
                s.take()?;
                match s.take()? {
                    0=>{
                        let angle=s.take()?;
                        let id=*query.get(&angle).with_context(||format!("unallocated yaw query {angle}"))?;
                        // Distinct results: 1 turn, 2 skip, 0 invalid target.
                        code.extend([0x6f,0,id,0x6f,1,1]);
                        stack.push((0x42,false));
                    }
                    1 if stack.last()==Some(&(0x42,false))=>{
                        stack.last_mut().unwrap().1=true;
                        code.extend([0x6f,1,2]);
                    }
                    2 if stack.last().is_some_and(|v|v.0==0x42)=>{
                        stack.pop(); code.extend([0x6f,255]);
                    }
                    _=>bail!("bad yaw block"),
                }
            }
            0x20=>{
                s.take()?;
                match s.take()? {
                    0=>{
                        s.expect(&[1,0x20,1])?;
                        let upper=s.take()?;
                        code.extend([0x6f,0,valid,0x6f,1,1,0x6c,0,target,0,upper]);
                        stack.push((0x20,false));
                    }
                    2 if stack.last()==Some(&(0x20,false))=>{
                        stack.last_mut().unwrap().1=true;
                        code.extend([0x6c,2]);
                    }
                    3 if stack.pop()==Some((0x20,true))=>code.extend([0x6c,255,0x6f,255]),
                    _=>bail!("unsupported sector block")
                }
            }
            255=>{
                s.expect(&[255,2])?;
                ensure!(stack.is_empty() && s.0.is_empty() && !code.is_empty(),"bad leaf end");
                if guard{code.extend([0x6f,255]);}
                code.push(255);
                return Ok(code)
            }
            op=>bail!("unmapped control {op:#04x}"),
        }
    }
    bail!("unterminated macro")
}

fn nums<T:std::str::FromStr>(s:&str)->Result<Vec<T>>{
    s.split_whitespace().map(|v|v.parse().ok().context("invalid number")).collect()
}
pub fn compile(dir:&Path)->Result<()> {
    let file=|name:&str|fs::read_to_string(dir.join(name));
    let slots=nums::<u16>(&file("tables")?)?;
    let limits=nums::<f32>(&file("limits")?)?;
    let mut config=nums::<u8>(&file("queries")?)?.into_iter();
    let valid=config.next().context("validity query")?;
    let target=config.next().context("target")?;
    let mut query=BTreeMap::new();
    while let Some(angle)=config.next(){
        let id=config.next().context("query")?;
        ensure!(id!=valid&&!query.values().any(|v|*v==id),"query collision");
        query.insert(angle,id);
    }
    let mut requests=vec![];
    let raw=file("traces")?;
    for ln in raw.lines(){
        let (g,s)=ln.split_whitespace().next().context("action")?.split_once(':').context("id")?;
        requests.push(TraceRequest{action:(g.parse()?,s.parse()?),both_sides:false,retain_source:true,completion:Completion::End});
    }
    let traces=Traces::parse(&requests,&raw)?;
    let mut seq=traces.sequences;
    let mut report=String::new();
    for (i,b) in traces.motions.iter().enumerate(){
        let (g,s)=b.source.context("source action")?;
        writeln!(report,"binding {} {g} {s} {} {} {} {} {}",action_slot(i)?,b.motion.0,b.motion.1,b.motion.2,b.motion.3,b.handoff)?;
    }
    for ln in file("handlers")?.lines(){
        let v=nums::<u8>(ln)?;
        ensure!(v.len()==3&&usize::from(v[2])>=usize::from(FIRST_SLOT)+traces.motions.len(),"handler collision");
        ensure!(!seq.values().any(|x|x.contains(&v[2])),"duplicate slot");
        ensure!(seq.insert((v[0],v[1]),vec![0,ACTION_GROUP,v[2]]).is_none(),"duplicate action");
        writeln!(report,"handler {} {} {}",v[2],v[0],v[1])?;
    }
    let mut leaves=BTreeMap::new();
    for ln in file("macros")?.lines(){
        let (id,bytes)=ln.split_once(' ').context("leaf")?;
        let id=id.parse::<u8>()?;
        let bytes=nums::<u8>(bytes)?;
        match lower(Script(&bytes),&seq,valid,&query,target){
            Ok(code)=>{
                fs::write(dir.join(format!("leaf-{id}.bin")),&code)?;
                leaves.insert(id,code);
                writeln!(report,"leaf {id}")?;
            }
            Err(e)=>writeln!(report,"blocked {id} {e}")?,
        }
    }
    let emd=fs::read(file("source.path")?.trim())?;
    let word=|base:usize|->Result<usize>{
        Ok(u32::from_le_bytes(emd.get(base..base+4).context("short EMD")?.try_into()?) as usize)
    };
    let table=word(36)?;
    let mut program=Program::default();
    let mut state_ids=BTreeMap::new();
    let mut macro_ids=BTreeMap::new();
    for slot in slots {
        let addr=word(table+4*usize::from(slot))?;
        ensure!(addr>0,"empty source table");
        let mut s=Script(emd.get(addr..).context("EMD offset")?);
        let direct=s.0.starts_with(&[0x83,0]);
        let (count,callback)=if direct{(1,0)}else{
            s.expect(&[0x79,0])?;
            (s.take()?,s.take()?)
        };
        for _ in 0..count {
            let key=if direct{0}else{s.expect(&[0x79,1])?;s.take()?};
            let bands=s.bands()?;
            let exact=direct || dir.join("dtt.input").exists() || limits.iter().any(|v|v%100.!=0.);
            let mut paired=true;
            let (mut body,order)=if exact{
                let distances:[f32;4]=limits.as_slice().try_into().context("four distances required")?;
                ensure!(distances.iter().all(|x| x.is_finite() && *x>0.) && distances.windows(2).all(|v|v[0]<v[1]),"distances");
                if dir.join("dtt.input").exists(){
                    let t=senyu_exact_selector::compile(&distances,&bands,&fs::read(dir.join("dtt.input"))?,target)?;
                    fs::write(dir.join("paired.dtt"),t.dtt)?;
                    (t.guarded_commands,t.source_macro_slots)
                }else{
                    paired=false;
                    writeln!(report,"needs_dtt {slot} {key}")?;
                    senyu_exact_selector::commands(&bands,target)?
                }
            }else{emc_selector(&limits,&bands)?};
            let name=format!("{slot}-{key}");
            fs::write(dir.join(format!("{name}.tickets")),bands.concat())?;
            fs::write(dir.join(format!("{name}.selector")),&body)?;
            fs::write(dir.join(format!("{name}.order")),&order)?;
            let missing:Vec<_>=order.iter().filter(|id|!leaves.contains_key(*id)).collect();
            if !missing.is_empty() || !paired{
                writeln!(report,"pending {slot} {key} {callback} {missing:?}")?;
                continue;
            }
            // Relocate call operands only at instruction boundaries.
            let mut i=0;
            while i<body.len(){
                i+=match body[i] {
                    0x14=>{
                        let id=order[body[i+1] as usize];
                        let n=u8::try_from(program.macros.len())?;
                        body[i+1]=*macro_ids.entry(id).or_insert_with(||{
                            program.macros.push(leaves[&id].clone());n
                        });
                        2
                    }
                    0x11 if body[i+1]==0=>3,
                    0x77 if body[i+1]==0=>4,
                    0x77 if body[i+1]==1=>3,
                    0x11|0x77=>2,
                    0x16 if body[i+1]==0||body[i+1]==1=>3,
                    0x02 if body[i+1]==1=>3,
                    0x16|0x02=>2,
                    _=>bail!("unknown selector instruction")
                };
            }
            body.push(255);
            let n=u8::try_from(program.states.len())?;
            let id=*state_ids.entry(body.clone()).or_insert_with(||{program.states.push(body);n});
            writeln!(report,"state {slot} {key} {callback} {id}")?;
        }
        if direct{s.expect(&[255,1])?}else{s.expect(&[0x79,3,255,1])?}
    }
    if !program.states.is_empty(){fs::write(dir.join("complete.emc"),program.encode()?)?;}
    fs::write(dir.join("bindings.txt"),report)?;
    Ok(())
}
