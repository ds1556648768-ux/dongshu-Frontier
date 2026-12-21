use anyhow::{Context, Result, ensure};
use std::{env, fs};

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    ensure!(args.len() == 2 || args.len() == 3, "usage: readback <clear-emd> <script-slot> [team-dtt]");
    let emd = fs::read(&args[0])?;
    let slot: u16 = args[1].parse()?;
    let offset = |at| -> Result<usize> {
        let bytes: [u8; 4] = emd.get(at..at + 4).context("short EMD")?.try_into()?;
        Ok(u32::from_le_bytes(bytes) as usize)
    };
    let dir = offset(36)?;
    let entry = offset(dir + usize::from(slot) * 4)?;
    ensure!(dir != 0 && entry != 0 && entry < emd.len(), "unavailable EMD slot");
    let bands = senyu_exact_selector::decode(&emd[entry..])?;
    ensure!(bands.len() == 5, "expected five bands");
    println!("EMD {slot}: {} bands, 32 draws each", bands.len());
    if args.len() == 3 {
        let original = fs::read(&args[2])?;
        ensure!(original.len() >= 56, "short team DTT");
        let base = 332 + usize::from(original[8]);
        let mut limits = [0.0_f32; 4];
        for (i, n) in limits.iter_mut().enumerate() {
            *n = f32::from_le_bytes(original.get(base + i * 4..base + 4 + i * 4).context("short original thresholds")?.try_into()?);
        }
        let made = senyu_exact_selector::compile(&limits, &bands, &original, 0)?;
        let (_, expected_order) =
            mhfz_monster_port::behavior::emc_selector(&[100., 200., 300., 400.], &bands)?;
        assert_eq!(made.source_macro_slots, expected_order);
        assert_eq!(made.dtt.len(), original.len() + 16);
        assert_eq!(&made.dtt[base..base + 16], &original[base..base + 16]);
        assert_eq!(&made.dtt[base + 16..], &original[base..]);
        println!("profile 0: {limits:?}; commands={} bytes; used macros={:?}; DTT:{}→{} bytes; no registration",
            made.guarded_commands.len(), made.source_macro_slots, original.len(), made.dtt.len());
    }
    Ok(())
}
