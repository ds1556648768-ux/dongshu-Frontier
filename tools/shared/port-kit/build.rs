use std::{fs,env,path::PathBuf};
fn part<'a>(src:&'a str, from:&str, to:&str)->&'a str{
    let start=src.find(from).expect(from);
    &src[start..start+src[start..].find(to).expect(to)]
}
fn main(){
    let out=PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let read=|file:&str|{
        let path=format!("../../mhgu-mods/tools/{file}");
        println!("cargo:rerun-if-changed={path}");
        fs::read_to_string(path).unwrap().replace("\r\n","\n")
    };
    let s=read("mhfz-stage-port/src/main.rs");
    let map=[part(&s,"#[derive(Clone, Copy, Debug)]\nstruct PixelBounds","impl PixelBounds"),
             part(&s,"fn sample_premultiplied_rgba_cropped","/// Paint a 1px")].concat();
    fs::write(out.join("map.rs"),map).unwrap();
    let b=read("mhfz-monster-port/src/behavior.rs");
    let t=read("mhfz-monster-port/src/behavior/trace.rs");
    let code=[part(&b,"pub const ACTION_GROUP","pub struct Rage"),
        part(&b,"#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Step","    fn steps("),"}\n",
        part(&b,"#[derive(Default)]\npub struct Program","impl Program"),
        "impl Program {\n",part(&b,"    pub(super) fn encode","#[cfg(test)]"),
        part(&t,"#[derive(Clone, Copy, Debug, PartialEq, Eq)]\npub enum Completion","impl Source"),
        part(&t,"fn parse_steps","#[cfg(test)]")].concat();
    fs::write(out.join("behavior.rs"),code).unwrap();
}
