//! Film grain: noise that is new on every frame, smoothed to the size of a grain.
//!
//! It depends on the pixel's place in the frame, not on the picture, so tiles join up and no extra
//! input is needed.

use crate::rng::{bits, frame, key};
use crate::{Rect, Settings, par};

/// How far full strength moves a mid grey, as a standard deviation.
const FULL: f32 = 0.2;
/// The blur that one pixel amounts to: noise smoothed less than this is a new value on each pixel.
const PIXEL: f32 = 0.282;

/// The grain over one part of a frame.
pub struct Grain {
    /// Noise smoothed sideways, for the rows of the part and `reach` more above and below.
    /// The fourth number is unused; four are quicker to work with than three.
    rows: Vec<[f32; 4]>,
    width: usize,
    weights: Vec<f32>,
    strength: f32,
}

/// The blur for grains of `size` pixels in a picture `scale` times the full size, and how much weaker
/// they look there. Making a picture smaller averages its grain, which makes it finer and fainter.
fn blur(size: f32, scale: f32) -> (f32, f32) {
    let full = (size / 3.0).max(PIXEL);
    // A pixel here is this many across in the full-size picture.
    let block = 1.0 / scale;
    let wide = (full * full + (block * block - 1.0).max(0.0) / 12.0).sqrt();
    (wide * scale, full / wide)
}

/// Blur weights from `-reach` to `reach` that keep the noise's strength.
fn weights(sigma: f32) -> Vec<f32> {
    let reach = (3.0 * sigma).ceil() as i32;
    let mut w: Vec<f32> = (-reach..=reach).map(|i| (-0.5 * (i as f32 / sigma).powi(2)).exp()).collect();
    let power = w.iter().map(|v| v * v).sum::<f32>().sqrt();
    w.iter_mut().for_each(|v| *v /= power);
    w
}

impl Grain {
    /// The grain on frame `f` for the pixels of `part`, or `None` if there is none to draw.
    pub fn new(s: &Settings, part: Rect, whole: Rect, f: i64) -> Option<Self> {
        let g = &s.grain;
        let strength = g.strength * s.amount;
        if !g.on || strength <= 0.0 {
            return None;
        }
        let (sigma, fainter) = blur(g.size, s.scale);
        let weights = weights(sigma);
        let reach = (weights.len() / 2) as i32;
        // Shared by the three colours, and each colour's own; together as strong as either alone.
        let own = g.colour.clamp(0.0, 1.0);
        let level = 12f32.sqrt() / (own * own + (1.0 - own) * (1.0 - own)).sqrt();
        let (own, shared) = (own * level, (1.0 - own) * level);

        let (x0, y0) = (part.x - whole.x - reach, part.y - whole.y - reach);
        let k = key(&[u64::from(s.seed), 30, frame(f)]);
        let mut rows = vec![[0.0f32; 4]; part.w * (part.h + 2 * reach as usize)];
        par::rows(&mut rows, part.w, s.threads, |row, line| {
            let k = key(&[k, frame(i64::from(y0) + row as i64)]);
            let noise: Vec<[f32; 4]> = (0..part.w + 2 * reach as usize)
                .map(|i| {
                    let b = bits(k, i64::from(x0) + i as i64);
                    // Four even numbers from -0.5 to 0.5.
                    let n = |shift: u32| (f32::from((b >> shift) as u16) + 0.5) / 65536.0 - 0.5;
                    let all = shared * n(48);
                    [all + own * n(0), all + own * n(16), all + own * n(32), 0.0]
                })
                .collect();
            for (i, out) in line.iter_mut().enumerate() {
                *out = weighted(&weights, noise[i..].iter());
            }
        });
        Some(Self { rows, width: part.w, weights, strength: FULL * strength * fainter })
    }

    /// Put the grain on a row of `part`, `row` rows from its top.
    pub fn apply(&self, row: usize, line: &mut [[f32; 4]]) {
        for (i, px) in line.iter_mut().enumerate() {
            let a = px[3];
            if a <= 0.0 {
                continue;
            }
            // Strongest in the mid greys. Black and white film is solid or clear, so has none.
            let light = ((0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]) / a).clamp(0.0, 1.0);
            let level = self.strength * a * (4.0 * light * (1.0 - light)).sqrt();
            if level <= 0.0 {
                continue;
            }
            let n = weighted(&self.weights, self.rows[row * self.width + i..].iter().step_by(self.width));
            for c in 0..3 {
                // Grain doesn't make anything darker than black.
                px[c] = (px[c] + level * n[c]).max(px[c].min(0.0));
            }
        }
    }
}

fn weighted<'a>(weights: &[f32], values: impl Iterator<Item = &'a [f32; 4]>) -> [f32; 4] {
    let mut sum = [0.0f32; 4];
    for (w, v) in weights.iter().zip(values) {
        for c in 0..4 {
            sum[c] += w * v[c];
        }
    }
    sum
}
