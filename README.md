# Film Damage

Makes clean footage look like a worn film print: vertical scratches, dust and hairs, stains, flicker, gate weave, glowing
highlights, grain, faded colour, dark corners, and the old 4:3 frame and slower speed.
Everything random comes from the seed, the frame number and the position, so any frame renders the same, in any
order, whole or in tiles.

- `damage-core`: the picture maths. No plugin code, no `unsafe`, no dependencies.
- `damage-test`: runs it on PNG files, to judge the look without a host.
- `damage-ofx`: the OpenFX filter, **Film Damage** in the Stylize group. Float RGBA, renders in tiles and at
  reduced preview sizes. Its OpenFX bindings (`ffi.rs`) come from green-key.

Licence: MIT OR Apache-2.0, at your choice; borrowed parts are listed in `ATTRIBUTION.md`. MLT's `oldfilm` module and frei0r were looked at for the look only; no code was taken.

The plugin id is `com.nangtani.FilmDamage`. Saved projects refer to it, so it must not change.

```sh
./build.sh          # dist/FilmDamage.ofx.bundle, for Windows or Linux
cargo test --release
# input: one PNG, or a folder of PNGs played in a loop
cargo run --release -p damage-test -- anim ../ai-key/test-data/clip clip.png 72 preset=old   # animated PNG, 24 a second
cargo run --release -p damage-test -- sheet picture.png sheet.png 8 dust.amount=20           # 8 frames side by side
cargo run --release -p damage-test -- seq picture.png frames 48 shrink=2                      # one PNG per frame, half size
cargo run --release -p damage-test -- time picture.png 20
```

The plug-in's **Preset** menu (Light, Default, Old, Clean 35mm, 16mm Documentary, Newsreel, 1920s Silent,
Grindhouse, Super 8) fills in every control except Seed and Overall Amount, then goes
back to "Choose a preset", so the same one can be picked again. They are the presets of `damage-core`.

Run `damage-test` with no arguments for every setting name. Presets: `light`, `default`, `old`, `35mm`, `16mm`,
`newsreel`, `silent`, `grindhouse`, `super8`, `none`.
Sizes are in pixels of an HD picture (1920 x 1080, either way up) and grow or shrink with the picture, so a
preset looks the same in 4K. `shrink=2` renders at half size, as a host's preview does.

The test clip comes from YouTube and is for private testing only.
