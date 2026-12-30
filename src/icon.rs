//! The program icon, drawn in code: a map pin with a camera lens in its head. `build.rs` includes this file to put the
//! same picture into the exe.

/// RGBA pixels of a `size`×`size` icon.
pub fn render(size: u32) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0f32; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let at = |p: u32, s: u32| (p as f32 + (s as f32 + 0.5) / SAMPLES as f32) / size as f32;
                    let [r, g, b, a] = sample(at(x, sx), at(y, sy));
                    for (total, part) in sum.iter_mut().zip([r * a, g * a, b * a, a]) {
                        *total += part;
                    }
                }
            }
            let alpha = sum[3];
            let channel = |v: f32| if alpha > 0.0 { (v / alpha).round() as u8 } else { 0 };
            out.extend([channel(sum[0]), channel(sum[1]), channel(sum[2])]);
            out.push((alpha / (SAMPLES * SAMPLES) as f32 * 255.0).round() as u8);
        }
    }
    out
}

/// Colour at a point of the unit square.
fn sample(x: f32, y: f32) -> [f32; 4] {
    if !in_box(x - 0.5, y - 0.5, 0.48, 0.48, 0.22) {
        return [0.0; 4];
    }
    const HEAD: f32 = 0.27;
    let (dx, dy) = (x - 0.5, y - 0.4);
    let far = dx.hypot(dy);
    // The sides of the tip touch the head, and meet at the bottom.
    let tip = 0.47;
    let sin = HEAD / tip;
    let cos = (1.0 - sin * sin).sqrt();
    let in_tip = dy > HEAD * sin && dx.abs() * cos + (dy - tip) * sin < 0.0;
    if far > HEAD && !in_tip {
        return [38.0, 41.0, 48.0, 1.0];
    }
    match far {
        // A gleam on the glass.
        f if f < 0.1 && (dx + 0.035).hypot(dy + 0.035) < 0.032 => [255.0, 244.0, 234.0, 1.0],
        f if f < 0.1 => [122.0, 58.0, 24.0, 1.0],
        f if f < 0.165 => [255.0, 244.0, 234.0, 1.0],
        _ => [255.0, 146.0, 76.0, 1.0],
    }
}

/// Whether a point is in a rounded box around the origin.
fn in_box(x: f32, y: f32, half_width: f32, half_height: f32, radius: f32) -> bool {
    let dx = (x.abs() - half_width + radius).max(0.0);
    let dy = (y.abs() - half_height + radius).max(0.0);
    x.abs() <= half_width && y.abs() <= half_height && dx.hypot(dy) <= radius
}
