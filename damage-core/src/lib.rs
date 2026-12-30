//! Film Damage. Picture maths only: no plugin code, no files.
//!
//! Makes a clean picture look like a worn film print: vertical scratches, dust and hairs, flicker
//! and gate weave. Everything random comes from the seed, the frame number and the position, so
//! any frame renders the same, in any order, whole or in pieces.
#![forbid(unsafe_code)]

mod marks;
mod par;
pub mod rng;

use marks::Mark;
use rng::{Stream, fbm, frame, key};

/// Colour of dirt and scratches: dirt on the print shows dark, dirt on the negative light.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Colour {
    Dark,
    Light,
    Mixed,
}

/// Sizes are in pixels of the full-size picture.
#[derive(Clone, Debug)]
pub struct Scratches {
    pub on: bool,
    /// How many are on screen, on average.
    pub amount: f32,
    pub width: f32,
    /// 0 to 1.
    pub strength: f32,
    /// How many frames one lasts, on average.
    pub life: f32,
    /// How far one wanders sideways over its life.
    pub drift: f32,
    pub colour: Colour,
}

#[derive(Clone, Debug)]
pub struct Dust {
    pub on: bool,
    /// Specks on each frame, on average. Each lasts one frame.
    pub amount: f32,
    /// Size of a typical speck; a few are much bigger.
    pub size: f32,
    /// Hairs on screen, on average. Each lasts a few frames.
    pub hairs: f32,
    pub hair_length: f32,
    pub colour: Colour,
}

#[derive(Clone, Debug)]
pub struct Flicker {
    pub on: bool,
    /// 0 to 1: how far the brightness swings.
    pub strength: f32,
    /// 1 is normal.
    pub speed: f32,
}

#[derive(Clone, Debug)]
pub struct Weave {
    pub on: bool,
    /// How far the picture moves, in pixels.
    pub amount: f32,
    /// 1 is normal.
    pub speed: f32,
    /// How far the picture turns, in degrees.
    pub rotation: f32,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub seed: u32,
    /// 0 to 1: scales every strength at once. 0 leaves the picture unchanged.
    pub amount: f32,
    pub scratches: Scratches,
    pub dust: Dust,
    pub flicker: Flicker,
    pub weave: Weave,
    /// Size of this picture compared with the full-size one (half-size preview: 0.5).
    pub scale: f32,
    pub threads: usize,
}

impl Default for Settings {
    fn default() -> Self {
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            seed: 0,
            amount: 1.0,
            scratches: Scratches { on: true, amount: 1.5, width: 2.0, strength: 0.6, life: 30.0, drift: 25.0, colour: Colour::Mixed },
            dust: Dust { on: true, amount: 5.0, size: 4.0, hairs: 0.4, hair_length: 80.0, colour: Colour::Dark },
            flicker: Flicker { on: true, strength: 0.12, speed: 1.0 },
            weave: Weave { on: true, amount: 2.0, speed: 1.0, rotation: 0.05 },
            scale: 1.0,
            threads,
        }
    }
}

/// Ready-made settings: `light` (a print that has been run a few times), `old` (a very old reel)
/// and `none` (everything off).
pub fn preset(name: &str) -> Option<Settings> {
    let mut s = Settings::default();
    match name {
        "light" => {
            s.scratches = Scratches { amount: 0.6, strength: 0.35, width: 1.5, life: 40.0, drift: 15.0, ..s.scratches };
            s.dust = Dust { amount: 2.0, size: 3.0, hairs: 0.1, ..s.dust };
            s.flicker.strength = 0.05;
            s.weave = Weave { amount: 0.8, rotation: 0.02, ..s.weave };
        }
        "old" => {
            s.scratches = Scratches { amount: 4.0, strength: 0.8, width: 2.5, life: 20.0, drift: 40.0, colour: Colour::Mixed, ..s.scratches };
            s.dust = Dust { amount: 25.0, size: 5.0, hairs: 1.5, hair_length: 120.0, colour: Colour::Mixed, ..s.dust };
            s.flicker = Flicker { strength: 0.3, speed: 1.5, ..s.flicker };
            s.weave = Weave { amount: 4.0, rotation: 0.15, ..s.weave };
        }
        "none" => (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (false, false, false, false),
        "default" => {}
        _ => return None,
    }
    Some(s)
}

/// A rectangle of whole pixels: left, top, width, height.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: usize, h: usize) -> Self {
        Self { x, y, w, h }
    }

    fn right(&self) -> i32 {
        self.x + self.w as i32
    }

    fn bottom(&self) -> i32 {
        self.y + self.h as i32
    }
}

/// RGBA pixels covering `rect`, row by row.
#[derive(Clone, Copy)]
pub struct Image<'a> {
    pub pixels: &'a [[f32; 4]],
    pub rect: Rect,
}

impl Image<'_> {
    /// The pixel at `x`, `y`, or the nearest one there is.
    fn at(&self, x: i32, y: i32) -> [f32; 4] {
        let r = self.rect;
        let x = (x.clamp(r.x, r.right() - 1) - r.x) as usize;
        let y = (y.clamp(r.y, r.bottom() - 1) - r.y) as usize;
        self.pixels[y * r.w + x]
    }
}

/// The gate weave on one frame: how far the picture is moved and turned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Shift {
    dx: f32,
    dy: f32,
    /// Radians.
    turn: f32,
}

fn shift(s: &Settings, time: f64, f: i64) -> Option<Shift> {
    let wv = &s.weave;
    if !wv.on || s.amount <= 0.0 || (wv.amount <= 0.0 && wv.rotation <= 0.0) {
        return None;
    }
    let k = key(&[u64::from(s.seed), 10]);
    let t = time * f64::from(wv.speed);
    let mut jolt = Stream::new(key(&[k, frame(f)]));
    // A slow sway plus a small jump on each frame, as the film settles in the gate differently.
    let a = wv.amount * s.amount * s.scale;
    let dx = a * (0.75 * fbm(t / 8.0, k) + 0.25 * jolt.signed());
    let dy = 0.6 * a * (0.6 * fbm(t / 6.0, k ^ 1) + 0.4 * jolt.signed());
    let turn = (wv.rotation * s.amount).to_radians() * fbm(t / 10.0, k ^ 2);
    Some(Shift { dx, dy, turn })
}

fn gain(s: &Settings, time: f64, f: i64) -> f32 {
    let fl = &s.flicker;
    if !fl.on || s.amount <= 0.0 || fl.strength <= 0.0 {
        return 1.0;
    }
    let k = key(&[u64::from(s.seed), 20]);
    let jump = Stream::new(key(&[k, frame(f)])).signed();
    let slow = fbm(time * f64::from(fl.speed) / 3.0, k);
    (1.0 + fl.strength * s.amount * (0.5 * slow + 0.5 * jump)).max(0.0)
}

/// How far the picture can move, in pixels at this size: ask the host for this much more input
/// on every side.
pub fn margin(s: &Settings, frame: Rect) -> i32 {
    let wv = &s.weave;
    if !wv.on || s.amount <= 0.0 {
        return 0;
    }
    let reach = wv.amount * s.amount * s.scale;
    let half_diag = 0.5 * (frame.w as f32).hypot(frame.h as f32);
    let turn = (wv.rotation * s.amount).to_radians() * half_diag;
    (reach + turn).ceil() as i32 + 2
}

/// The frame number for a host time, which may be a fraction when the speed has been changed.
fn frame_number(time: f64) -> i64 {
    (time + 1e-6).floor() as i64
}

/// Damage the part of the picture in `out_rect`, at `time` (in frames).
///
/// `frame` is the whole picture at this size, `input` is whatever part of the source the host
/// gave (ideally `out_rect` grown by [`margin`]), and `out` holds `out_rect`'s pixels row by row.
/// Pixels are RGBA, multiplied by alpha or opaque.
pub fn render(input: Image, out: &mut [[f32; 4]], out_rect: Rect, frame: Rect, time: f64, s: &Settings) {
    assert_eq!(out.len(), out_rect.w * out_rect.h, "output size");
    assert_eq!(input.pixels.len(), input.rect.w * input.rect.h, "input size");
    if out.is_empty() {
        return;
    }
    if input.pixels.is_empty() {
        out.fill([0.0; 4]);
        return;
    }
    let f = frame_number(time);
    let (w, h) = (frame.w as f32, frame.h as f32);
    let shift = shift(s, time, f);
    let gain = gain(s, time, f);
    let marks = marks::marks(s, w, h, f);
    let (cx, cy) = (0.5 * w, 0.5 * h);
    let (sin, cos) = shift.map_or((0.0, 1.0), |sh| sh.turn.sin_cos());

    // Where the film under the output pixel centre (x, y) was before it moved, in film coordinates.
    let film = |x: f32, y: f32| -> [f32; 2] {
        match shift {
            None => [x, y],
            Some(sh) => {
                let (px, py) = (x - cx - sh.dx, y - cy - sh.dy);
                [cos * px + sin * py + cx, -sin * px + cos * py + cy]
            }
        }
    };

    par::rows(out, out_rect.w, s.threads, |row, line| {
        let y = out_rect.y + row as i32;
        let fy = (y - frame.y) as f32 + 0.5;
        let fx0 = (out_rect.x - frame.x) as f32 + 0.5;
        // The film rows this output row can reach, to skip marks that can't touch it.
        let (a, b) = (film(fx0, fy)[1], film(fx0 + out_rect.w as f32, fy)[1]);
        let (top, bottom) = (a.min(b) - 1.0, a.max(b) + 1.0);
        let near: Vec<&Mark> = marks.iter().filter(|m| m.bbox[1] <= bottom && m.bbox[3] >= top).collect();
        for (i, px) in line.iter_mut().enumerate() {
            let [qx, qy] = film(fx0 + i as f32, fy);
            let mut v = match shift {
                None => input.at(out_rect.x + i as i32, y),
                Some(_) => sample(&input, qx - 0.5, qy - 0.5, frame),
            };
            for m in &near {
                let c = m.cover(qx, qy);
                if c > 0.0 {
                    let t = m.target * v[3];
                    for ch in &mut v[..3] {
                        *ch += (t - *ch) * c;
                    }
                }
            }
            if gain != 1.0 {
                for ch in &mut v[..3] {
                    *ch *= gain;
                }
            }
            *px = v;
        }
    });
}

/// Bilinear sample at `x`, `y` relative to `frame`'s corner (whole numbers are pixel centres),
/// kept inside the frame. Only whole pixel positions are moved by the frame's corner, so the
/// result does not depend on where the host puts the frame.
fn sample(img: &Image, x: f32, y: f32, frame: Rect) -> [f32; 4] {
    let x = x.clamp(0.0, (frame.w - 1) as f32);
    let y = y.clamp(0.0, (frame.h - 1) as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty) = (x - x0, y - y0);
    let (x0, y0) = (x0 as i32 + frame.x, y0 as i32 + frame.y);
    let p = [img.at(x0, y0), img.at(x0 + 1, y0), img.at(x0, y0 + 1), img.at(x0 + 1, y0 + 1)];
    std::array::from_fn(|c| {
        let top = p[0][c] + (p[1][c] - p[0][c]) * tx;
        let bottom = p[2][c] + (p[3][c] - p[2][c]) * tx;
        top + (bottom - top) * ty
    })
}

#[cfg(test)]
mod tests;
