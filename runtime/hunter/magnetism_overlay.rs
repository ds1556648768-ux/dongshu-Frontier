//! Equivalent peripheral camera geometry for the two original magnetic storm
//! layers (81E3832C and 81E3844C). Original meshes 122/123 are not bundled.
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use forge::{
    imgui::{self, DrawList},
    sys::imgui::ImVec2,
};

static VIEW: AtomicU32 = AtomicU32::new(0);

pub(super) fn step(frame: u16, marked: bool, in_field: bool) {
    if !marked {
        clear();
        return;
    }
    let strength = (VIEW.load(Relaxed) & 255) as u8;
    let next = if in_field {
        strength.saturating_add(20)
    } else if strength > 40 {
        strength - 20
    } else {
        0
    };
    VIEW.store((u32::from(frame) << 8) | u32::from(next), Relaxed);
}

pub(super) fn clear() {
    VIEW.store(0, Relaxed);
}

fn interpolate<const N: usize>(tick: u16, keys: &[(u16, [i32; N])]) -> [i32; N] {
    // Both extracted tables begin at zero and their caller reduces the phase.
    let index = keys.partition_point(|&(at, _)| at < tick).max(1);
    let (start, from) = keys[index - 1];
    let (end, to) = keys[index];
    core::array::from_fn(|axis| {
        from[axis] + (to[axis] - from[axis]) * i32::from(tick - start) / i32::from(end - start)
    })
}

fn rgba(rgb: [i32; 3], alpha: u32) -> u32 {
    (alpha << 24) | ((rgb[2] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[0] as u32
}

fn edge_wisps(draw: DrawList, size: ImVec2, scale: [i32; 3], phase: f32, color: u32) {
    let width = size.x;
    let height = size.y;
    let drift = (phase - 0.5) * 0.13 * height;
    let thickness = height * scale[2] as f32 * 0.00011;
    let bend = 0.0010 * width * scale[0] as f32;
    let sweep = 0.0013 * height * scale[1] as f32;
    for (x, sign, y) in [(0.0, 1.0, 0.17), (width, -1.0, 0.76)] {
        for band in 0..3 {
            let height = (y + band as f32 * 0.085) * size.y + drift * sign;
            let reach = bend * (1.0 - 0.19 * band as f32) * sign;
            draw.add_bezier_cubic(
                ImVec2::new(x, height - sweep),
                ImVec2::new(x + reach, height - sweep * 0.56),
                ImVec2::new(x + reach * 0.70, height + sweep * 0.30),
                ImVec2::new(x, height + sweep),
                color,
                thickness * (1.0 - 0.21 * band as f32),
                18,
            );
        }
    }
}

#[forge::imgui_free_render]
fn draw() {
    crate::hunter_clock::zenith_thunder_rescue::prompt();
    let frame = VIEW.load(Relaxed);
    let strength = frame & 255;
    if strength == 0 {
        return;
    }
    // The renderer consumes a copied snapshot. It does not access engine actors.
    let tick = ((frame >> 8) % 360) as u16;
    let black = interpolate(tick % 150, &[(0, [100, 100, 100]), (72, [130, 90, 130]), (150, [100, 100, 100])]);
    let scale = interpolate(tick, &[(0, [120, 70, 120]), (90, [110, 90, 110]), (180, [120, 70, 120]), (270, [110, 90, 110]), (360, [120, 70, 120])]);
    let color = interpolate(tick, &[(0, [0, 72, 72]), (120, [0, 0, 124]), (240, [48, 0, 0]), (360, [0, 72, 72])]);
    let size = imgui::get_io().DisplaySize;
    let draw = DrawList::background();
    let phase = if tick < 180 { tick } else { 360 - tick };
    let phase = f32::from(phase) / 180.0;
    edge_wisps(draw, size, black, phase, rgba([0, 0, 0], 94 * strength / 255));
    edge_wisps(draw, size, scale, 1.0 - phase, rgba(color, strength));
}
