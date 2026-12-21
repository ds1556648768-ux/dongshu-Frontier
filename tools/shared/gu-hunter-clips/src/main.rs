use anyhow::{Context, Result, ensure};
use mhfz_resource::motion::{Motion, MotionArchive};
use std::{collections::HashSet, env, fs, path::{Path, PathBuf}};

fn export(input: &Path, stage: &Path, selections: &[String]) -> Result<()> {
    let bytes = fs::read(input).context("read standalone MOT/AAN")?;
    let bank = MotionArchive::from_directory(&bytes).context("expected a readable standalone MOT/AAN directory")?;
    let mut manifest = String::from("action,group,slot,tracks,bytes,file\n");
    let mut ids = HashSet::new();
    for selection in selections {
        let fields: Vec<_> = selection.split(':').map(str::parse::<usize>).collect::<Result<_,_>>()?;
        let &[id, group, slot] = fields.as_slice() else { anyhow::bail!("expected ACTION:GROUP:SLOT") };
        ensure!(ids.insert(id), "duplicate action {id}");
        let clip = bank.motion(group, slot).with_context(|| selection.clone())?
            .with_context(|| format!("empty slot {selection}"))?;
        let raw = bytes.get(clip.offset..clip.offset + clip.header.byte_size as usize)
            .context("invalid clip length")?;
        let name = format!("{id}_g{group}_s{slot}.mot");
        let file = stage.join(&name);
        fs::write(&file, raw)?;
        let check = fs::read(&file)?;
        ensure!(check == raw && Motion::parse(&check)?.tracks.len() == clip.tracks.len(),
            "readback mismatch for {selection}");
        manifest.push_str(&format!("{id},{group},{slot},{},{},{name}\n",clip.tracks.len(),raw.len()));
    }
    fs::write(stage.join("clips.csv"), &manifest)?;
    fs::write(stage.join("source.txt"), input.canonicalize()?.to_string_lossy().as_bytes())?;
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    ensure!(args.len() >= 3, "usage: gu-hunter-clips BANK.mot NEW_DIRECTORY ACTION:GROUP:SLOT [...]");
    let input = Path::new(&args[0]);
    let suffix = input.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
    ensure!(matches!(suffix.as_str(),"mot"|"aan"), "expected a standalone .mot or .aan bank");
    let output = PathBuf::from(&args[1]);
    ensure!(!output.try_exists()?, "choose a new output directory");
    let parent = output.parent().context("invalid directory")?;
    fs::create_dir_all(parent)?;
    let stage = parent.join(format!(".hunter-clips-{}", std::process::id()));
    fs::create_dir(&stage)?;
    let result = export(input, &stage, &args[2..]).and_then(|_| {
        fs::rename(&stage, &output).context("publish output")
    });
    if result.is_err() {
        fs::remove_dir_all(&stage)?;
    }
    result?;
    print!("{}", fs::read_to_string(output.join("clips.csv"))?);
    Ok(())
}
