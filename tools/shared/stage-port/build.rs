use std::{env,fs,path::PathBuf};

fn main() {
    let team = "../../mhgu-mods/tools/mhfz-stage-port/src/main.rs";
    let tower = "../../elzelion/extreme-R32/stage-converter/src/main.rs";
    for path in [team,tower] {
        println!("cargo:rerun-if-changed={path}");
    }
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    // These binaries have no public library target. Keep private helpers in
    // one build-local module without rewriting either upstream checkout.
    let src=fs::read_to_string(team).unwrap();
    let start=src.find("use anyhow").unwrap();
    let end=src.find("fn main() -> Result<()>").expect("team converter entry");
    let mut shared=src[start..end].to_owned();
    let src=fs::read_to_string(tower).unwrap();
    for name in ["raw_collision","material_sources"] {
        let start=src.find(&format!("fn {name}(")).expect("tower helper");
        let body=&src[start..];
        let end=body.find("\n    }").expect("tower function end")+6;
        shared.push_str(&body[..end]);
        shared.push('\n');
    }
    fs::write(out.join("shared.rs"),shared).unwrap();
}
