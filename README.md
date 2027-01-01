# Worn Reel

An OpenFX plug-in that makes clean footage look like a worn film print. It adds scratches, dust and hairs, stains,
flicker, gate weave, glowing highlights, grain, faded colour and dark corners. It can also add the old 4:3 film frame
and the stutter of a slower film speed.

![A sea cliff before and after: faded, grainy colour in a black frame with round corners, with a hair in the sky](docs/super8.jpg)
*The Super 8 preset. Photo: [Jonathan Borba](https://unsplash.com/photos/people-stand-on-a-rugged-cliff-overlooking-the-ocean-waves-mdBw32Kju0k), Inishmore, Ireland.*

![A steam train at night before and after: reddened colour, specks of dirt and a long scratch](docs/grindhouse.jpg)
*The Grindhouse preset. Photo: [Peaky_82](https://unsplash.com/photos/steam-locomotive-at-redfern-station-8DUD8IA5WUI), Redfern, Australia.*

It works in programs that host OpenFX effects, on Windows and Linux. There is no macOS build. It runs on the
processor, so it needs no particular graphics card.

## Install

Download the file for your system from the
[latest release](https://github.com/daxzio/worn-reel/releases/latest) and unpack it, or build it yourself (see below).
Then close your video program and copy the whole `WornReel.ofx.bundle` folder to:

- **Windows:** `C:\Program Files\Common Files\OFX\Plugins`
- **Linux:** `/usr/OFX/Plugins`

To try it without installing, set the environment variable `OFX_PLUGIN_PATH` to the folder that holds the bundle.

## Use

Add **Worn Reel** to a clip, from the **Stylize** group, and pick a **Preset**:

| Preset | Look |
| --- | --- |
| Light | A print that has been run a few times |
| Default | Moderate wear, a starting point for your own look |
| Old | A very old reel |
| Clean 35mm | A clean cinema print |
| 16mm Documentary | A 16mm documentary |
| Newsreel | 1940s black and white |
| 1920s Silent | Black and white, 4:3 frame, 16 frames a second |
| Grindhouse | A battered 1970s colour print |
| Super 8 | A home movie, 4:3 frame, 18 frames a second |

A preset fills in every control except **Seed** and **Overall Amount**. Changing one of them afterwards puts the menu
back to "Choose a preset", so you can pick the same one again. FilmCraft does not do that for sliders: there, pick
another preset first. Every kind of damage has its own group of controls below it.

- **Overall Amount** scales all the damage at once, but not the film frame or film speed.
- **Seed** gives a different, equally random version. The damage follows the clip's own frame numbers, so two clips
  that both start at frame 0 get the same dirt: change the seed on one of them.
- **Sizes** are in pixels of an HD picture (1920 x 1080, either way up) and grow or shrink with the picture, so a
  preset looks the same in 4K.

The same frame always comes out the same, however often and in whatever order it is rendered.

### Where it has been tested

- **Natron 2.5** and **DaVinci Resolve 21.2** (free version), on Windows.
- **[FilmCraft](https://github.com/storytold/filmcraft)**, on Windows and Linux, in a development version with
  OpenFX support.

In Resolve, put **Super 8** and **1920s Silent** straight on the clips. On an adjustment clip or a compound clip the
damage steps at the film's speed but the picture does not, because Resolve gives an effect only the current picture
there.

## Build

You need a recent stable [Rust](https://rustup.rs). On Windows, run this in Git Bash:

```sh
./build.sh              # makes dist/WornReel.ofx.bundle
cargo test --release
```

The code is in three parts:

- `damage-core`: the picture maths, with no dependencies and no `unsafe`.
- `damage-ofx`: the OpenFX plug-in.
- `damage-test`: runs the same maths on PNG files, to judge a look without a video program.

```sh
# The input is one PNG, or a folder of PNGs played in a loop.
cargo run --release -p damage-test -- sheet picture.png sheet.png 8 preset=old      # 8 frames side by side
cargo run --release -p damage-test -- anim picture.png anim.png 72 preset=super8    # animated PNG, 24 frames a second
cargo run --release -p damage-test -- seq picture.png frames 48 dust.amount=20      # one PNG per frame, in the folder frames
cargo run --release -p damage-test -- time picture.png 20                           # how long a frame takes
```

Run it with no arguments for every setting name. `shrink=2` renders at half size, as a video program's preview does.

The plug-in's id is `com.nangtani.WornReel`. Saved projects refer to it, so it must not change.

## Licence

MIT OR Apache-2.0, at your choice: see `LICENSE-MIT` and `LICENSE-APACHE`. Borrowed parts are listed in
`ATTRIBUTION.md`. MLT's `oldfilm` module and frei0r were looked at for the look only; no code was taken from them.

The pictures in `docs` are made from photos under the [Unsplash licence](https://unsplash.com/license) instead.
