//! Light that spreads from the bright parts of the picture inside the film, often reddish.

use crate::{Image, Rect, Settings, par};

/// Blur cells on each side of a point that count towards its glow.
const REACH: i32 = 9;
/// The blur, in cells. `REACH` is three times this.
const SIGMA: f32 = 3.0;
/// Brighter light than this spreads no further glow, so one hot pixel can't flood the picture.
const MOST: f32 = 4.0;

/// A wide, faint glow and a tight halo, which is what shows around small lights: the size of each
/// compared with the setting, and its share of the light.
const PARTS: [(f32, f32); 2] = [(1.0, 0.7), (0.3, 0.7)];

/// The width of a cell in pixels, for a part of `size`. Cells are counted from the frame's corner, so every tile has the same ones.
fn cell(s: &Settings, size: f32) -> i32 {
    (s.glow.size * size * s.scale / SIGMA).round().clamp(1.0, 1024.0) as i32
}

fn strength(s: &Settings) -> f32 {
    if s.glow.on { (s.glow.strength * s.amount).clamp(0.0, 1.0) } else { 0.0 }
}

/// How far glow comes from, in pixels at this size.
pub fn margin(s: &Settings) -> i32 {
    if strength(s) > 0.0 { (REACH + 2) * cell(s, 1.0) } else { 0 }
}

pub struct Glow {
    strength: f32,
    parts: [Spread; 2],
}

/// The bright light of the picture, blurred.
struct Spread {
    share: f32,
    cell: f32,
    /// The first cell there is, its grid's width, and the blurred light.
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    light: Vec<[f32; 3]>,
}

impl Glow {
    /// The glow for the part `need` of the picture, measured from the frame's corner:
    /// left, top, right, bottom.
    pub fn new(s: &Settings, input: &Image, frame: Rect, need: [f32; 4]) -> Option<Self> {
        let strength = strength(s);
        (strength > 0.0).then(|| Self { strength, parts: PARTS.map(|(size, share)| Spread::new(s, input, frame, need, cell(s, size), share)) })
    }

    /// Adds the glow at `x`, `y`, measured from the frame's corner.
    pub fn apply(&self, px: &mut [f32; 4], x: f32, y: f32) {
        let [wide, tight] = &self.parts;
        let (wide, tight) = (wide.at(x, y), tight.at(x, y));
        for ch in 0..3 {
            let light = ((wide[ch] + tight[ch]) * self.strength).min(1.0);
            // Fills what is left up to white, so nothing clips and clear parts stay clear.
            px[ch] += light * (px[3] - px[ch]).max(0.0);
        }
    }
}

impl Spread {
    fn new(s: &Settings, input: &Image, frame: Rect, need: [f32; 4], n: i32, share: f32) -> Self {
        let (fw, fh) = (frame.w as i32, frame.h as i32);
        // The last cells may be cut off by the edge of the picture.
        let (last_x, last_y) = ((fw - 1) / n, (fh - 1) / n);
        let index = |v: f32, last: i32| ((v / n as f32).floor().clamp(-1.0, last as f32 + 1.0)) as i32;
        // One more than the pixels are in, for the smooth step between cells.
        let (x0, x1) = ((index(need[0], last_x) - 1).clamp(0, last_x), (index(need[2], last_x) + 1).clamp(0, last_x));
        let (y0, y1) = ((index(need[1], last_y) - 1).clamp(0, last_y), (index(need[3], last_y) + 1).clamp(0, last_y));
        let (bx, by) = ((x0 - REACH).max(0), (y0 - REACH).max(0));
        let (bw, bh) = (((x1 + REACH).min(last_x) - bx + 1) as usize, ((y1 + REACH).min(last_y) - by + 1) as usize);

        let bright = Bright::new(s);
        let mut cells = vec![[0.0f32; 3]; bw * bh];
        par::rows(&mut cells, bw, s.threads, |j, row| {
            let top = (by + j as i32) * n;
            let bottom = (top + n).min(fh);
            let ends = |i: usize| {
                let left = (bx + i as i32) * n;
                (left, (left + n).min(fw))
            };
            let r = input.rect;
            for y in top..bottom {
                let line = (y + frame.y).clamp(r.y, r.bottom() - 1) - r.y;
                let line = &input.pixels[line as usize * r.w..][..r.w];
                for (i, c) in row.iter_mut().enumerate() {
                    let (left, right) = ends(i);
                    for x in left..right {
                        let px = line[((x + frame.x).clamp(r.x, r.right() - 1) - r.x) as usize];
                        // most of a picture is not bright
                        if px[0].max(px[1]).max(px[2]) > bright.from {
                            let b = bright.of(px);
                            for k in 0..3 {
                                c[k] += b[k];
                            }
                        }
                    }
                }
            }
            for (i, c) in row.iter_mut().enumerate() {
                let (left, right) = ends(i);
                let count = ((right - left) * (bottom - top)) as f32;
                *c = c.map(|v| v / count);
            }
        });

        let (w, h) = ((x1 - x0 + 1) as usize, (y1 - y0 + 1) as usize);
        let weights = weights();
        let mut across = vec![[0.0f32; 3]; w * bh];
        par::rows(&mut across, w, s.threads, |j, row| {
            // the row with its ends repeated past the edge of the picture
            let wide: Vec<[f32; 3]> = (x0 - REACH..=x1 + REACH).map(|x| cells[j * bw + (x.clamp(0, last_x) - bx) as usize]).collect();
            for (d, k) in weights.into_iter().enumerate() {
                add(row, &wide[d..], k);
            }
        });
        let mut light = vec![[0.0f32; 3]; w * h];
        par::rows(&mut light, w, s.threads, |j, row| {
            for (d, k) in (-REACH..=REACH).zip(weights) {
                add(row, &across[((y0 + j as i32 + d).clamp(0, last_y) - by) as usize * w..], k);
            }
        });
        Self { share, cell: n as f32, x: x0, y: y0, w, h, light }
    }

    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        // `as` rounds towards 0, and is much faster than `floor`; the gate weave can reach a little
        // below 0, where the first cell counts anyway.
        let (gx, gy) = ((x / self.cell + 0.5).max(0.0), (y / self.cell + 0.5).max(0.0));
        let (fx, fy) = (gx as i32, gy as i32);
        let (tx, ty) = (gx - fx as f32, gy - fy as f32);
        let column = |i: i32| (i - 1 - self.x).clamp(0, self.w as i32 - 1) as usize;
        let row = |j: i32| (j - 1 - self.y).clamp(0, self.h as i32 - 1) as usize * self.w;
        let (left, right, up, down) = (column(fx), column(fx + 1), row(fy), row(fy + 1));
        let (a, b, c, d) = (self.light[up + left], self.light[up + right], self.light[down + left], self.light[down + right]);
        std::array::from_fn(|ch| {
            let top = a[ch] + (b[ch] - a[ch]) * tx;
            let bottom = c[ch] + (d[ch] - c[ch]) * tx;
            (top + (bottom - top) * ty) * self.share
        })
    }
}

/// Picks out the light that spreads.
struct Bright {
    from: f32,
    tint: [f32; 3],
}

impl Bright {
    fn new(s: &Settings) -> Self {
        let warm = s.glow.warmth.clamp(0.0, 1.0);
        // The film's back reflects mostly red light into its layers.
        Self { from: s.glow.from.clamp(0.0, 0.95), tint: [1.0, 1.0 - 0.65 * warm, 1.0 - 0.9 * warm] }
    }

    fn of(&self, px: [f32; 4]) -> [f32; 3] {
        let peak = px[0].max(px[1]).max(px[2]);
        if peak.is_nan() || peak <= self.from {
            return [0.0; 3];
        }
        let much = ((peak - self.from) / (1.0 - self.from)).min(1.0);
        std::array::from_fn(|c| if px[c].is_nan() { 0.0 } else { px[c].clamp(0.0, MOST) * much * self.tint[c] })
    }
}

/// Adds `k` times `from` to `to`.
fn add(to: &mut [[f32; 3]], from: &[[f32; 3]], k: f32) {
    for (t, f) in to.iter_mut().zip(from) {
        for ch in 0..3 {
            t[ch] += f[ch] * k;
        }
    }
}

fn weights() -> [f32; 2 * REACH as usize + 1] {
    let w: [f32; 2 * REACH as usize + 1] = std::array::from_fn(|i| (-0.5 * ((i as i32 - REACH) as f32 / SIGMA).powi(2)).exp());
    let sum: f32 = w.iter().sum();
    w.map(|v| v / sum)
}
