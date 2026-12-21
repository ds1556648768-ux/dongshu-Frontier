use std::{env,fs,path::PathBuf};
fn main(){
    let root=PathBuf::from("../../../mhgu-mods/tools/mhfz-monster-port/src").canonicalize().unwrap();
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed={}",root.display());
    // Preserve team module sources and relative include paths. The private
    // behavior and tune modules need a generated copy in Cargo's temporary directory.
    let mut lib=fs::read_to_string(root.join("lib.rs")).unwrap().replacen("//!","//",1);
    for name in ["appearance","bindings","carve","combat","effects","motion","sound","tail","vita"]{
        let mut path=root.join(format!("{name}.rs"));
        if name=="combat"{
            let mut combat=fs::read_to_string(&path).unwrap();
            combat.push_str(r#"
pub fn detached(emd:&[u8],vita:&Vita<'_>,species:u8,rank:usize,banks:[u8;2],cut:Option<u8>,used:u8)->Result<Vec<u8>>{
    tune_data(emd,&Parameters{rank,base_hp:None},banks,species,vita,cut,used,&CommonParameters::read(emd,species)?)
}
"#);
            path=out.join("combat.rs");
            fs::write(&path,combat).unwrap();
        }
        let key=format!("mod {name};");
        let decl=if name=="appearance"{format!("pub {key}")}else{key};
        lib=lib.replace(&decl,&format!("#[path={path:?}] {decl}"));
    }
    assert_eq!(lib.matches("error <= 1. / 1024.,").count(),1);
    lib=lib.replace("error <= 1. / 1024.,","error <= crate::skin_error_limit(),");
    let generated=out.join("behavior.rs");
    lib=lib.replace("pub mod behavior;",&format!("#[path={generated:?}] pub mod behavior;"));
    let mut src=fs::read_to_string(root.join("behavior.rs")).unwrap().replace("\r\n","\n");
    let trace=root.join("behavior/trace.rs");
    src=src.replace("mod trace;",&format!("#[path={trace:?}] mod trace;"));
    let old="        ensure!(\n            self.species <= 0x83,\n            \"species requires a native AI descriptor provider\"\n        );";
    assert_eq!(src.matches(old).count(),1,"review upstream descriptor changes");
    src=src.replace(old,"        if self.species > 0x83 {return Ok(crate::native::resolve(self.vita,self.species)?.descriptor)}");
    fs::write(generated,src).unwrap();
    fs::write(out.join("team.rs"),lib).unwrap();
    probe(&root,&out);
}
fn probe(team:&std::path::Path,out:&std::path::Path){
    let source=team.join("../../mhfz-resource/src");
    let generated=out.join("inspect_fx.rs");
    let fx=source.join("effects");
    println!("cargo:rerun-if-changed={}",source.display());
    let header=fs::read_to_string(source.join("effects.rs")).unwrap()

        .replace("pub mod native;",&format!("#[path={:?}] pub mod native;",out.join("inspect_fx/native.rs")))
        .replace("pub mod sheet;",&format!("#[path={:?}] pub mod sheet;",fx.join("sheet.rs")));
    fs::write(&generated,header).unwrap();
    let mut code=fs::read_to_string(fx.join("native.rs")).unwrap().replace("\r\n","\n");
    fn patch(code:&mut String,key:&str,replacement:&str){
        assert_eq!(code.matches(key).count(),1,"upstream probe point changed: {key}");
        *code=code.replace(key,replacement);
    }
    for m in ["wide","tracks"]{
        patch(&mut code,&format!("mod {m};"),&format!("#[path={:?}] mod {m};",fx.join(format!("native/{m}.rs"))));
    }
    // Widen the diagnostic compiler's particle clock before sampling. Keep
    // legacy-only inputs narrow, and reject overflow at narrow helper APIs.
    patch(&mut code, "life: u16, looping: bool", "life: u32, looping: bool");
    patch(&mut code, "pub life: u16,\n    pub count:", "pub life: u32,\n    pub count:");
    patch(&mut code,"            life,\n            count: 1,", "            life: life.into(),\n            count: 1,");
    patch(&mut code, "time_scale).ceil() as u16).max(1)", "time_scale).ceil() as u32).max(1)");
    patch(&mut code,"f32::from(life) / *period","life as f32 / *period");
    patch(&mut code,"delay + u32::from(layer.life)","delay.checked_add(layer.life).context(\"particle duration overflow\")?");
    patch(&mut code,"                            life,\n                            base_scale,", "                            life.try_into()?,\n                            base_scale,");
    patch(&mut code,".then(|| Sheet::new(self.count, mesh, life, &color, uv_speed));",
        ".then(|| u16::try_from(life).map(|n|Sheet::new(self.count, mesh, n, &color, uv_speed))).transpose()?;");
    patch(&mut code,"word(keys.next_back()?, 12) as f32 * time_scale) as u16","word(keys.next_back()?, 12) as f32 * time_scale) as u32");
    let tracks=fx.join("native/tracks.rs");
    let mut window=fs::read_to_string(&tracks).unwrap();
    patch(&mut window,"life: u16,","life: u32,");
    let dest=out.join("tracks.rs");
    fs::write(&dest,window).unwrap();
    patch(&mut code,&format!("#[path={tracks:?}] mod tracks;"),&format!("#[path={dest:?}] mod tracks;"));
    patch(&mut code,"fn vector_keys(\n","fn vector_keys(\n    component:&str,\n");
    patch(&mut code,"let rot = vector_keys(","let rot = vector_keys(\"rotation\",");
    patch(&mut code,"let sc = vector_keys(","let sc = vector_keys(\"scale\",");
    patch(&mut code,"let direction = vector_keys(","let direction = vector_keys(\"travel_direction\",");
    patch(&mut code,"    ensure!(\n        !keys.is_empty() && keys.len() < 256,",r#"
    crate::log(serde_json::json!({"stage":"vector_check","component":component,
        "count":keys.len(),"keys":keys,"random":random,"repeat":repeat,"proportional":proportional,
        "status":match keys.len(){0=>"empty",1..=255=>"in_range",_=>"overflow"}}));
    ensure!(
        !keys.is_empty() && keys.len() < 256,"#);
    patch(&mut code,"                    let layer = Layer {",r#"
                    crate::log(serde_json::json!({"stage":"source","selector":selector,
                        "row_offset":row.as_ptr() as usize-data.as_ptr() as usize,
                        "def_offset":def.as_ptr() as usize-data.as_ptr() as usize,
                        "emitter":crate::hex(row),"definition":crate::hex(def),
                        "bank":bank,"source_bank":source_bank,"wide":wide,"delay":delay,
                        "source_life":source_life,"scaled_life_before_u16":f32::from(source_life)*time_scale,"scale_period":scale_period,"movement_period":movement_period,"rate":rate,"time_scale":time_scale,"life":life,
                        "rotation_id":rotation_id,"scale_id":scale_id,"movement_id":movement_id}));
                    let layer = Layer {"#);
    patch(&mut code,"    fn layer(&mut self, mut layer: Layer, sheet: Option<Sheet>) -> Result<()> {",r#"
    fn layer(&mut self, layer:Layer, sheet:Option<Sheet>)->Result<()> {
        let index=self.count;
        crate::log(serde_json::json!({"stage":"layer","index":index,"mesh":layer.mesh,
            "delay":layer.delay,"life":layer.life,"fps":layer.frames_per_second,
            "repeat_movement":layer.repeat_movement,"pulse":layer.pulse,"movement":layer.movement,
            "rotation":layer.rotation,"scale":layer.scale,"uv":layer.uv_keys,"color":layer.color,
            "camera_depth":layer.camera_depth,"window":layer.window}));
        let result=self.original_layer(layer,sheet);
        crate::log(serde_json::json!({"stage":"result","index":index,
            "error":result.as_ref().err().map(|e|format!("{e:#}"))}));
        result
    }
    fn original_layer(&mut self, mut layer: Layer, sheet: Option<Sheet>) -> Result<()> {"#);
    patch(&mut code,"            let direction = vector_keys(",r#"
            crate::log(serde_json::json!({"stage":"travel","speeds":speeds,"repeat":repeat}));
            let direction = vector_keys("#);
    // Record the result of each checked layer in memory. Keep every error
    // and reject the selector after all independently authored layers.
    patch(&mut code,"        let tables = BankTables::parse(data)?;",
        "        let mut failures=Vec::new();\n        let tables = BankTables::parse(data)?;");
    for call in ["self.layer(layer, sheet)?;","self.layer(layer, None)?;"]{
        let window=&code[code.find("let mut failures=Vec::new();").unwrap()..code.find("    /// Encode one callback-drawn model").unwrap()];
        assert_eq!(window.matches(call).count(),1);
        let at=code.find("let mut failures=Vec::new();").unwrap()+window.find(call).unwrap();
        let check=&call[..call.len()-2];
        code.replace_range(at..at+call.len(),&format!("if let Err(e)={check}{{failures.push(format!(\"{{e:#}}\"));}}"));
    }
    patch(&mut code,"            self.route(first);\n        }\n        Ok(())\n    }\n\n    /// Encode one callback-drawn model",
        "            self.route(first);\n        }\n        ensure!(failures.is_empty(),\"{} layer errors: {failures:?}\",failures.len());\n        Ok(())\n    }\n\n    /// Encode one callback-drawn model");
    code.push_str(r#"
pub fn source_records(data:&[u8],sel:u16)->Result<serde_json::Value>{
    let t=BankTables::parse(data)?;
    let mut rows=vec![];
    for (i,row) in t.emitters.iter().enumerate(){
        if half(row,80)?!=sel{continue}
        let wide=word(row,84)&1!=0;
        let definition=half(row,76)?;
        let defs=t.definitions(wide).into_iter().filter(|r|half(r,4).ok()==Some(definition))
            .map(|r|crate::hex(r)).collect::<Vec<_>>();
        rows.push(serde_json::json!({"row":i,"raw":crate::hex(row),"definitions":defs,"wide":wide}));
    }
    let vectors=t.vectors.iter().enumerate().map(|(i,k)|serde_json::json!({
        "index":i,"id":k[18],"t":word(k,12),"xyz":vec(k,0),"raw":crate::hex(k)})).collect::<Vec<_>>();
    Ok(serde_json::json!({"rows":rows,"bank_vectors":vectors}))
}
"#);
    fs::create_dir_all(out.join("inspect_fx")).unwrap();
    println!("cargo:rerun-if-changed=held_native.rs");
    code.push_str(include_str!("held_native.rs"));
    fs::write(out.join("inspect_fx/native.rs"),code).unwrap();
    fs::write(out.join("probe_modules.rs"),format!("#[allow(dead_code)] #[path={generated:?}] mod effects;")).unwrap();
    let e=fs::read_to_string(team.join("effects.rs")).unwrap();
    fs::write(out.join("banks.rs"),&e[e.find("fn particle_banks(").unwrap()..e.find("// 81F4A230").unwrap()]).unwrap();
}