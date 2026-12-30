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
    s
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
    (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (false, false, false, false);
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
        (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (false, false, false, false);
        f(&mut s);
        s
    };
    let cases: [(&str, Settings); 5] = [
        ("scratch strength", only(&|s| (s.scratches.on, s.scratches.strength) = (true, 0.0))),
        ("scratch amount", only(&|s| (s.scratches.on, s.scratches.amount) = (true, 0.0))),
        ("dust and hair amounts", only(&|s| (s.dust.on, s.dust.amount, s.dust.hairs) = (true, 0.0, 0.0))),
        ("flicker strength", only(&|s| (s.flicker.on, s.flicker.strength) = (true, 0.0))),
        ("weave amount and rotation", only(&|s| (s.weave.on, s.weave.amount, s.weave.rotation) = (true, 0.0, 0.0))),
    ];
    for (name, s) in cases {
        assert_eq!(whole(&pic, 5.0, &s), pic, "{name}");
    }
}

#[test]
fn each_group_alone_changes_the_picture() {
    let pic = picture();
    for group in 0..4 {
        let mut s = busy();
        (s.scratches.on, s.dust.on, s.flicker.on, s.weave.on) = (group == 0, group == 1, group == 2, group == 3);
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
fn fractional_times_stay_on_their_frame() {
    assert_eq!(frame_number(4.0), 4);
    assert_eq!(frame_number(4.5), 4);
    assert_eq!(frame_number(3.9999999), 4);
    assert_eq!(frame_number(-0.5), -1);
}

#[test]
fn scratches_last_more_than_one_frame() {
    let mut s = busy();
    (s.dust.on, s.scratches.amount) = (false, 2.0);
    let xs = |f| marks::marks(&s, 1000.0, 800.0, f).iter().map(|m| m.bbox[0]).collect::<Vec<_>>();
    // Over 200 frames, most frames share a scratch with the frame before.
    let shared = (1..200).filter(|&f| xs(f).iter().any(|a| xs(f - 1).iter().any(|b| (a - b).abs() < 5.0))).count();
    assert!(shared > 100, "{shared}");
}

#[test]
fn average_counts_are_about_right() {
    let mut s = busy();
    (s.scratches.amount, s.dust.amount, s.dust.hairs) = (2.0, 10.0, 1.0);
    let frames = 2000;
    let (mut lines, mut specks, mut hairs) = (0, 0, 0);
    for f in 0..frames {
        for m in marks::marks(&s, 1000.0, 800.0, f) {
            match m.shape {
                marks::Shape::Line { .. } => lines += 1,
                marks::Shape::Speck { .. } => specks += 1,
                marks::Shape::Hair { .. } => hairs += 1,
            }
        }
    }
    let per = |n: i32| n as f32 / frames as f32;
    assert!((1.5..2.5).contains(&per(lines)), "scratches {}", per(lines));
    assert!((8.5..11.5).contains(&per(specks)), "specks {}", per(specks));
    assert!((0.6..1.4).contains(&per(hairs)), "hairs {}", per(hairs));
}
