//! Faded colour, and the darker corners of a projected picture.

use crate::marks::smoothstep;
use crate::{Rect, Settings, Tint};

/// What black and white turn into.
type Ends = ([f32; 3], [f32; 3]);

const UNCHANGED: Ends = ([0.0; 3], [1.0; 3]);
/// Dyes that have lost density: grey blacks and dull whites.
const FADED: Ends = ([0.2; 3], [0.9; 3]);

const fn ends(t: Tint) -> Ends {
    match t {
        // The cyan dye goes first, and it is what keeps red out of the shadows.
        Tint::Red => ([0.24, 0.04, 0.09], [1.0, 0.88, 0.86]),
        Tint::Yellow => ([0.06, 0.04, 0.0], [1.0, 0.94, 0.74]),
        Tint::Sepia => ([0.1, 0.055, 0.02], [1.0, 0.9, 0.72]),
        Tint::Blue => ([0.01, 0.04, 0.11], [0.84, 0.94, 1.0]),
    }
}

/// The colour change, the same for every pixel.
pub struct Tone {
    /// 0 to 1: how far colours go to grey.
    loss: f32,
    add: [f32; 3],
    times: [f32; 3],
}

impl Tone {
    pub fn new(s: &Settings) -> Option<Self> {
        let t = &s.tone;
        let part = |v: f32| (v * s.amount).clamp(0.0, 1.0);
        let (fade, loss, tint) = (part(t.fade), part(t.loss), part(t.tint_strength));
        if !t.on || (fade <= 0.0 && loss <= 0.0 && tint <= 0.0) {
            return None;
        }
        let (mut add, mut times) = ([0.0; 3], [1.0; 3]);
        // Fade first, then tint what is left.
        for (to, much) in [(FADED, fade), (ends(t.tint), tint)] {
            for c in 0..3 {
                let low = UNCHANGED.0[c] + (to.0[c] - UNCHANGED.0[c]) * much;
                let high = UNCHANGED.1[c] + (to.1[c] - UNCHANGED.1[c]) * much;
                (add[c], times[c]) = (low + add[c] * (high - low), times[c] * (high - low));
            }
        }
        Some(Self { loss, add, times })
    }

    pub fn apply(&self, px: &mut [f32; 4]) {
        let grey = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
        for c in 0..3 {
            let v = px[c] + (grey - px[c]) * self.loss;
            // Colours are multiplied by alpha, so what is added must be too.
            px[c] = v * self.times[c] + self.add[c] * px[3];
        }
    }
}

/// Darker corners. They belong to the projector, so they stay still and lie over everything.
pub struct Vignette {
    strength: f32,
    from: f32,
    to: f32,
    half: [f32; 2],
}

impl Vignette {
    pub fn new(s: &Settings, whole: Rect) -> Option<Self> {
        let v = &s.vignette;
        let strength = (v.strength * s.amount).clamp(0.0, 1.0);
        (v.on && strength > 0.0).then(|| Self { strength, from: v.size, to: v.size + v.softness.max(0.01), half: [0.5 * whole.w as f32, 0.5 * whole.h as f32] })
    }

    /// How much light is left at `x`, `y`, measured from the frame's corner.
    pub fn light(&self, x: f32, y: f32) -> f32 {
        // 0 in the middle, 1 in the corners; the shape follows the frame's.
        let d = ((x / self.half[0] - 1.0).powi(2) + (y / self.half[1] - 1.0).powi(2)).sqrt() * std::f32::consts::FRAC_1_SQRT_2;
        1.0 - self.strength * smoothstep(self.from, self.to, d)
    }
}
