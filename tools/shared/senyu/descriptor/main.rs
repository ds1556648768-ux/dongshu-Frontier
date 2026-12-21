use anyhow::{Result,Context};
fn main()->Result<()> {
    let mut args=std::env::args().skip(1);
    let mut arg=||args.next().context("expected ELF EMD species map table:count ...");
    let elf=arg()?;let emd=arg()?;let sid=arg()?.parse()?;let map=arg()?.parse()?;
    let mut groups=Vec::new();
    for entry in args{
        let (group,count)=entry.split_once(':').context("table:count")?;
        groups.push((group.parse()?,count.parse()?));
    }
    println!("{}",senyu_monster_port::inspect(elf.as_ref(),emd.as_ref(),sid,map,&groups)?);
    Ok(())
}