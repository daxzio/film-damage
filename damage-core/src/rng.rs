//! Randomness that depends only on its inputs, so any frame renders the same in any order.

const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// SplitMix64's finaliser: spreads every input bit over the whole output.
const fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// A key made from a list of numbers. Different lists give unrelated keys.
pub fn key(parts: &[u64]) -> u64 {
    parts.iter().fold(GOLDEN, |a, &p| mix(a.wrapping_add(p).wrapping_add(GOLDEN)))
}

/// A frame number (possibly negative) as a key part.
pub const fn frame(f: i64) -> u64 {
    f.cast_unsigned()
}

/// 64 random bits for place `i` in a row with its own key. Quicker than [`key`], for every pixel.
pub const fn bits(k: u64, i: i64) -> u64 {
    mix(k.wrapping_add(frame(i).wrapping_mul(GOLDEN)))
}

/// 0 to 1 (1 excluded), from a key.
pub fn unit(k: u64) -> f32 {
    // 24 bits fit an f32 exactly.
    (mix(k) >> 40) as f32 / (1u32 << 24) as f32
}

/// A stream of numbers from 0 to 1, from one key.
pub struct Stream(u64);

impl Stream {
    pub const fn new(k: u64) -> Self {
        Self(k)
    }

    pub fn draw(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(GOLDEN);
        unit(self.0)
    }

    /// `lo` to `hi`.
    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.draw()
    }

    /// -1 to 1.
    pub fn signed(&mut self) -> f32 {
        self.draw() * 2.0 - 1.0
    }
}

/// Smooth noise along one line, -1 to 1. Equal `x` gives equal results.
pub fn noise(x: f64, k: u64) -> f32 {
    let i = x.floor();
    let t = (x - i) as f32;
    let i = i as i64;
    let at = |i: i64| unit(key(&[k, frame(i)])) * 2.0 - 1.0;
    let s = t * t * (3.0 - 2.0 * t);
    at(i) + (at(i + 1) - at(i)) * s
}

/// Smooth noise over an area, -1 to 1.
pub fn noise2(x: f32, y: f32, k: u64) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (s, t) = (smooth(x - i), smooth(y - j));
    let (i, j) = (i as i64, j as i64);
    let row = |j: i64| {
        let k = key(&[k, frame(j)]);
        let at = |i: i64| unit(bits(k, i)) * 2.0 - 1.0;
        at(i) + (at(i + 1) - at(i)) * s
    };
    row(j) + (row(j + 1) - row(j)) * t
}

/// Noise with some finer detail on top, still about -1 to 1.
pub fn fbm(x: f64, k: u64) -> f32 {
    0.65 * noise(x, k) + 0.35 * noise(x * 2.03 + 17.0, k ^ 0x5bd1_e995)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_stays_in_range() {
        let mut s = Stream::new(7);
        for _ in 0..10_000 {
            let v = s.draw();
            assert!((0.0..1.0).contains(&v));
        }
    }

    #[test]
    fn noise_is_continuous_and_bounded() {
        let k = key(&[3]);
        let mut prev = noise(0.0, k);
        for i in 1..5000 {
            let v = noise(f64::from(i) * 0.001, k);
            assert!((-1.0..=1.0).contains(&v));
            assert!((v - prev).abs() < 0.01, "jump at {i}");
            prev = v;
        }
    }

    #[test]
    fn noise_handles_negative_positions() {
        let k = key(&[9]);
        assert!((noise(-0.0001, k) - noise(0.0, k)).abs() < 0.01);
    }
}
