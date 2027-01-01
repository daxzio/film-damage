use super::*;

const W: usize = 160;
const H: usize = 120;

/// A picture with detail everywhere, so any shift or mark shows.
fn picture() -> Vec<[f32; 4]> {
    (0..W * H)
        .map(|i| {
            let (x, y) = ((i % W) as f32, (i / W) as f32);
            [0.5 + 0.4 * (x * 0.31).sin(), 0.5 + 0.4 * (y * 0.17).cos(), ((x + y) * 0.05).fract(), 1.0]
        })
        .collect()
}

/// Strong settings, so every kind of damage is on screen.
fn busy() -> Settings {
    let mut s = Settings { threads: 1, seed: 42, ..Settings::default() };
    s.scratches.amount = 4.0;
    s.dust.amount = 30.0;
    s.dust.hairs = 3.0;
    s.dust.hair_length = 40.0;
    s.weave.amount = 3.0;
    s.weave.rotation = 0.5;
    (s.tone.on, s.vignette.on) = (true, true);
    s.stains = Stains { on: true, amount: 2.0, size: 40.0, ..s.stains };
    s.gate = Frame { on: true, shape: Shape::Square, ..s.gate };
    s.glow = Highlights { on: true, size: 8.0, ..s.glow };
    s
}

/// Everything off.
fn off(s: &mut Settings) {
    (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (false, false, false, false);
    (s.stains.on, s.grain.on, s.tone.on, s.vignette.on) = (false, false, false, false);
    (s.gate.on, s.cadence.on, s.glow.on) = (false, false, false);
}

fn frame() -> Rect {
    Rect::new(0, 0, W, H)
}

fn whole(pic: &[[f32; 4]], time: f64, s: &Settings) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; W * H];
    render(Image { pixels: pic, rect: frame() }, &mut out, frame(), frame(), time, s);
    out
}

#[test]
fn same_frame_renders_the_same_twice() {
    let pic = picture();
    let s = busy();
    assert_eq!(whole(&pic, 7.0, &s), whole(&pic, 7.0, &s));
}

#[test]
fn order_does_not_matter() {
    let pic = picture();
    let s = busy();
    let first = whole(&pic, 500.0, &s);
    for t in [0.0, 499.0, 3.0] {
        whole(&pic, t, &s);
    }
    assert_eq!(first, whole(&pic, 500.0, &s));
}

#[test]
fn damage_changes_from_frame_to_frame() {
    let pic = picture();
    let s = busy();
    assert_ne!(whole(&pic, 1.0, &s), whole(&pic, 2.0, &s));
}

#[test]
fn tiles_match_a_whole_frame() {
    let pic = picture();
    for threads in [1, 3] {
        let s = Settings { threads, ..busy() };
        let full = whole(&pic, 12.0, &s);
        // Uneven tiles, each given only its own part of the input plus the margin.
        let m = margin(&s, frame());
        for (x, y, w, h) in [(0, 0, 37, 50), (37, 0, 123, 50), (0, 50, 100, 70), (100, 50, 60, 70), (5, 7, 1, 1)] {
            let tile = Rect::new(x, y, w, h);
            let (ix, iy) = ((x - m).max(0), (y - m).max(0));
            let (ir, ib) = ((x + w as i32 + m).min(W as i32), (y + h as i32 + m).min(H as i32));
            let irect = Rect::new(ix, iy, (ir - ix) as usize, (ib - iy) as usize);
            let ipix: Vec<[f32; 4]> = (iy..ib).flat_map(|yy| (ix..ir).map(move |xx| (xx, yy))).map(|(xx, yy)| pic[yy as usize * W + xx as usize]).collect();
            let mut out = vec![[0.0; 4]; w * h];
            render(Image { pixels: &ipix, rect: irect }, &mut out, tile, frame(), 12.0, &s);
            for (i, p) in out.iter().enumerate() {
                let (px, py) = (x as usize + i % w, y as usize + i / w);
                assert_eq!(*p, full[py * W + px], "tile at {x},{y}, pixel {px},{py}, {threads} threads");
            }
        }
    }
}

#[test]
fn a_frame_away_from_the_origin_gives_the_same_picture() {
    let pic = picture();
    let s = busy();
    let moved = Rect::new(-30, 400, W, H);
    let mut out = vec![[0.0; 4]; W * H];
    render(Image { pixels: &pic, rect: moved }, &mut out, moved, moved, 9.0, &s);
    assert_eq!(out, whole(&pic, 9.0, &s));
}

#[test]
fn everything_off_leaves_the_picture_unchanged() {
    let pic = picture();
    let mut s = busy();
    off(&mut s);
    assert_eq!(whole(&pic, 3.0, &s), pic);
}

#[test]
fn zero_amount_leaves_the_picture_unchanged() {
    let pic = picture();
    let s = Settings { amount: 0.0, ..busy() };
    assert_eq!(whole(&pic, 3.0, &s), pic);
}

#[test]
fn each_control_at_zero_leaves_the_picture_unchanged() {
    let pic = picture();
    let only = |f: &dyn Fn(&mut Settings)| {
        let mut s = busy();
        off(&mut s);
        f(&mut s);
        s
    };
    let cases: [(&str, Settings); 12] = [
        ("scratch strength", only(&|s| (s.scratches.on, s.scratches.strength) = (true, 0.0))),
        ("scratch amount", only(&|s| (s.scratches.on, s.scratches.amount) = (true, 0.0))),
        ("dust and hair amounts", only(&|s| (s.dust.on, s.dust.amount, s.dust.hairs) = (true, 0.0, 0.0))),
        ("flicker strength", only(&|s| (s.flicker.on, s.flicker.strength) = (true, 0.0))),
        ("weave amount and rotation", only(&|s| (s.weave.on, s.weave.amount, s.weave.rotation) = (true, 0.0, 0.0))),
        ("glow strength", only(&|s| (s.glow.on, s.glow.strength) = (true, 0.0))),
        ("grain strength", only(&|s| (s.grain.on, s.grain.strength) = (true, 0.0))),
        ("stain strength", only(&|s| (s.stains.on, s.stains.strength) = (true, 0.0))),
        ("stain amount", only(&|s| (s.stains.on, s.stains.amount) = (true, 0.0))),
        ("colour strengths", only(&|s| s.tone = Tone { on: true, fade: 0.0, loss: 0.0, tint: Tint::Sepia, tint_strength: 0.0 })),
        ("a film frame of the whole picture, with sharp corners", only(&|s| s.gate = Frame { on: true, shape: Shape::Whole, rounding: 0.0, softness: 0.0 })),
        ("vignette strength", only(&|s| (s.vignette.on, s.vignette.strength) = (true, 0.0))),
    ];
    for (name, s) in cases {
        assert_eq!(whole(&pic, 5.0, &s), pic, "{name}");
    }
}

#[test]
fn each_group_alone_changes_the_picture() {
    let pic = picture();
    for group in 0..10 {
        let mut s = busy();
        (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (group == 0, group == 1, group == 2, group == 3);
        (s.grain.on, s.tone.on, s.vignette.on, s.stains.on) = (group == 4, group == 5, group == 6, group == 7);
        (s.gate.on, s.glow.on) = (group == 8, group == 9);
        let changed = (0..20).any(|t| whole(&pic, f64::from(t), &s) != pic);
        assert!(changed, "group {group}");
    }
}

#[test]
fn half_size_moves_half_as_far() {
    let s = busy();
    let half = Settings { scale: 0.5, ..busy() };
    let (a, b) = (shift(&s, 4.0, 4).unwrap(), shift(&half, 4.0, 4).unwrap());
    assert!((a.dx * 0.5 - b.dx).abs() < 1e-5 && (a.dy * 0.5 - b.dy).abs() < 1e-5);
    assert_eq!(a.turn, b.turn);
}

#[test]
fn half_size_puts_the_same_marks_in_the_same_places() {
    let s = busy();
    let half = Settings { scale: 0.5, ..busy() };
    let (a, b) = (marks::marks(&s, 1000.0, 800.0, 6), marks::marks(&half, 500.0, 400.0, 6));
    assert_eq!(a.len(), b.len());
    for (a, b) in a.iter().zip(&b) {
        // Lines have endless height; compare left and right edges only.
        assert!((a.bbox[0] * 0.5 - b.bbox[0]).abs() < 1.0, "{:?} vs {:?}", a.bbox, b.bbox);
        assert!((a.bbox[2] * 0.5 - b.bbox[2]).abs() < 1.0);
        assert_eq!(a.target, b.target);
    }
}

#[test]
fn sizes_are_for_hd_either_way_up_or_cropped() {
    for (w, h, aspect, want) in [
        (1920, 1080, 1.0, 1.0),
        (1080, 1920, 1.0, 1.0),
        (1440, 1080, 1.0, 1.0),
        (1080, 1080, 1.0, 1.0),
        (1920, 800, 1.0, 1.0),
        // HDV: stored narrow, shown as HD.
        (1440, 1080, 4.0 / 3.0, 1.0),
        (3840, 2160, 1.0, 2.0),
        (3840, 1600, 1.0, 2.0),
        (4096, 2160, 1.0, 4096.0 / 1920.0),
        (960, 540, 1.0, 0.5),
    ] {
        let got = hd_scale(w, h, aspect);
        assert!((got - want).abs() < 1e-5, "{w}x{h}, pixels {aspect}: {got}");
    }
}

#[test]
fn fractional_times_stay_on_their_frame() {
    assert_eq!(frame_number(4.0), 4);
    assert_eq!(frame_number(4.5), 4);
    assert_eq!(frame_number(3.9999999), 4);
    assert_eq!(frame_number(-0.5), -1);
}

#[test]
fn scratches_last_more_than_one_frame() {
    let mut s = busy();
    (s.dust.on, s.stains.on, s.scratches.amount) = (false, false, 2.0);
    let xs = |f| marks::marks(&s, 1000.0, 800.0, f).iter().map(|m| m.bbox[0]).collect::<Vec<_>>();
    // Over 200 frames, most frames share a scratch with the frame before.
    let shared = (1..200).filter(|&f| xs(f).iter().any(|a| xs(f - 1).iter().any(|b| (a - b).abs() < 5.0))).count();
    assert!(shared > 100, "{shared}");
}

#[test]
fn average_counts_are_about_right() {
    let mut s = busy();
    (s.scratches.amount, s.dust.amount, s.dust.hairs) = (2.0, 10.0, 1.0);
    s.bursts.strength = 0.0;
    let frames = 2000;
    let (mut lines, mut specks, mut hairs, mut stains) = (0, 0, 0, 0);
    for f in 0..frames {
        for m in marks::marks(&s, 1000.0, 800.0, f) {
            match m.shape {
                marks::Shape::Line { .. } => lines += 1,
                marks::Shape::Speck { .. } => specks += 1,
                marks::Shape::Hair { .. } => hairs += 1,
                marks::Shape::Stain { .. } => stains += 1,
            }
        }
    }
    let per = |n: i32| n as f32 / frames as f32;
    assert!((1.5..2.5).contains(&per(lines)), "scratches {}", per(lines));
    assert!((8.5..11.5).contains(&per(specks)), "specks {}", per(specks));
    assert!((0.6..1.4).contains(&per(hairs)), "hairs {}", per(hairs));
    assert!((1.7..2.3).contains(&per(stains)), "stains {}", per(stains));
}

#[test]
fn scratches_match_their_amount_and_life() {
    for life in [10.0f32, 30.0, 100.0] {
        let (mut shown, mut started, mut frames) = (0, 0, 0);
        for seed in 0..100 {
            let mut s = Settings { seed, ..Settings::default() };
            s.dust.on = false;
            (s.scratches.amount, s.scratches.life, s.bursts.strength) = (2.0, life, 0.0);
            let mut before: Vec<u32> = Vec::new();
            for f in 0..3000 {
                // The phase of its bend stays the same for a scratch's whole life.
                let now: Vec<u32> = marks::marks(&s, 1000.0, 800.0, f)
                    .iter()
                    .filter_map(|m| if let marks::Shape::Line { bend, .. } = &m.shape { Some(bend[2].to_bits()) } else { None })
                    .collect();
                shown += now.len();
                started += now.iter().filter(|id| !before.contains(id)).count();
                frames += 1;
                before = now;
            }
        }
        let (on_screen, lasts) = (shown as f32 / frames as f32, shown as f32 / started as f32);
        assert!((on_screen - 2.0).abs() < 0.08, "life {life}: {on_screen} on screen, not 2");
        assert!((lasts / life - 1.0).abs() < 0.05, "life {life}: lasts {lasts}");
    }
}

/// Only grain, on a flat picture of this brightness: each pixel's change.
fn grain_on(level: f32, w: usize, h: usize, s: &Settings) -> Vec<[f32; 3]> {
    let r = Rect::new(0, 0, w, h);
    let pic = vec![[level, level, level, 1.0]; w * h];
    let mut out = pic.clone();
    render(Image { pixels: &pic, rect: r }, &mut out, r, r, 3.0, s);
    out.iter().map(|p| [p[0] - level, p[1] - level, p[2] - level]).collect()
}

fn grain_only(strength: f32, size: f32, colour: f32) -> Settings {
    let mut s = Settings { threads: 2, seed: 5, ..Settings::default() };
    off(&mut s);
    s.grain = FilmGrain { on: true, strength, size, colour };
    s
}

/// Average and standard deviation.
fn spread(v: impl Iterator<Item = f32> + Clone) -> (f32, f32) {
    let n = v.clone().count() as f32;
    let mean = v.clone().sum::<f32>() / n;
    (mean, (v.map(|x| (x - mean) * (x - mean)).sum::<f32>() / n).sqrt())
}

#[test]
fn grain_is_as_strong_as_asked_whatever_its_size_and_colour() {
    for size in [1.0, 2.0, 5.0, 10.0] {
        for colour in [0.0, 0.3, 1.0] {
            let g = grain_on(0.5, 400, 400, &grain_only(0.2, size, colour));
            for c in 0..3 {
                let (mean, sd) = spread(g.iter().map(|p| p[c]));
                assert!(mean.abs() < 0.004, "size {size}, colour {colour}: brightness moved by {mean}");
                assert!((sd / 0.04 - 1.0).abs() < 0.08, "size {size}, colour {colour}: {sd}, not 0.04");
            }
        }
    }
}

#[test]
fn grain_colour_goes_from_grey_to_separate() {
    let grey = grain_on(0.5, 200, 200, &grain_only(0.2, 2.0, 0.0));
    assert!(grey.iter().all(|p| p[0] == p[1] && p[1] == p[2]));
    let own = grain_on(0.5, 200, 200, &grain_only(0.2, 2.0, 1.0));
    let (_, apart) = spread(own.iter().map(|p| p[0] - p[1]));
    assert!((apart / (0.04 * 2f32.sqrt()) - 1.0).abs() < 0.1, "{apart}");
}

#[test]
fn grain_leaves_black_white_and_clear_alone() {
    let s = grain_only(1.0, 2.0, 0.3);
    for level in [0.0, 1.0, 4.0] {
        assert!(grain_on(level, 60, 60, &s).iter().flatten().all(|d| *d == 0.0), "{level}");
    }
    let r = Rect::new(0, 0, 60, 60);
    let clear = vec![[0.0; 4]; 3600];
    let mut out = vec![[1.0; 4]; 3600];
    render(Image { pixels: &clear, rect: r }, &mut out, r, r, 3.0, &s);
    assert_eq!(out, clear);
    // Never darker than black.
    assert!(grain_on(0.02, 60, 60, &s).iter().flatten().all(|d| *d >= -0.02 - 1e-6));
}

#[test]
fn a_small_preview_has_the_grain_of_the_full_size_made_smaller() {
    for size in [1.0, 2.0, 6.0] {
        let s = grain_only(0.2, size, 0.0);
        let full = grain_on(0.5, 400, 400, &s);
        for n in [2usize, 4] {
            let w = 400 / n;
            let shrunk: Vec<f32> = (0..w * w).map(|i| (0..n * n).map(|j| full[(i / w * n + j / n) * 400 + i % w * n + j % n][0]).sum::<f32>() / (n * n) as f32).collect();
            let preview = grain_on(0.5, w, w, &Settings { scale: 1.0 / n as f32, ..s.clone() });
            let (want, got) = (spread(shrunk.iter().copied()).1, spread(preview.iter().map(|p| p[0])).1);
            assert!((got / want - 1.0).abs() < 0.12, "size {size}, 1/{n}: {got}, not {want}");
            // And about as coarse: neighbours are nearly as alike. Fine grain comes out a little
            // finer in a preview, as its blur is less than a pixel there.
            let alike = |v: &[f32]| v.chunks(w).flat_map(|r| r.windows(2)).map(|p| p[0] * p[1]).sum::<f32>() / v.iter().map(|x| x * x).sum::<f32>();
            let (want, got) = (alike(&shrunk), alike(&preview.iter().map(|p| p[0]).collect::<Vec<_>>()));
            assert!((got - want).abs() < 0.15, "size {size}, 1/{n}: neighbours alike {got}, not {want}");
        }
    }
}

fn tone_only(fade: f32, loss: f32, tint: Tint, tint_strength: f32) -> Settings {
    let mut s = busy();
    off(&mut s);
    s.tone = Tone { on: true, fade, loss, tint, tint_strength };
    s
}

/// One pixel of a flat picture.
fn flat(px: [f32; 4], s: &Settings) -> [f32; 4] {
    whole(&vec![px; W * H], 3.0, s)[W * H / 2 + W / 2]
}

#[test]
fn full_colour_loss_is_black_and_white() {
    let s = tone_only(0.0, 1.0, Tint::Red, 0.0);
    for p in whole(&picture(), 3.0, &s) {
        assert!((p[0] - p[1]).abs() < 1e-5 && (p[1] - p[2]).abs() < 1e-5, "{p:?}");
    }
    // White, grey and black stay as they are.
    for v in [0.0, 0.5, 1.0] {
        assert!((flat([v, v, v, 1.0], &s)[0] - v).abs() < 1e-5);
    }
}

#[test]
fn fading_greys_the_blacks_and_dulls_the_whites() {
    let s = tone_only(1.0, 0.0, Tint::Red, 0.0);
    let (black, white) = (flat([0.0, 0.0, 0.0, 1.0], &s), flat([1.0; 4], &s));
    assert!((black[0] - 0.2).abs() < 1e-5 && (white[0] - 0.9).abs() < 1e-5, "{black:?} {white:?}");
}

#[test]
fn each_tint_leans_its_own_way() {
    for (tint, most, least) in [(Tint::Red, 0, 1), (Tint::Yellow, 0, 2), (Tint::Sepia, 0, 2), (Tint::Blue, 2, 0)] {
        for v in [0.0, 0.5, 1.0] {
            let p = flat([v, v, v, 1.0], &tone_only(0.0, 0.0, tint, 1.0));
            assert!(p[most] > p[least] + 0.03, "{tint:?} on {v}: {p:?}");
        }
    }
}

#[test]
fn faded_colour_keeps_to_the_alpha() {
    let s = tone_only(0.6, 0.4, Tint::Sepia, 0.7);
    let (solid, half) = (flat([0.8, 0.4, 0.2, 1.0], &s), flat([0.4, 0.2, 0.1, 0.5], &s));
    for c in 0..4 {
        assert!((solid[c] * 0.5 - half[c]).abs() < 1e-5, "{solid:?} {half:?}");
    }
    assert_eq!(flat([0.0; 4], &s), [0.0; 4]);
}

#[test]
fn a_vignette_darkens_the_corners_alike_and_not_the_middle() {
    let mut s = busy();
    off(&mut s);
    s.vignette = Vignette { on: true, strength: 0.6, size: 0.3, softness: 0.5 };
    let out = whole(&vec![[1.0; 4]; W * H], 3.0, &s);
    let at = |x: usize, y: usize| out[y * W + x][0];
    assert_eq!(at(W / 2, H / 2), 1.0);
    for (x, y) in [(0, 0), (W - 1, 0), (0, H - 1), (W - 1, H - 1)] {
        assert!((at(x, y) - 0.4).abs() < 1e-4, "{x},{y}: {}", at(x, y));
    }
    assert!(out.iter().all(|p| p[3] == 1.0));
}

#[test]
fn every_preset_can_be_drawn() {
    for name in ["light", "default", "old", "35mm", "16mm", "newsreel", "silent", "grindhouse", "super8"] {
        let s = Settings { threads: 2, ..preset(name).unwrap() };
        assert!(whole(&picture(), 3.0, &s).iter().flatten().all(|v| v.is_finite()), "{name}");
    }
    assert!(preset("nonsense").is_none());
}

/// Scratches, specks, hairs and stains on each of `frames` frames.
fn counts(s: &Settings, frames: i64) -> Vec<[f32; 4]> {
    (0..frames)
        .map(|f| {
            let mut n = [0.0; 4];
            for m in marks::marks(s, 1000.0, 800.0, f) {
                n[match m.shape {
                    marks::Shape::Line { .. } => 0,
                    marks::Shape::Speck { .. } => 1,
                    marks::Shape::Hair { .. } => 2,
                    marks::Shape::Stain { .. } => 3,
                }] += 1.0;
            }
            n
        })
        .collect()
}

#[test]
fn bursts_keep_the_average_and_gather_the_dirt() {
    let many = |strength: f32| -> Vec<[f32; 4]> {
        (0..60)
            .flat_map(|seed| {
                let mut s = Settings { seed, ..busy() };
                (s.scratches.amount, s.scratches.life, s.dust.amount, s.dust.hairs) = (2.0, 10.0, 10.0, 1.0);
                s.bursts = Bursts { strength, length: 30.0 };
                counts(&s, 1500)
            })
            .collect()
    };
    let (even, full) = (many(0.0), many(1.0));
    for (i, (want, name)) in [(2.0, "scratches"), (10.0, "specks"), (1.0, "hairs"), (2.0, "stains")].into_iter().enumerate() {
        let ((steady, a), (bursty, b)) = (spread(even.iter().map(|n| n[i])), spread(full.iter().map(|n| n[i])));
        assert!((steady / want - 1.0).abs() < 0.06 && (bursty / want - 1.0).abs() < 0.06, "{name}: {steady} even, {bursty} in bursts, not {want}");
        assert!(b > 1.2 * a, "{name}: varies by {b} in bursts, {a} even");
    }
    // They rise and fall together.
    let together = |v: &[[f32; 4]]| {
        let ((a, sa), (b, sb)) = (spread(v.iter().map(|n| n[0])), spread(v.iter().map(|n| n[1])));
        v.iter().map(|n| (n[0] - a) * (n[1] - b)).sum::<f32>() / (v.len() as f32 * sa * sb)
    };
    assert!(together(&even).abs() < 0.05 && together(&full) > 0.3, "{} {}", together(&even), together(&full));
}

#[test]
fn nothing_is_cut_off_at_the_edge_of_a_stain() {
    let mut s = busy();
    (s.scratches.on, s.dust.on, s.stains.size, s.stains.strength) = (false, false, 300.0, 1.0);
    for m in (0..300).flat_map(|f| marks::marks(&s, 1000.0, 800.0, f)) {
        let [l, t, r, b] = m.bbox;
        for i in 0..=60 {
            let p = i as f32 / 60.0;
            let (x, y) = (l + (r - l) * p, t + (b - t) * p);
            assert!([(l, y), (r, y), (x, t), (x, b)].iter().all(|&(x, y)| m.cover(x, y) == 0.0));
        }
    }
}

#[test]
fn stains_are_brown_unless_the_film_is_black_and_white() {
    let mut s = busy();
    (s.scratches.on, s.dust.on, s.tone.on) = (false, false, false);
    let colours = |s: &Settings| (0..100).flat_map(|f| marks::marks(s, 1000.0, 800.0, f)).map(|m| m.target).collect::<Vec<_>>();
    let brown = colours(&s);
    assert!(!brown.is_empty() && brown.iter().all(|c| c[0] > c[1] && c[1] > c[2] && c[0] < 0.35));
    (s.tone.on, s.tone.loss) = (true, 1.0);
    assert!(colours(&s).iter().all(|c| (c[0] - c[2]).abs() < 1e-6));
}

/// Only a film frame, sharp unless changed.
fn gate_only(shape: Shape, rounding: f32, pixel_aspect: f32) -> Settings {
    let mut s = Settings { threads: 2, pixel_aspect, ..Settings::default() };
    off(&mut s);
    s.gate = Frame { on: true, shape, rounding, softness: 0.0 };
    s
}

fn white(w: usize, h: usize, s: &Settings) -> Vec<[f32; 4]> {
    let r = Rect::new(0, 0, w, h);
    let mut out = vec![[0.0; 4]; w * h];
    render(Image { pixels: &vec![[1.0; 4]; w * h], rect: r }, &mut out, r, r, 3.0, s);
    out
}

#[test]
fn a_film_frame_has_the_shape_asked_for() {
    // Wide, upright and already right; square pixels and wide ones.
    for (w, h, shape, aspect, want) in [
        (320, 180, Shape::Academy, 1.0, (240, 180)),
        (180, 320, Shape::Academy, 1.0, (180, 135)),
        (240, 180, Shape::Academy, 1.0, (240, 180)),
        (320, 180, Shape::Square, 1.0, (180, 180)),
        (320, 180, Shape::Academy, 2.0, (120, 180)),
        (320, 180, Shape::Whole, 1.0, (320, 180)),
    ] {
        let out = white(w, h, &gate_only(shape, 0.0, aspect));
        let clear = |px: &[f32; 4]| f32::from(px[0] > 0.5);
        let across: f32 = (0..w).map(|x| clear(&out[h / 2 * w + x])).sum();
        let down: f32 = (0..h).map(|y| clear(&out[y * w + w / 2])).sum();
        assert!((across - want.0 as f32).abs() <= 1.0 && (down - want.1 as f32).abs() <= 1.0, "{shape:?} in {w}x{h}, pixels {aspect}: {across}x{down}");
        assert!(out.iter().all(|p| p[3] == 1.0));
    }
}

#[test]
fn a_film_frame_has_round_corners_and_solid_black() {
    let s = gate_only(Shape::Academy, 0.3, 1.0);
    let out = white(320, 180, &s);
    // The opening starts 40 in; its corner is black, its sides are clear.
    assert_eq!(out[41], [0.0, 0.0, 0.0, 1.0]);
    assert_eq!((out[160][0], out[90 * 320 + 41][0], out[90 * 320 + 160][0]), (1.0, 1.0, 1.0));
    // Black bars, also where the picture is clear.
    let r = Rect::new(0, 0, 320, 180);
    let mut over = vec![[0.5; 4]; 320 * 180];
    render(Image { pixels: &vec![[0.0; 4]; 320 * 180], rect: r }, &mut over, r, r, 3.0, &s);
    assert_eq!((over[90 * 320 + 5], over[90 * 320 + 160]), ([0.0, 0.0, 0.0, 1.0], [0.0; 4]));
    // Overall Amount doesn't thin it.
    assert_eq!(white(320, 180, &Settings { amount: 0.3, ..s }), out);
}

#[test]
fn dirt_lands_where_the_film_frame_shows_it() {
    let mut s = gate_only(Shape::Square, 0.0, 1.0);
    (s.dust.on, s.dust.amount, s.dust.hairs, s.dust.size, s.bursts.strength) = (true, 20.0, 0.0, 4.0, 0.0);
    let dirty = |s: &Settings| {
        let r = Rect::new(0, 0, 400, 200);
        let mut out = vec![[0.0; 4]; 400 * 200];
        let mut n = [0; 4];
        for f in 0..40 {
            render(Image { pixels: &vec![[1.0; 4]; 400 * 200], rect: r }, &mut out, r, r, f64::from(f), s);
            for (i, p) in out.iter().enumerate() {
                n[i % 400 / 100] += i32::from(p[0] < 0.9);
            }
        }
        n
    };
    let framed = dirty(&s);
    s.gate.on = false;
    let open: i32 = dirty(&s).iter().sum();
    // The bars are the outer quarters. The middle has all the dirt, on both sides.
    let inside = framed[1] + framed[2];
    assert!((inside as f32 / open as f32 - 1.0).abs() < 0.15 && framed[1] * 2 > framed[2] && framed[2] * 2 > framed[1], "{framed:?}, {open} without");
}

#[test]
fn slower_film_holds_its_frames() {
    let at = |fps: f32| Settings { cadence: Cadence { on: true, fps }, ..Settings::default() };
    let run = |s: &Settings, from: i32, to: i32, rate: f64| (from..to).map(|t| held(s, t.into(), rate) as i32).collect::<Vec<_>>();
    assert_eq!(run(&at(18.0), 0, 9, 24.0), [0, 0, 2, 3, 4, 4, 6, 7, 8]);
    assert_eq!(run(&at(16.0), 0, 7, 24.0), [0, 0, 2, 3, 3, 5, 6]);
    assert_eq!(run(&at(12.0), -4, 4, 24.0), [-4, -4, -2, -2, 0, 0, 2, 2]);
    // As fast as the clip or faster, off, or without damage: nothing is held.
    let mut off = at(18.0);
    off.cadence.on = false;
    for s in [at(24.0), at(60.0), off, Settings { amount: 0.0, ..at(18.0) }] {
        assert_eq!(held(&s, 5.25, 24.0), 5.25);
    }
}

#[test]
fn held_frames_keep_the_film_speed_at_any_clip_rate() {
    for rate in [24000.0 / 1001.0, 25.0, 30000.0 / 1001.0, 30.0, 50.0, 60.0] {
        for fps in [12.0f32, 16.0, 16.7, 18.0] {
            let s = Settings { cadence: Cadence { on: true, fps }, ..Settings::default() };
            let shown: Vec<f64> = (0..20_000).map(|t| held(&s, t.into(), rate)).collect();
            for (t, h) in shown.iter().enumerate() {
                let late = t as f64 - h;
                assert!(late >= 0.0 && late < rate / f64::from(fps), "{fps} in {rate}: frame {t} shows {h}");
                assert_eq!(held(&s, *h, rate), *h, "a held frame holds itself");
            }
            let new = 1 + shown.windows(2).filter(|w| w[0] != w[1]).count();
            let want = 20_000.0 * f64::from(fps) / rate;
            assert!((new as f64 - want).abs() <= 1.0, "{fps} in {rate}: {new} film frames, not {want}");
        }
    }
}

fn glow_only(size: f32, warmth: f32) -> Settings {
    let mut s = Settings { threads: 2, ..Settings::default() };
    off(&mut s);
    s.glow = Highlights { on: true, strength: 1.0, from: 0.7, size, warmth };
    s
}

/// A bright square in the middle of a dark picture, in a `w` by `h` frame.
fn lamp(w: usize, h: usize, half: usize, light: [f32; 4]) -> Vec<[f32; 4]> {
    let near = |v: usize, middle: usize| (middle - half..middle + half).contains(&v);
    (0..w * h).map(|i| if near(i % w, w / 2) && near(i / w, h / 2) { light } else { [0.1, 0.1, 0.1, 1.0] }).collect()
}

#[test]
fn light_spreads_around_a_lamp_and_fades_with_distance() {
    let out = whole(&lamp(W, H, 8, [1.0; 4]), 0.0, &glow_only(9.0, 0.0));
    let at = |x: usize| out[H / 2 * W + x];
    let (close, further, far) = (at(W / 2 + 12)[0], at(W / 2 + 22)[0], at(W - 1)[0]);
    assert!(close > further + 0.02 && further > 0.11, "{close} {further}");
    assert_eq!(far, 0.1, "out of reach");
    for d in 0..W / 2 {
        for c in 0..3 {
            let (l, r) = (at(W / 2 - 1 - d)[c], at(W / 2 + d)[c]);
            assert!((l - r).abs() < 0.02, "the same on both sides at {d}: {l} {r}");
        }
    }
    assert!(out.iter().flatten().all(|v| (0.0..=1.0).contains(v)), "nothing goes past white");
}

#[test]
fn only_bright_parts_glow() {
    let pic = lamp(W, H, 20, [0.69, 0.69, 0.69, 1.0]);
    assert_eq!(whole(&pic, 0.0, &glow_only(9.0, 0.5)), pic);
}

#[test]
fn warm_glow_is_red_and_cold_glow_has_the_lights_colour() {
    let near = |light: [f32; 4], warmth: f32| whole(&lamp(W, H, 8, light), 0.0, &glow_only(9.0, warmth))[H / 2 * W + W / 2 + 12];
    let [r, g, b, _] = near([1.0; 4], 0.0);
    assert!(r == g && g == b, "{r} {g} {b}");
    let [r, g, b, _] = near([1.0; 4], 1.0);
    assert!(r > g && g > b, "{r} {g} {b}");
    let [r, _, b, _] = near([0.2, 0.3, 1.0, 1.0], 0.0);
    assert!(b > r, "a blue lamp glows blue: {r} {b}");
}

#[test]
fn glow_keeps_to_the_alpha() {
    let mut pic = lamp(W, H, 8, [1.0; 4]);
    pic.iter_mut().skip(W / 2).step_by(3).for_each(|px| *px = [0.0; 4]);
    for (out, px) in whole(&pic, 0.0, &glow_only(9.0, 0.5)).iter().zip(&pic) {
        assert_eq!(out[3], px[3]);
        assert!(out[..3].iter().all(|v| *v <= px[3]), "{out:?}");
    }
}

#[test]
fn strange_values_do_not_spread() {
    let pic = lamp(W, H, 8, [1.0; 4]);
    let clean = whole(&pic, 0.0, &glow_only(9.0, 0.0));
    let mut odd = pic;
    odd[5 * W + 5] = [f32::NAN, f32::NAN, f32::NAN, 1.0];
    odd[6 * W + 5] = [f32::INFINITY, 0.0, 0.0, 1.0];
    let out = whole(&odd, 0.0, &glow_only(9.0, 0.0));
    assert!(out.iter().enumerate().filter(|(i, _)| *i != 5 * W + 5).all(|(_, px)| px.iter().all(|v| !v.is_nan())));
    assert_eq!(out[H / 2 * W + W / 2 + 12], clean[H / 2 * W + W / 2 + 12]);
}

#[test]
fn a_small_preview_glows_as_far() {
    let (w, h) = (W * 4, H * 4);
    let run = |n: usize| {
        let (w, h) = (w / n, h / n);
        let pic = lamp(w, h, 40 / n, [1.0; 4]);
        let s = Settings { scale: 1.0 / n as f32, ..glow_only(36.0, 0.0) };
        let rect = Rect::new(0, 0, w, h);
        let mut out = vec![[0.0; 4]; w * h];
        render(Image { pixels: &pic, rect }, &mut out, rect, rect, 0.0, &s);
        [50, 70, 100].map(|d| out[h / 2 * w + w / 2 + d / n][0])
    };
    let full = run(1);
    for n in [2, 4] {
        for (a, b) in full.iter().zip(run(n)) {
            assert!((a - b).abs() < 0.015, "1/{n} size: {full:?} {:?}", run(n));
        }
    }
}
