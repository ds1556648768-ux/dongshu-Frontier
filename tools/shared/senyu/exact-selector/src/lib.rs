//! Optional exact-distance adaptation for the team EMC selector.
//! This is a data adapter, not a behavior engine or a registration entry point.
use anyhow::{Context, Result, ensure};
use mhfz_monster_port::behavior::{Band, Control, Script, Source, emc_selector};

/// A paired artifact: use the commands only with this species' tuned DTT.
/// Call in the live-target branch of the native target-acquisition state.
pub struct TunedSelector {
    pub dtt: Vec<u8>,
    pub guarded_commands: Vec<u8>,
    /// The unchanged emitted slot order. No missing leaf can be stubbed.
    pub source_macro_slots: Vec<u8>,
}

/// Decode an unmodified FZ EMD 83 selector with the team parser.
pub fn from_source(
    source: &Source<'_>,
    emd_slot: u16,
    built_dtt: &[u8],
    target_slot: u8,
) -> Result<TunedSelector> {
    let limits: [f32; 4] = source.distances(4)?.try_into()
        .map_err(|_| anyhow::anyhow!("FZ source does not supply four thresholds"))?;
    let mut selector = source.emd_script(emd_slot)?;
    let bands = selector.bands()?;
    selector.controls(&[Control::Return(1)])?;
    compile(&limits, &bands, built_dtt, target_slot)
}

pub fn decode(raw: &[u8]) -> Result<Vec<Band>> {
    let mut s = Script(raw);
    let bands = s.bands()?;
    s.controls(&[Control::Return(1)])?;
    Ok(bands)
}

/// Pair a profile-0 distance block (GU 0x77, XYZ) with a port-converter DTT.
/// The conversion retains <= boundaries (FZ 816ABBE2 and GU 8E144 mode 21);
/// this does not establish parity for an unbound target or noncanonical origins.
pub fn compile(
    limits: &[f32; 4],
    bands: &[Band],
    built_dtt: &[u8],
    target_slot: u8,
) -> Result<TunedSelector> {
    ensure!(bands.len() == 5 && target_slot == 0, "requires five FZ distance bands and primary GU target slot");
    ensure!(limits.iter().all(|x| x.is_finite() && *x > 0.)
        && limits.windows(2).all(|r| r[0] < r[1]), "invalid FZ thresholds");
    let table: Vec<u8> = limits.iter().flat_map(|x| x.to_le_bytes()).collect();
    // GU 57740 reads the team DTT header, fixed HP and part table; optional
    // break channels, two tune banks and perception precede the profile table.
    ensure!(built_dtt.starts_with(b"DTT\0") && built_dtt.len() >= 56
        && built_dtt[4..8] == 20160620_u32.to_le_bytes(), "wrong DTT ABI");
    ensure!(built_dtt[9] == 1 && built_dtt[10] == 0 && built_dtt[11] == 0
        && built_dtt[18..21] == [0, 0, 0],
        "requires unmodified team DTT with no distance offset or custom profile");
    let profile_at = 56 + 4 + 80 + usize::from(built_dtt[8]) + 80 + 80 + 32;
    ensure!(built_dtt.get(profile_at..profile_at + 16) == Some(table.as_slice()),
        "team DTT does not carry the identical original thresholds at the expected boundary");
    let mut dtt = Vec::with_capacity(built_dtt.len() + 16);
    dtt.extend_from_slice(&built_dtt[..profile_at]);
    dtt.extend_from_slice(&table);
    dtt.extend_from_slice(&built_dtt[profile_at..]);
    dtt[10] = 1; // initializes rEnemyDtTune+124; offset count stays zero.

    let (guarded_commands,source_macro_slots)=commands(bands,target_slot)?;
    Ok(TunedSelector { dtt, guarded_commands, source_macro_slots })
}

/// Inspect the guarded weighted program without manufacturing a missing species DTT.
pub fn commands(bands:&[Band],target_slot:u8)->Result<(Vec<u8>,Vec<u8>)>{
    ensure!(bands.len()==5 && target_slot==0,"requires five bands and primary target");
    // Sentinel thresholds only let the team encoder produce the weighted
    // bodies; none of their 0x16 operands survive. Follow instruction widths
    // so equal bytes in RNG operands/macro IDs cannot be mistaken for opcodes.
    let (old, source_macro_slots) = emc_selector(&[100., 200., 300., 400.], bands)?;
    let mut c = Cursor(&old);
    c.expect(&[0x16, 0, 0])?;
    let mut guarded_commands = vec![0x11, 0, target_slot, 0x77, 0, target_slot, 0];
    for i in 0..5u8 {
        if i < 4 {
            c.expect(&[0x16, 1, i + 1])?;
            guarded_commands.extend([0x77, 1, i]);
        } else {
            c.expect(&[0x16, 2])?;
            guarded_commands.extend([0x77, 2]);
        }
        let start = c.0;
        consume_weighted(&mut c, 0)?;
        guarded_commands.extend_from_slice(&start[..start.len() - c.0.len()]);
    }
    c.expect(&[0x16, 255])?;
    ensure!(c.0.is_empty(), "unexpected suffix from team selector encoder");
    guarded_commands.extend([0x77, 255, 0x11, 255]);
    Ok((guarded_commands,source_macro_slots))
}

struct Cursor<'a>(&'a [u8]);
impl Cursor<'_> {
    fn expect(&mut self, bytes: &[u8]) -> Result<()> {
        self.0 = self.0.strip_prefix(bytes).context("unexpected team selector instruction")?;
        Ok(())
    }
    fn byte(&mut self) -> Result<u8> {
        let (v, rest) = self.0.split_first().context("short team selector instruction")?;
        self.0 = rest;
        Ok(*v)
    }
}
// Bounds only the already-encoded team grammar; never implements selection.
fn consume_weighted(c: &mut Cursor<'_>, depth: u8) -> Result<()> {
    ensure!(depth <= 4, "unsupported team RNG nesting");
    match c.byte()? {
        0x14 => { c.byte()?; Ok(()) }
        0x02 => {
            c.expect(&[0])?;
            while c.0.starts_with(&[0x02, 1]) {
                c.expect(&[0x02, 1])?;
                c.byte()?;
                consume_weighted(c, depth + 1)?;
            }
            c.expect(&[0x02, 255])
        }
        _ => anyhow::bail!("unknown control in team-weighted selector"),
    }
}
