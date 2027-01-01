//! The dirt, stains and scratches on one frame, in film coordinates: pixels at the current preview size,
//! with the frame's corner at 0, 0 and pixel centres at half pixels.

use crate::rng::{Stream, fbm, frame, key, noise, noise2, unit};
use crate::{Colour, Settings};

const SCRATCH: u64 = 1;
const DUST: u64 = 2;
const HAIR: u64 = 3;
const STAIN: u64 = 4;
const BURST: u64 = 5;

/// The most dirt in a burst, as a multiple of the average.
const PEAK: f32 = 4.0;

/// How much of a pixel at distance `d` from a line's centre a line of half-width `half` covers,
/// with a one-pixel soft edge. Lines thinner than a pixel get fainter instead of thinner.
fn line_cover(d: f32, half: f32) -> f32 {
    if half >= 0.5 { (half + 0.5 - d).clamp(0.0, 1.0) } else { (1.0 - d).clamp(0.0, 1.0) * 2.0 * half }
}

pub fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn is_light(c: Colour, r: &mut Stream) -> bool {
    match c {
        Colour::Dark => false,
        Colour::Light => true,
        Colour::Mixed => r.draw() < 0.5,
    }
}

/// Black or white.
fn target(c: Colour, r: &mut Stream) -> [f32; 3] {
    [if is_light(c, r) { 1.0 } else { 0.0 }; 3]
}

pub enum Shape {
    /// A vertical scratch.
    Line {
        x: f32,
        half: f32,
        /// Sideways bend: size, waves per frame height, phase.
        bend: [f32; 3],
        /// Where the scratch breaks up: noise key, threshold (below -1: never), waves per frame height.
        breaks: (u64, f32, f32),
        height: f32,
    },
    /// A speck of dust: centre, radius and two lumps on its outline (size, phase).
    Speck { x: f32, y: f32, r: f32, lumps: [[f32; 2]; 2] },
    /// A hair: a bent line through these points.
    Hair { points: Vec<[f32; 2]>, half: f32 },
    /// A stain: centre, radius, three lumps on its outline (size, phase), and the key of its texture.
    Stain { x: f32, y: f32, r: f32, lumps: [[f32; 2]; 3], k: u64 },
}

pub struct Mark {
    pub shape: Shape,
    /// Left, top, right, bottom: nothing is drawn outside.
    pub bbox: [f32; 4],
    /// 0 to 1.
    pub opacity: f32,
    /// Its colour.
    pub target: [f32; 3],
}

impl Mark {
    /// How much this mark covers the film at `x`, `y`, times its opacity.
    pub fn cover(&self, x: f32, y: f32) -> f32 {
        let [l, t, r, b] = self.bbox;
        if x < l || x > r || y < t || y > b {
            return 0.0;
        }
        let c = match &self.shape {
            Shape::Line { x: x0, half, bend, breaks, height } => {
                let yn = y / height;
                let xc = x0 + bend[0] * (yn * bend[1] * std::f32::consts::TAU + bend[2]).sin();
                let c = line_cover((x - xc).abs(), *half);
                if c == 0.0 {
                    return 0.0;
                }
                let (k, threshold, waves) = *breaks;
                let n = noise(f64::from(yn * waves), k);
                c * smoothstep(threshold - 0.15, threshold + 0.15, n) * (0.8 + 0.2 * noise(f64::from(yn * 40.0), k ^ 1))
            }
            Shape::Speck { x: cx, y: cy, r, lumps } => {
                let (dx, dy) = (x - cx, y - cy);
                let d = dx.hypot(dy);
                let a = dy.atan2(dx);
                let edge = r * (1.0 + lumps[0][0] * (2.0 * a + lumps[0][1]).sin() + lumps[1][0] * (3.0 * a + lumps[1][1]).sin());
                if *r < 1.5 {
                    line_cover(d, edge)
                } else {
                    // Bigger specks are out of focus at the edge.
                    let soft = 0.3 * r;
                    ((edge - d) / soft + 0.5).clamp(0.0, 1.0)
                }
            }
            Shape::Hair { points, half } => {
                let d = points.windows(2).map(|s| segment_distance([x, y], s[0], s[1])).fold(f32::INFINITY, f32::min);
                line_cover(d, *half)
            }
            Shape::Stain { x: cx, y: cy, r, lumps, k } => {
                let (u, v) = ((x - cx) / r, (y - cy) / r);
                let a = v.atan2(u);
                let wave = |i: usize, n: f32| lumps[i][0] * (n * a + lumps[i][1]).sin();
                // 1 at the outline, which is uneven both in the large and close up.
                let d = u.hypot(v) - wave(0, 2.0) - wave(1, 3.0) - wave(2, 5.0) - ROUGH * noise2(u * 5.0, v * 5.0, *k);
                let inside = 1.0 - smoothstep(1.0 - SOFT, 1.0 + SOFT, d);
                if inside == 0.0 {
                    return 0.0;
                }
                // A liquid leaves most where its edge dried; the rest is patchy.
                let rim = smoothstep(0.55, 0.95, d);
                inside * (0.55 + 0.3 * rim + 0.15 * noise2(u * 2.5, v * 2.5, k ^ 1))
            }
        };
        c * self.opacity
    }
}

/// How soft a stain's outline is, how far close-up unevenness moves it, and how far its lumps can,
/// all as parts of its radius.
const SOFT: f32 = 0.15;
const ROUGH: f32 = 0.15;
const LUMPS: [f32; 3] = [0.2, 0.12, 0.08];

fn segment_distance(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (abx, aby) = (b[0] - a[0], b[1] - a[1]);
    let (apx, apy) = (p[0] - a[0], p[1] - a[1]);
    let len2 = abx * abx + aby * aby;
    let t = if len2 > 0.0 { ((apx * abx + apy * aby) / len2).clamp(0.0, 1.0) } else { 0.0 };
    (apx - t * abx).hypot(apy - t * aby)
}

/// Each appearance starts and ends somewhere in these parts of its slot.
const START: (f32, f32) = (0.0, 0.3);
const END: (f32, f32) = (0.7, 1.0);
/// How much of its slot an appearance fills, on average.
const FILL: f32 = 0.5 * (END.0 + END.1 - START.0 - START.1);
/// Slot lengths vary this much around the middle one.
const SPREAD: (f32, f32) = (0.6, 1.4);
/// Average slot length over all appearances, for a middle one of 1: (1.4 - 0.6) / ln(1.4 / 0.6).
/// It is below 1 because short slots come round more often.
const MEAN_LENGTH: f32 = 0.944;

/// Something that comes and goes over time, worked out from the frame number alone. One lasts
/// `life` frames on average. `life` must stay the same for the whole clip: a change moves every
/// slot since frame 0. `dirt` is how much likelier it is than usual at a time, in frames; it is
/// taken at the middle of the slot, so a burst never cuts one short.
/// Returns the stream for this appearance and how far through it the frame is (0 to 1), or `None`
/// while the slot is empty.
fn appearance(seed: u64, kind: u64, slot: u64, life: f32, chance: f32, f: i64, dirt: impl Fn(f64) -> f32) -> Option<(Stream, f32)> {
    let mut r = Stream::new(key(&[seed, kind, slot]));
    let length = f64::from((life / (FILL * MEAN_LENGTH) * r.range(SPREAD.0, SPREAD.1)).max(1.0));
    let offset = f64::from(r.draw()) * length;
    let pos = f as f64 + offset;
    let epoch = (pos / length).floor();
    let mut r = Stream::new(key(&[seed, kind, slot, frame(epoch as i64)]));
    if r.draw() >= chance * dirt((epoch + 0.5) * length - offset) {
        return None;
    }
    // Not every appearance fills its whole slot.
    let (start, end) = (r.range(START.0, START.1), r.range(END.0, END.1));
    let u = (pos / length - epoch) as f32;
    (start..end).contains(&u).then_some((r, (u - start) / (end - start)))
}

/// How much dirt there is at `time`, in frames: 1 on average. Long clean stretches and short dirty
/// ones, more so as `bursts.strength` goes from 0 to 1.
fn dirt(s: &Settings, time: f64) -> f32 {
    let b = &s.bursts;
    let much = b.strength.clamp(0.0, 1.0);
    if much <= 0.0 {
        return 1.0;
    }
    let at = time / f64::from(b.length.max(1.0));
    let i = at.floor();
    let k = key(&[u64::from(s.seed), BURST]);
    // The cube makes high values rare; its average is a quarter.
    let point = |i: f64| PEAK * unit(key(&[k, frame(i as i64)])).powi(3);
    let t = smoothstep(0.0, 1.0, (at - i) as f32);
    let burst = point(i) + (point(i + 1.0) - point(i)) * t;
    1.0 + (burst - 1.0) * much
}

/// Number of slots and the chance each is filled, for `amount` on screen on average, and up to
/// `peak` times as many in a burst.
fn slots(amount: f32, peak: f32) -> (u64, f32) {
    if amount <= 0.0 {
        return (0, 0.0);
    }
    let n = (amount * 2.0 * peak).ceil().max(1.0);
    // The part of each slot left empty (see `appearance`) is made up here.
    (n as u64, (amount / n / FILL).min(1.0))
}

/// Every mark on frame `f`, for a frame `w` by `h` pixels.
pub fn marks(s: &Settings, w: f32, h: f32, f: i64) -> Vec<Mark> {
    let seed = u64::from(s.seed);
    let px = s.scale;
    let mut out = Vec::new();
    let dirt = |time: f64| dirt(s, time);
    let peak = 1.0 + (PEAK - 1.0) * s.bursts.strength.clamp(0.0, 1.0);

    // Stains first: they are in the film, under the dirt.
    let st = &s.stains;
    if st.on && s.amount > 0.0 && st.strength > 0.0 && st.size > 0.0 {
        // On black and white film they are grey.
        let grey = if s.tone.on { (s.tone.loss * s.amount).clamp(0.0, 1.0) } else { 0.0 };
        let (n, chance) = slots(st.amount, peak);
        for slot in 0..n {
            let Some((mut r, _)) = appearance(seed, STAIN, slot, st.life, chance, f, dirt) else { continue };
            let (x, y) = (r.draw() * w, r.draw() * h);
            // Mostly middling, now and then big.
            let radius = 0.5 * st.size * px * (0.5 + 1.5 * r.draw().powi(2));
            let lumps = LUMPS.map(|most| [r.range(0.0, most), r.range(0.0, std::f32::consts::TAU)]);
            let k = key(&[seed, STAIN, slot, r.draw().to_bits().into()]);
            let mut opacity = (st.strength * s.amount * r.range(0.5, 1.0)).min(1.0);
            // From black to brown, or bleached.
            let brown = r.draw();
            let light = is_light(st.colour, &mut r);
            if light {
                // Any stronger and they look like clouds.
                opacity *= 0.5;
            }
            let colour = if light { [1.0, 0.96, 0.85] } else { [0.3 * brown, 0.17 * brown, 0.04 * brown] };
            let level = 0.2126 * colour[0] + 0.7152 * colour[1] + 0.0722 * colour[2];
            let target = colour.map(|c| c + (level - c) * grey);
            let reach = radius * (1.0 + SOFT + ROUGH + LUMPS.iter().sum::<f32>()) + 1.0;
            out.push(Mark { shape: Shape::Stain { x, y, r: radius, lumps, k }, bbox: [x - reach, y - reach, x + reach, y + reach], opacity, target });
        }
    }

    let sc = &s.scratches;
    if sc.on && s.amount > 0.0 && sc.strength > 0.0 {
        let (n, chance) = slots(sc.amount, peak);
        for slot in 0..n {
            let Some((mut r, u)) = appearance(seed, SCRATCH, slot, sc.life, chance, f, dirt) else { continue };
            let x0 = r.draw() * w;
            let k = key(&[seed, SCRATCH, slot, r.draw().to_bits().into()]);
            // Slow wander over the scratch's life, plus a little shake on each frame.
            let wander = fbm(f64::from(u) * 1.5, k) * sc.drift * px;
            let shake = Stream::new(key(&[k, frame(f)])).signed() * 0.3 * px;
            let x = x0 + wander + shake;
            let half = 0.5 * sc.width * px * r.range(0.5, 1.5);
            let bend = [r.range(0.0, 1.5) * px, r.range(0.3, 1.5), r.range(0.0, std::f32::consts::TAU)];
            // A third run the full height; the rest break up.
            let threshold = if r.draw() < 0.35 { -2.0 } else { r.range(-0.6, 0.3) };
            let breaks = (k ^ 2, threshold, r.range(1.0, 4.0));
            let flutter = Stream::new(key(&[k, frame(f), 1])).range(0.75, 1.0);
            let opacity = (sc.strength * s.amount * r.range(0.5, 1.0) * flutter).min(1.0);
            let target = target(sc.colour, &mut r);
            let reach = half + 1.0 + bend[0];
            out.push(Mark { shape: Shape::Line { x, half, bend, breaks, height: h }, bbox: [x - reach, f32::NEG_INFINITY, x + reach, f32::INFINITY], opacity, target });
        }
    }

    let d = &s.dust;
    if d.on && s.amount > 0.0 {
        if d.amount > 0.0 && d.size > 0.0 {
            let mut r = Stream::new(key(&[seed, DUST, frame(f)]));
            let count = (d.amount * dirt(f as f64) * r.range(0.4, 1.6) + r.draw()).floor() as u32;
            for _ in 0..count {
                let (x, y) = (r.draw() * w, r.draw() * h);
                // Mostly small, now and then big.
                let radius = 0.5 * d.size * px * (0.3 + 2.2 * r.draw().powi(4));
                let lumps = [[r.range(0.0, 0.3), r.range(0.0, 6.3)], [r.range(0.0, 0.2), r.range(0.0, 6.3)]];
                let opacity = (s.amount * r.range(0.6, 1.0)).min(1.0);
                let target = target(d.colour, &mut r);
                let reach = radius * 1.5 + 1.0;
                out.push(Mark { shape: Shape::Speck { x, y, r: radius, lumps }, bbox: [x - reach, y - reach, x + reach, y + reach], opacity, target });
            }
        }
        if d.hairs > 0.0 && d.hair_length > 0.0 {
            let (n, chance) = slots(d.hairs, peak);
            for slot in 0..n {
                let Some((mut r, _)) = appearance(seed, HAIR, slot, 4.0, chance, f, dirt) else { continue };
                // Hairs shift a little in the gate from frame to frame.
                let mut j = Stream::new(key(&[seed, HAIR, slot, frame(f)]));
                let (mut x, mut y) = (r.draw() * w + j.signed() * 0.7 * px, r.draw() * h + j.signed() * 0.7 * px);
                let mut angle = r.range(0.0, std::f32::consts::TAU);
                let curl = r.range(0.05, 0.35);
                let steps = 20;
                let step = d.hair_length * px * r.range(0.5, 1.5) / steps as f32;
                let mut points = vec![[x, y]];
                let [mut l, mut t, mut rt, mut b] = [x, y, x, y];
                for _ in 0..steps {
                    angle += r.signed() * curl + 0.1 * curl;
                    x += step * angle.cos();
                    y += step * angle.sin();
                    points.push([x, y]);
                    (l, t, rt, b) = (l.min(x), t.min(y), rt.max(x), b.max(y));
                }
                let half = 0.5 * px * r.range(0.6, 1.3);
                let opacity = (s.amount * r.range(0.45, 0.85)).min(1.0);
                let target = target(d.colour, &mut r);
                let reach = half + 1.0;
                out.push(Mark { shape: Shape::Hair { points, half }, bbox: [l - reach, t - reach, rt + reach, b + reach], opacity, target });
            }
        }
    }
    out
}
