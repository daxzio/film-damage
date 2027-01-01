//! Film Damage. Picture maths only: no plugin code, no files.
//!
//! Makes a clean picture look like a worn film print: vertical scratches, dust and hairs, stains,
//! flicker, gate weave, glowing highlights, grain, faded colour, dark corners and the old frame shape. Everything random comes from the seed,
//! the frame number and the position, so any frame renders the same, in any order, whole or in pieces.
#![forbid(unsafe_code)]

mod glow;
mod grain;
mod light;
mod marks;
mod par;
pub mod rng;

use glow::Glow;
use grain::Grain;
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
    /// How many frames one lasts, on average. Keep it the same for the whole clip.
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

/// Large see-through patches, such as dried water or mildew.
#[derive(Clone, Debug)]
pub struct Stains {
    pub on: bool,
    /// How many are on screen, on average.
    pub amount: f32,
    /// Size of a typical stain.
    pub size: f32,
    /// 0 to 1.
    pub strength: f32,
    /// How many frames one lasts, on average. Keep it the same for the whole clip.
    pub life: f32,
    /// Dark ones are black to brown, light ones bleached.
    pub colour: Colour,
}

/// Dirty and clean stretches along the film. The amounts of scratches, dust, hairs and stains stay
/// the same on average.
#[derive(Clone, Debug)]
pub struct Bursts {
    /// 0 to 1: from the same all along to mostly clean with dirty bursts.
    pub strength: f32,
    /// Frames from one stretch to the next. Keep it the same for the whole clip.
    pub length: f32,
}

#[derive(Clone, Debug)]
pub struct Flicker {
    pub on: bool,
    /// 0 to 1: how far the brightness swings.
    pub strength: f32,
    /// 1 is normal. Keep it the same for the whole clip: it scales the time since frame 0.
    pub speed: f32,
}

#[derive(Clone, Debug)]
pub struct Weave {
    pub on: bool,
    /// How far the picture moves, in pixels.
    pub amount: f32,
    /// 1 is normal. Keep it the same for the whole clip: it scales the time since frame 0.
    pub speed: f32,
    /// How far the picture turns, in degrees.
    pub rotation: f32,
}

/// Light that spreads from the bright parts of the picture.
#[derive(Clone, Debug)]
pub struct Highlights {
    pub on: bool,
    /// 0 to 1.
    pub strength: f32,
    /// 0 to 1: only what is brighter than this glows.
    pub from: f32,
    /// How far the light spreads, in pixels.
    pub size: f32,
    /// 0 to 1: from the light's own colour to red, as light bouncing off the back of the film is.
    pub warmth: f32,
}

/// Film grain.
#[derive(Clone, Debug)]
pub struct FilmGrain {
    pub on: bool,
    /// 0 to 1.
    pub strength: f32,
    /// Size of a grain. 1 is a new value on every pixel.
    pub size: f32,
    /// 0 to 1: from grey grain to a different grain in each colour.
    pub colour: f32,
}

/// What a faded print's colour has turned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tint {
    /// Colour film that has lost its cyan dye.
    Red,
    Yellow,
    Sepia,
    Blue,
}

/// Faded colour. Each strength is 0 to 1.
#[derive(Clone, Debug)]
pub struct Tone {
    pub on: bool,
    /// Greyer blacks and duller whites.
    pub fade: f32,
    /// 1 is black and white.
    pub loss: f32,
    pub tint: Tint,
    pub tint_strength: f32,
}

/// Dark corners.
#[derive(Clone, Debug)]
pub struct Vignette {
    pub on: bool,
    /// 0 to 1: how dark the corners get.
    pub strength: f32,
    /// How far out it starts: 0 is the middle, 1 the corners.
    pub size: f32,
    /// How far it takes to reach full strength, on the same scale.
    pub softness: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// As the picture is.
    Whole,
    /// 4:3, as on silent, 16mm and home movie film.
    Academy,
    Square,
}

/// The film's own frame: black around the picture, with round corners. It is either there or not;
/// `amount` does not make it see-through.
#[derive(Clone, Debug)]
pub struct Frame {
    pub on: bool,
    pub shape: Shape,
    /// 0 to 1: from square corners to as round as they can be.
    pub rounding: f32,
    /// 0 to 1: how blurred the edge is.
    pub softness: f32,
}

/// Slower film: each film frame is held until the next one is due, with its dirt. See [`held`].
#[derive(Clone, Debug)]
pub struct Cadence {
    pub on: bool,
    /// Film frames a second. Keep it the same for the whole clip: it scales the time since frame 0.
    pub fps: f32,
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub seed: u32,
    /// 0 to 1: scales every strength at once. 0 leaves the picture unchanged.
    pub amount: f32,
    pub scratches: Scratches,
    pub dust: Dust,
    pub stains: Stains,
    pub bursts: Bursts,
    pub flicker: Flicker,
    pub weave: Weave,
    pub glow: Highlights,
    pub grain: FilmGrain,
    pub tone: Tone,
    pub vignette: Vignette,
    pub gate: Frame,
    pub cadence: Cadence,
    /// Width of a pixel compared with its height.
    pub pixel_aspect: f32,
    /// Size of this picture compared with HD, which all sizes are for: [`hd_scale`] of the full-size
    /// picture, times 0.5 for a half-size preview.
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
            stains: Stains { on: false, amount: 0.4, size: 150.0, strength: 0.4, life: 2.0, colour: Colour::Dark },
            bursts: Bursts { strength: 0.4, length: 48.0 },
            flicker: Flicker { on: true, strength: 0.12, speed: 1.0 },
            weave: Weave { on: true, amount: 2.0, speed: 1.0, rotation: 0.05 },
            // Off at first, as these change how the whole picture looks.
            glow: Highlights { on: false, strength: 0.4, from: 0.7, size: 30.0, warmth: 0.5 },
            grain: FilmGrain { on: true, strength: 0.15, size: 2.0, colour: 0.3 },
            tone: Tone { on: false, fade: 0.3, loss: 0.2, tint: Tint::Red, tint_strength: 0.3 },
            vignette: Vignette { on: false, strength: 0.4, size: 0.4, softness: 0.7 },
            // Off at first, as it hides part of the picture.
            gate: Frame { on: false, shape: Shape::Academy, rounding: 0.15, softness: 0.15 },
            // Off at first, as it changes the motion.
            cadence: Cadence { on: false, fps: 18.0 },
            pixel_aspect: 1.0,
            scale: 1.0,
            threads,
        }
    }
}

/// Ready-made settings: `light` (a print that has been run a few times), `old` (a very old reel),
/// `35mm` (a clean cinema print), `16mm` (a documentary), `newsreel` (1940s black and white),
/// `silent` (black and white from the 1920s), `grindhouse` (a battered 1970s colour print),
/// `super8` (a home movie) and `none` (everything off).
pub fn preset(name: &str) -> Option<Settings> {
    let mut s = Settings::default();
    match name {
        "light" => {
            s.bursts.strength = 0.3;
            s.scratches = Scratches { amount: 0.6, strength: 0.35, width: 1.5, life: 40.0, drift: 15.0, ..s.scratches };
            s.dust = Dust { amount: 2.0, size: 3.0, hairs: 0.1, ..s.dust };
            s.flicker.strength = 0.05;
            s.weave = Weave { amount: 0.8, rotation: 0.02, ..s.weave };
            s.grain.strength = 0.08;
        }
        "old" => {
            s.stains = Stains { on: true, amount: 0.3, size: 140.0, strength: 0.35, life: 2.0, colour: Colour::Dark };
            s.scratches = Scratches { amount: 4.0, strength: 0.8, width: 2.5, life: 20.0, drift: 40.0, colour: Colour::Mixed, ..s.scratches };
            s.dust = Dust { amount: 25.0, size: 5.0, hairs: 1.5, hair_length: 120.0, colour: Colour::Mixed, ..s.dust };
            s.flicker = Flicker { strength: 0.3, speed: 1.5, ..s.flicker };
            s.weave = Weave { amount: 4.0, rotation: 0.15, ..s.weave };
            s.grain = FilmGrain { strength: 0.2, size: 2.5, colour: 0.2, ..s.grain };
            s.tone = Tone { on: true, fade: 0.3, loss: 0.2, tint: Tint::Red, tint_strength: 0.35 };
            s.vignette = Vignette { on: true, strength: 0.3, ..s.vignette };
        }
        "35mm" => {
            s.bursts.strength = 0.2;
            s.scratches = Scratches { amount: 0.15, strength: 0.25, width: 1.5, ..s.scratches };
            s.dust = Dust { amount: 0.8, size: 2.5, hairs: 0.03, hair_length: 50.0, ..s.dust };
            s.flicker.strength = 0.03;
            s.weave = Weave { amount: 0.5, rotation: 0.01, ..s.weave };
            s.grain = FilmGrain { strength: 0.08, size: 1.5, ..s.grain };
        }
        "16mm" => {
            s.scratches = Scratches { amount: 0.6, strength: 0.4, width: 2.0, ..s.scratches };
            s.dust = Dust { amount: 4.0, size: 4.5, hairs: 0.3, hair_length: 100.0, ..s.dust };
            s.flicker.strength = 0.07;
            s.weave = Weave { amount: 1.8, rotation: 0.04, ..s.weave };
            s.glow = Highlights { on: true, strength: 0.25, size: 25.0, ..s.glow };
            s.grain = FilmGrain { strength: 0.18, size: 2.5, colour: 0.25, ..s.grain };
            s.tone = Tone { on: true, fade: 0.2, loss: 0.15, tint: Tint::Yellow, tint_strength: 0.2 };
            s.vignette = Vignette { on: true, strength: 0.2, ..s.vignette };
        }
        "newsreel" => {
            s.stains = Stains { on: true, amount: 0.3, size: 120.0, strength: 0.35, life: 2.0, colour: Colour::Mixed };
            s.scratches = Scratches { amount: 5.0, strength: 0.75, width: 1.8, life: 15.0, drift: 25.0, colour: Colour::Mixed, ..s.scratches };
            s.dust = Dust { amount: 18.0, size: 4.5, hairs: 0.6, hair_length: 100.0, colour: Colour::Mixed, ..s.dust };
            s.flicker = Flicker { strength: 0.25, speed: 1.5, ..s.flicker };
            s.weave = Weave { amount: 3.0, rotation: 0.1, ..s.weave };
            s.glow = Highlights { on: true, strength: 0.3, warmth: 0.0, ..s.glow };
            s.grain = FilmGrain { strength: 0.2, size: 2.5, colour: 0.0, ..s.grain };
            s.tone = Tone { on: true, fade: 0.1, loss: 1.0, tint: Tint::Sepia, tint_strength: 0.0 };
            s.vignette = Vignette { on: true, strength: 0.35, ..s.vignette };
        }
        "grindhouse" => {
            s.stains = Stains { on: true, amount: 1.0, size: 200.0, strength: 0.5, life: 3.0, colour: Colour::Mixed };
            s.bursts = Bursts { strength: 0.8, length: 40.0 };
            s.scratches = Scratches { amount: 8.0, strength: 0.85, width: 3.0, life: 25.0, drift: 50.0, colour: Colour::Mixed, ..s.scratches };
            s.dust = Dust { amount: 45.0, size: 6.0, hairs: 2.0, hair_length: 140.0, colour: Colour::Mixed, ..s.dust };
            s.flicker = Flicker { strength: 0.25, speed: 1.5, ..s.flicker };
            s.weave = Weave { amount: 4.5, rotation: 0.15, ..s.weave };
            s.glow = Highlights { on: true, strength: 0.35, warmth: 0.7, ..s.glow };
            s.grain = FilmGrain { strength: 0.22, size: 2.5, colour: 0.25, ..s.grain };
            s.tone = Tone { on: true, fade: 0.25, loss: 0.15, tint: Tint::Red, tint_strength: 0.75 };
            s.vignette = Vignette { on: true, strength: 0.4, ..s.vignette };
        }
        "silent" => {
            s.stains = Stains { on: true, amount: 0.6, size: 160.0, strength: 0.4, life: 2.0, colour: Colour::Mixed };
            s.bursts.strength = 0.6;
            s.scratches = Scratches { amount: 5.0, strength: 0.7, width: 2.5, life: 25.0, drift: 40.0, colour: Colour::Mixed, ..s.scratches };
            s.dust = Dust { amount: 30.0, size: 5.0, hairs: 1.2, hair_length: 120.0, colour: Colour::Mixed, ..s.dust };
            s.flicker = Flicker { strength: 0.4, speed: 2.0, ..s.flicker };
            s.weave = Weave { amount: 5.0, rotation: 0.2, ..s.weave };
            s.glow = Highlights { on: true, strength: 0.5, from: 0.6, size: 40.0, warmth: 0.0 };
            s.grain = FilmGrain { strength: 0.2, size: 2.5, colour: 0.0, ..s.grain };
            s.tone = Tone { on: true, fade: 0.25, loss: 1.0, tint: Tint::Sepia, tint_strength: 0.5 };
            s.vignette = Vignette { on: true, strength: 0.65, size: 0.35, softness: 0.65 };
            s.gate = Frame { on: true, rounding: 0.15, softness: 0.25, ..s.gate };
            s.cadence = Cadence { on: true, fps: 16.0 };
        }
        "super8" => {
            s.stains = Stains { on: true, amount: 0.15, size: 160.0, strength: 0.3, life: 2.0, colour: Colour::Dark };
            s.scratches = Scratches { amount: 0.8, strength: 0.4, width: 2.5, ..s.scratches };
            s.dust = Dust { amount: 5.0, size: 6.0, hairs: 0.5, hair_length: 150.0, ..s.dust };
            s.flicker = Flicker { strength: 0.15, ..s.flicker };
            s.weave = Weave { amount: 4.0, rotation: 0.1, ..s.weave };
            s.glow = Highlights { on: true, strength: 0.4, size: 35.0, warmth: 0.6, ..s.glow };
            s.grain = FilmGrain { strength: 0.22, size: 3.0, colour: 0.25, ..s.grain };
            s.tone = Tone { on: true, fade: 0.35, loss: 0.1, tint: Tint::Yellow, tint_strength: 0.5 };
            s.vignette = Vignette { on: true, strength: 0.5, ..s.vignette };
            s.gate = Frame { on: true, rounding: 0.2, softness: 0.15, ..s.gate };
            s.cadence.on = true;
        }
        "none" => {
            (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (false, false, false, false);
            (s.stains.on, s.grain.on, s.tone.on, s.vignette.on) = (false, false, false, false);
            (s.gate.on, s.cadence.on, s.glow.on) = (false, false, false);
        }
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

/// How many times larger than HD (1920 x 1080, either way up) a `w` by `h` picture is: how much an HD
/// frame must grow to cover it. So a picture cropped from HD on one side still counts as HD.
pub fn hd_scale(w: usize, h: usize, pixel_aspect: f32) -> f32 {
    let (w, h) = (w as f32 * pixel_aspect, h as f32);
    (w.max(h) / 1920.0).max(w.min(h) / 1080.0)
}

/// How far off an output pixel's input can be, in pixels at this size: ask the host for this much
/// more input on every side.
pub fn margin(s: &Settings, frame: Rect) -> i32 {
    weave_margin(s, frame) + glow::margin(s)
}

/// How far the picture can move.
fn weave_margin(s: &Settings, frame: Rect) -> i32 {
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

/// The time to draw instead of `time`, both in frames of a clip with `rate` frames a second: where
/// the film frame on screen began. Draw the picture and the damage of that time. It is never
/// later than `time`.
pub fn held(s: &Settings, time: f64, rate: f64) -> f64 {
    let fps = f64::from(s.cadence.fps);
    if !s.cadence.on || s.amount <= 0.0 || fps <= 0.0 || !rate.is_finite() || rate <= fps {
        return time;
    }
    let film = (frame_number(time) as f64 * fps / rate + 1e-6).floor();
    // The clip's first frame in that film frame.
    (film * rate / fps - 1e-6).ceil()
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
    // Dirt is spread over what shows, so its amounts hold inside a film frame too. Marks are placed
    // from the opening's corner.
    let opening = light::Opening::new(s, frame);
    let marks = marks::marks(s, opening.w, opening.h, f);
    let grain = Grain::new(s, out_rect, frame, f);
    let tone = light::Tone::new(s);
    let vignette = light::Vignette::new(s, opening);
    let gate = light::Gate::new(s, opening);
    let moved = weave_margin(s, frame) as f32;
    let (left, top) = ((out_rect.x - frame.x) as f32, (out_rect.y - frame.y) as f32);
    let glow = Glow::new(s, &input, frame, [left - moved, top - moved, left + out_rect.w as f32 + moved, top + out_rect.h as f32 + moved]);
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
        let (top, bottom) = (a.min(b) - opening.y - 1.0, a.max(b) - opening.y + 1.0);
        let near: Vec<&Mark> = marks.iter().filter(|m| m.bbox[1] <= bottom && m.bbox[3] >= top).collect();
        for (i, px) in line.iter_mut().enumerate() {
            let [qx, qy] = film(fx0 + i as f32, fy);
            *px = match shift {
                None => input.at(out_rect.x + i as i32, y),
                Some(_) => sample(&input, qx - 0.5, qy - 0.5, frame),
            };
        }
        // In the order it happens: light spreading in the film, grain in the picture, dyes that fade, dirt and scratches on the
        // film, and last the projector's light and gate.
        if let Some(glow) = &glow {
            for (i, px) in line.iter_mut().enumerate() {
                let [qx, qy] = film(fx0 + i as f32, fy);
                glow.apply(px, qx, qy);
            }
        }
        if let Some(grain) = &grain {
            grain.apply(row, line);
        }
        if let Some(tone) = &tone {
            line.iter_mut().for_each(|px| tone.apply(px));
        }
        // Film positions go up by `cos` a pixel, so only these pixels can be inside a mark's box;
        // one more on each side for rounding.
        let start = film(fx0, fy)[0] - opening.x;
        for m in near {
            let first = (((m.bbox[0] - start) / cos).floor() - 1.0).max(0.0) as usize;
            let last = (((m.bbox[2] - start) / cos).ceil() + 2.0).clamp(0.0, line.len() as f32) as usize;
            for (i, px) in line.iter_mut().enumerate().take(last).skip(first) {
                let [qx, qy] = film(fx0 + i as f32, fy);
                let c = m.cover(qx - opening.x, qy - opening.y);
                if c > 0.0 {
                    let alpha = px[3];
                    for (ch, t) in px.iter_mut().zip(m.target) {
                        *ch += (t * alpha - *ch) * c;
                    }
                }
            }
        }
        if gain != 1.0 || vignette.is_some() {
            for (i, px) in line.iter_mut().enumerate() {
                let gain = vignette.as_ref().map_or(gain, |vg| gain * vg.light(fx0 + i as f32, fy));
                for ch in &mut px[..3] {
                    *ch *= gain;
                }
            }
        }
        if let Some(gate) = &gate {
            for (i, px) in line.iter_mut().enumerate() {
                gate.apply(px, fx0 + i as f32, fy);
            }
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
