//! Runs Film Damage on PNG files, to judge the look without a host.
//!
//! The input is one PNG, or a folder of PNGs played in name order (and looped).
//! Settings come after the other arguments as `name=value`; see `set` for the names.
use damage_core::{Colour, Image, Rect, Settings, Shape, Tint, held, hd_scale, margin, preset, render};
use std::{error::Error, fs::File, io::BufWriter, path::Path};

type Res<T> = Result<T, Box<dyn Error>>;

const USAGE: &str = "damage-test anim <input> <out.png> <frames> [name=value ...]   animated PNG, 24 frames a second
damage-test seq <input> <folder> <frames> [name=value ...]     one PNG per frame
damage-test sheet <input> <out.png> <frames> [name=value ...]  frames side by side, 4 to a row
damage-test time <input> <runs> [name=value ...]

names: preset (light, old, 35mm, 16mm, newsreel, silent, grindhouse, super8, none), seed, amount, shrink (1, 2, 3...: render smaller, as a host's preview does),
  scratches, scratch.amount, scratch.width, scratch.strength, scratch.life, scratch.drift, scratch.colour,
  dust, dust.amount, dust.size, dust.hairs, dust.hair_length, dust.colour,
  stains, stains.amount, stains.size, stains.strength, stains.life, stains.colour,
  bursts.strength, bursts.length,
  flicker, flicker.strength, flicker.speed, weave, weave.amount, weave.speed, weave.rotation,
  glow, glow.strength, glow.from, glow.size, glow.warmth,
  grain, grain.strength, grain.size, grain.colour (0 to 1),
  tone, tone.fade, tone.loss, tone.tint (red, yellow, sepia, blue), tone.tint_strength,
  vignette, vignette.strength, vignette.size, vignette.softness,
  gate, gate.shape (whole, 4:3, square), gate.rounding, gate.softness,
  cadence, cadence.fps (the input counts as 24 frames a second)
  (on/off groups take 0 or 1; colours take dark, light or mixed)";

struct Pic {
    rgba: Vec<[f32; 4]>,
    w: usize,
    h: usize,
}

fn read(p: &Path) -> Res<Pic> {
    let mut d = png::Decoder::new(std::io::BufReader::new(File::open(p)?));
    d.set_transformations(png::Transformations::normalize_to_color8());
    let mut r = d.read_info()?;
    let mut buf = vec![0; r.output_buffer_size().ok_or("too large")?];
    let i = r.next_frame(&mut buf)?;
    buf.truncate(i.buffer_size());
    let n = i.color_type.samples();
    let v = |b: u8| f32::from(b) / 255.0;
    let rgba = buf
        .chunks_exact(n)
        .map(|c| match n {
            1 => [v(c[0]), v(c[0]), v(c[0]), 1.0],
            2 => [v(c[0]), v(c[0]), v(c[0]), v(c[1])],
            3 => [v(c[0]), v(c[1]), v(c[2]), 1.0],
            _ => [v(c[0]), v(c[1]), v(c[2]), v(c[3])],
        })
        .collect();
    Ok(Pic { rgba, w: i.width as usize, h: i.height as usize })
}

/// The input pictures: one file, or every PNG in a folder.
fn inputs(p: &Path) -> Res<Vec<Pic>> {
    if p.is_dir() {
        let mut names: Vec<_> = std::fs::read_dir(p)?.filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png"))).collect();
        names.sort();
        if names.is_empty() {
            return Err("no PNG files in the folder".into());
        }
        names.iter().map(|n| read(n)).collect()
    } else {
        Ok(vec![read(p)?])
    }
}

/// Average blocks of `n` by `n` pixels.
fn shrink(p: &Pic, n: usize) -> Pic {
    if n <= 1 {
        return Pic { rgba: p.rgba.clone(), w: p.w, h: p.h };
    }
    let (w, h) = (p.w / n, p.h / n);
    let rgba = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w * n, i / w * n);
            let mut sum = [0.0f32; 4];
            for yy in y..y + n {
                for px in &p.rgba[yy * p.w + x..yy * p.w + x + n] {
                    for c in 0..4 {
                        sum[c] += px[c];
                    }
                }
            }
            sum.map(|v| v / (n * n) as f32)
        })
        .collect();
    Pic { rgba, w, h }
}

fn bytes(p: &[[f32; 4]]) -> Vec<u8> {
    p.iter().flat_map(|c| [c[0], c[1], c[2]]).map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8).collect()
}

fn colour(v: &str) -> Res<Colour> {
    Ok(match v {
        "dark" => Colour::Dark,
        "light" => Colour::Light,
        "mixed" => Colour::Mixed,
        _ => return Err(format!("colour {v}: use dark, light or mixed").into()),
    })
}

fn tint(v: &str) -> Res<Tint> {
    Ok(match v {
        "red" => Tint::Red,
        "yellow" => Tint::Yellow,
        "sepia" => Tint::Sepia,
        "blue" => Tint::Blue,
        _ => return Err(format!("tint {v}: use red, yellow, sepia or blue").into()),
    })
}

fn set(s: &mut Settings, name: &str, v: &str) -> Res<()> {
    let num = || -> Res<f32> { Ok(v.parse()?) };
    let on = || -> Res<bool> { Ok(v != "0" && v != "off") };
    match name {
        "preset" => *s = Settings { scale: s.scale, threads: s.threads, ..preset(v).ok_or("presets: light, default, old, 35mm, 16mm, newsreel, silent, grindhouse, super8, none")? },
        "seed" => s.seed = v.parse()?,
        "amount" => s.amount = num()?,
        "scratches" => s.scratches.on = on()?,
        "scratch.amount" => s.scratches.amount = num()?,
        "scratch.width" => s.scratches.width = num()?,
        "scratch.strength" => s.scratches.strength = num()?,
        "scratch.life" => s.scratches.life = num()?,
        "scratch.drift" => s.scratches.drift = num()?,
        "scratch.colour" => s.scratches.colour = colour(v)?,
        "dust" => s.dust.on = on()?,
        "dust.amount" => s.dust.amount = num()?,
        "dust.size" => s.dust.size = num()?,
        "dust.hairs" => s.dust.hairs = num()?,
        "dust.hair_length" => s.dust.hair_length = num()?,
        "dust.colour" => s.dust.colour = colour(v)?,
        "stains" => s.stains.on = on()?,
        "stains.amount" => s.stains.amount = num()?,
        "stains.size" => s.stains.size = num()?,
        "stains.strength" => s.stains.strength = num()?,
        "stains.life" => s.stains.life = num()?,
        "stains.colour" => s.stains.colour = colour(v)?,
        "bursts.strength" => s.bursts.strength = num()?,
        "bursts.length" => s.bursts.length = num()?,
        "flicker" => s.flicker.on = on()?,
        "flicker.strength" => s.flicker.strength = num()?,
        "flicker.speed" => s.flicker.speed = num()?,
        "weave" => s.weave.on = on()?,
        "weave.amount" => s.weave.amount = num()?,
        "weave.speed" => s.weave.speed = num()?,
        "weave.rotation" => s.weave.rotation = num()?,
        "glow" => s.glow.on = on()?,
        "glow.strength" => s.glow.strength = num()?,
        "glow.from" => s.glow.from = num()?,
        "glow.size" => s.glow.size = num()?,
        "glow.warmth" => s.glow.warmth = num()?,
        "grain" => s.grain.on = on()?,
        "grain.strength" => s.grain.strength = num()?,
        "grain.size" => s.grain.size = num()?,
        "grain.colour" => s.grain.colour = num()?,
        "tone" => s.tone.on = on()?,
        "tone.fade" => s.tone.fade = num()?,
        "tone.loss" => s.tone.loss = num()?,
        "tone.tint" => s.tone.tint = tint(v)?,
        "tone.tint_strength" => s.tone.tint_strength = num()?,
        "vignette" => s.vignette.on = on()?,
        "vignette.strength" => s.vignette.strength = num()?,
        "vignette.size" => s.vignette.size = num()?,
        "vignette.softness" => s.vignette.softness = num()?,
        "gate" => s.gate.on = on()?,
        "gate.shape" => {
            s.gate.shape = match v {
                "whole" => Shape::Whole,
                "4:3" => Shape::Academy,
                "square" => Shape::Square,
                _ => return Err(format!("{name}: whole, 4:3 or square, not {v}").into()),
            }
        }
        "gate.rounding" => s.gate.rounding = num()?,
        "cadence" => s.cadence.on = on()?,
        "cadence.fps" => s.cadence.fps = num()?,
        "gate.softness" => s.gate.softness = num()?,
        _ => return Err(format!("unknown setting {name}\n\n{USAGE}").into()),
    }
    Ok(())
}

/// Settings from `name=value` arguments, and how much to shrink the input.
fn settings(args: &[String]) -> Res<(Settings, usize)> {
    let mut s = Settings::default();
    let mut n = 1;
    for a in args {
        let (k, v) = a.split_once('=').ok_or_else(|| format!("expected name=value, got {a}"))?;
        if k == "shrink" {
            n = v.parse::<usize>()?.max(1);
            s.scale = 1.0 / n as f32;
        } else {
            set(&mut s, k, v)?;
        }
    }
    Ok((s, n))
}

/// Frame `f`, damaged, from the inputs played in a loop.
fn damaged(pics: &[Pic], f: usize, s: &Settings) -> (Vec<[f32; 4]>, usize, usize) {
    let f = held(s, f as f64, 24.0) as usize;
    let p = &pics[f % pics.len()];
    let rect = Rect::new(0, 0, p.w, p.h);
    let mut out = vec![[0.0; 4]; p.w * p.h];
    render(Image { pixels: &p.rgba, rect }, &mut out, rect, rect, f as f64, s);
    (out, p.w, p.h)
}

fn load(input: &str, args: &[String]) -> Res<(Vec<Pic>, Settings)> {
    let (mut s, n) = settings(args)?;
    let pics = inputs(Path::new(input))?;
    // as the plug-in does
    s.scale *= pics.first().map_or(1.0, |p| hd_scale(p.w, p.h, 1.0));
    let pics = pics.iter().map(|p| shrink(p, n)).collect();
    Ok((pics, s))
}

fn anim(input: &str, out: &str, frames: usize, args: &[String]) -> Res<()> {
    let (pics, s) = load(input, args)?;
    let (w, h) = (pics[0].w, pics[0].h);
    let mut e = png::Encoder::new(BufWriter::new(File::create(out)?), w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_animated(frames as u32, 0)?;
    e.set_frame_delay(1, 24)?;
    let mut wr = e.write_header()?;
    for f in 0..frames {
        let (img, fw, fh) = damaged(&pics, f, &s);
        if (fw, fh) != (w, h) {
            return Err("all input pictures must be the same size".into());
        }
        wr.write_image_data(&bytes(&img))?;
    }
    wr.finish()?;
    Ok(())
}

fn write(path: &Path, w: usize, h: usize, data: &[u8]) -> Res<()> {
    let mut e = png::Encoder::new(BufWriter::new(File::create(path)?), w as u32, h as u32);
    e.set_color(png::ColorType::Rgb);
    Ok(e.write_header()?.write_image_data(data)?)
}

fn seq(input: &str, dir: &str, frames: usize, args: &[String]) -> Res<()> {
    let (pics, s) = load(input, args)?;
    std::fs::create_dir_all(dir)?;
    for f in 0..frames {
        let (img, w, h) = damaged(&pics, f, &s);
        write(&Path::new(dir).join(format!("{f:04}.png")), w, h, &bytes(&img))?;
    }
    Ok(())
}

fn sheet(input: &str, out: &str, frames: usize, args: &[String]) -> Res<()> {
    let (pics, s) = load(input, args)?;
    let (w, h) = (pics[0].w, pics[0].h);
    let (cols, gap) = (4.min(frames.max(1)), 4);
    let rows = frames.div_ceil(cols);
    let (sw, sh) = (cols * (w + gap) - gap, rows * (h + gap) - gap);
    let mut all = vec![[1.0f32, 1.0, 1.0, 1.0]; sw * sh];
    for f in 0..frames {
        let (img, fw, _) = damaged(&pics, f, &s);
        let (ox, oy) = (f % cols * (w + gap), f / cols * (h + gap));
        for (y, row) in img.chunks_exact(fw).enumerate().take(h) {
            all[(oy + y) * sw + ox..][..w].copy_from_slice(&row[..w]);
        }
    }
    write(Path::new(out), sw, sh, &bytes(&all))
}

fn time(input: &str, runs: usize, args: &[String]) -> Res<()> {
    let (pics, s) = load(input, args)?;
    let mut all: Vec<_> = (0..runs.max(1))
        .map(|f| {
            let t = std::time::Instant::now();
            damaged(&pics, f, &s);
            t.elapsed()
        })
        .collect();
    all.sort();
    let p = &pics[0];
    println!("{}x{}, {} runs, {} threads: median {:.1?}, best {:.1?}, worst {:.1?}, margin {} px", p.w, p.h, all.len(), s.threads, all[all.len() / 2], all[0], all[all.len() - 1], margin(&s, Rect::new(0, 0, p.w, p.h)));
    Ok(())
}

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let rest = |i: usize| a.get(i..).unwrap_or_default();
    match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["anim", i, o, n, ..] => anim(i, o, n.parse()?, rest(4)),
        ["seq", i, o, n, ..] => seq(i, o, n.parse()?, rest(4)),
        ["sheet", i, o, n, ..] => sheet(i, o, n.parse()?, rest(4)),
        ["time", i, n, ..] => time(i, n.parse()?, rest(3)),
        _ => Err(USAGE.into()),
    }
}
