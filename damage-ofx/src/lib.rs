//! Worn Reel as an OpenFX filter. The damage itself is in `damage-core`; this turns the host's
//! images and settings into its terms.
//!
//! Images are float RGBA, bottom row first, with rows found through `OfxImagePropRowBytes`, which
//! may be padded or negative. `damage-core` counts rows from the top, so rows are turned over on
//! the way in and out. The filter renders in tiles and asks for a little more input than it draws,
//! as gate weave moves the picture and highlights glow.

#[allow(clippy::missing_safety_doc)]
mod ffi;

use damage_core::{Colour, Image, Rect, Settings, Shape, Tint};
use ffi::*;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicPtr, Ordering};

static HOST: AtomicPtr<OfxHost> = AtomicPtr::new(null_mut());
static SUITES: OnceLock<Suites> = OnceLock::new();

// ---- controls --------------------------------------------------------------------------------

const COLOURS: [Colour; 3] = [Colour::Dark, Colour::Light, Colour::Mixed];
const COLOUR_NAMES: [&CStr; 3] = [c"Dark", c"Light", c"Mixed"];
const TINTS: [Tint; 4] = [Tint::Red, Tint::Yellow, Tint::Sepia, Tint::Blue];
const TINT_NAMES: [&CStr; 4] = [c"Faded Red", c"Yellowed", c"Sepia", c"Cold Blue"];
const SHAPES: [Shape; 3] = [Shape::Whole, Shape::Academy, Shape::Square];
const SHAPE_NAMES: [&CStr; 3] = [c"Whole Picture", c"4:3", c"Square"];

/// The Preset menu: what it shows, and the name in `damage-core`. The first entry of the menu,
/// before these, is [`NO_PRESET`].
const PRESETS: [(&CStr, &str); 9] = [
    (c"Light", "light"),
    (c"Default", "default"),
    (c"Old", "old"),
    (c"Clean 35mm", "35mm"),
    (c"16mm Documentary", "16mm"),
    (c"Newsreel", "newsreel"),
    (c"1920s Silent", "silent"),
    (c"Grindhouse", "grindhouse"),
    (c"Super 8", "super8"),
];
const NO_PRESET: &CStr = c"Choose a preset";

enum Kind {
    Group,
    /// Fills in the sliders when the user picks something, and goes back to [`NO_PRESET`] when one
    /// of them is changed. Not every host tells of each change, so it can name a preset that was
    /// adjusted: only the sliders count when drawing.
    Preset,
    Seed,
    /// A slider. `unit` is the shown value for 1 in `damage-core` (100 for a percentage).
    /// `animates` is whether it can be keyframed.
    Num { min: f64, max: f64, unit: f64, animates: bool, get: fn(&Settings) -> f32, set: fn(&mut Settings, f32) },
    Switch { get: fn(&Settings) -> bool, set: fn(&mut Settings, bool) },
    /// A menu. `get` and `set` count its entries from 0.
    Menu { names: &'static [&'static CStr], get: fn(&Settings) -> usize, set: fn(&mut Settings, usize) },
}

struct Control {
    id: &'static CStr,
    label: &'static CStr,
    hint: &'static CStr,
    /// The group it is shown in, or empty.
    group: &'static CStr,
    kind: Kind,
}

/// A slider. `fixed` in front makes one that can't be keyframed: for settings that scale the time
/// since frame 0, where a small change would jump to a different moment.
macro_rules! num {
    (@ $animates:literal, $id:literal, $label:literal, $hint:literal, $group:literal, $min:expr, $max:expr, $unit:expr, $($f:ident).+) => {
        Control {
            id: $id,
            label: $label,
            hint: $hint,
            group: $group,
            kind: Kind::Num { min: $min, max: $max, unit: $unit, animates: $animates, get: |s| s.$($f).+, set: |s, v| s.$($f).+ = v },
        }
    };
    (fixed $($rest:tt)+) => { num!(@ false, $($rest)+) };
    ($($rest:tt)+) => { num!(@ true, $($rest)+) };
}

macro_rules! switch {
    ($id:literal, $label:literal, $hint:literal, $group:literal, $($f:ident).+) => {
        Control { id: $id, label: $label, hint: $hint, group: $group, kind: Kind::Switch { get: |s| s.$($f).+, set: |s, v| s.$($f).+ = v } }
    };
}

macro_rules! colour {
    ($id:literal, $group:literal, $($f:ident).+) => {
        Control {
            id: $id,
            label: c"Colour",
            hint: c"Dark is dirt on the print, light is dirt on the negative, mixed is both",
            group: $group,
            kind: Kind::Menu { names: &COLOUR_NAMES, get: |s| entry(&COLOURS, s.$($f).+), set: |s, i| s.$($f).+ = COLOURS[i] },
        }
    };
}

/// Where `v` is in a menu's values.
fn entry<T: PartialEq>(values: &[T], v: T) -> usize {
    values.iter().position(|x| *x == v).unwrap_or(0)
}

const fn group(id: &'static CStr, label: &'static CStr) -> Control {
    Control { id, label, hint: c"", group: c"", kind: Kind::Group }
}

/// Every control, in the order shown. Sizes are in pixels of an HD picture. Defaults come
/// from `damage-core`.
const CONTROLS: [Control; 67] = [
    Control {
        id: c"preset",
        label: c"Preset",
        hint: c"Sets every control in the groups below; Seed and Overall Amount stay as they are",
        group: c"",
        kind: Kind::Preset,
    },
    Control { id: c"seed", label: c"Seed", hint: c"Change it for a different, equally random version", group: c"", kind: Kind::Seed },
    num!(c"amount", c"Overall Amount", c"Scales every kind of damage at once, but not the Film Frame or Film Speed; 0 leaves the picture unchanged", c"", 0.0, 100.0, 100.0, amount),
    group(c"scratches", c"Scratches"),
    switch!(c"scratchesOn", c"Scratches", c"Thin vertical lines that come and go", c"scratches", scratches.on),
    num!(c"scratchAmount", c"Amount", c"How many are on screen, on average", c"scratches", 0.0, 20.0, 1.0, scratches.amount),
    num!(c"scratchWidth", c"Width", c"How wide a typical scratch is, in pixels of an HD picture", c"scratches", 0.5, 10.0, 1.0, scratches.width),
    num!(c"scratchStrength", c"Strength", c"How strongly a scratch shows", c"scratches", 0.0, 100.0, 100.0, scratches.strength),
    num!(fixed c"scratchLife", c"Life", c"How many frames one lasts, on average", c"scratches", 1.0, 500.0, 1.0, scratches.life),
    num!(c"scratchDrift", c"Drift", c"How far one wanders sideways over its life, in pixels of an HD picture", c"scratches", 0.0, 200.0, 1.0, scratches.drift),
    colour!(c"scratchColour", c"scratches", scratches.colour),
    group(c"dust", c"Dust and Hairs"),
    switch!(c"dustOn", c"Dust and Hairs", c"Specks that last one frame and hairs that stay a few", c"dust", dust.on),
    num!(c"dustAmount", c"Dust Amount", c"Specks on each frame, on average", c"dust", 0.0, 200.0, 1.0, dust.amount),
    num!(c"dustSize", c"Dust Size", c"Size of a typical speck, in pixels of an HD picture; a few are much bigger", c"dust", 0.5, 30.0, 1.0, dust.size),
    num!(c"hairAmount", c"Hair Amount", c"Hairs on screen, on average", c"dust", 0.0, 10.0, 1.0, dust.hairs),
    num!(c"hairLength", c"Hair Length", c"Length of a typical hair, in pixels of an HD picture", c"dust", 5.0, 500.0, 1.0, dust.hair_length),
    colour!(c"dustColour", c"dust", dust.colour),
    group(c"stains", c"Stains"),
    switch!(c"stainsOn", c"Stains", c"Large see-through patches, such as dried water or mildew", c"stains", stains.on),
    num!(c"stainAmount", c"Amount", c"How many are on screen, on average", c"stains", 0.0, 10.0, 1.0, stains.amount),
    num!(c"stainSize", c"Size", c"Size of a typical stain, in pixels of an HD picture", c"stains", 10.0, 1000.0, 1.0, stains.size),
    num!(c"stainStrength", c"Strength", c"How strongly a stain shows", c"stains", 0.0, 100.0, 100.0, stains.strength),
    num!(fixed c"stainLife", c"Life", c"How many frames one lasts, on average", c"stains", 1.0, 100.0, 1.0, stains.life),
    Control {
        id: c"stainColour",
        label: c"Colour",
        hint: c"Dark is black to brown, light is bleached, mixed is both",
        group: c"stains",
        kind: Kind::Menu { names: &COLOUR_NAMES, get: |s| entry(&COLOURS, s.stains.colour), set: |s, i| s.stains.colour = COLOURS[i] },
    },
    group(c"bursts", c"Dirt Bursts"),
    num!(c"burstStrength", c"Strength", c"0 is equally dirty all along, 100 mostly clean with dirty bursts; the average stays the same", c"bursts", 0.0, 100.0, 100.0, bursts.strength),
    num!(fixed c"burstLength", c"Length", c"Frames from one stretch to the next", c"bursts", 2.0, 500.0, 1.0, bursts.length),
    group(c"flicker", c"Flicker"),
    switch!(c"flickerOn", c"Flicker", c"The brightness pumps from frame to frame", c"flicker", flicker.on),
    num!(c"flickerStrength", c"Strength", c"How far the brightness swings", c"flicker", 0.0, 100.0, 100.0, flicker.strength),
    num!(fixed c"flickerSpeed", c"Speed", c"How fast the slow swings are; 1 is normal", c"flicker", 0.1, 10.0, 1.0, flicker.speed),
    group(c"weave", c"Gate Weave"),
    switch!(c"weaveOn", c"Gate Weave", c"The picture drifts as if the film sat loose in the gate", c"weave", weave.on),
    num!(c"weaveAmount", c"Amount", c"How far the picture moves, in pixels of an HD picture", c"weave", 0.0, 30.0, 1.0, weave.amount),
    num!(fixed c"weaveSpeed", c"Speed", c"How fast it drifts; 1 is normal", c"weave", 0.1, 10.0, 1.0, weave.speed),
    num!(c"weaveRotation", c"Rotation", c"How far the picture turns, in degrees", c"weave", 0.0, 2.0, 1.0, weave.rotation),
    group(c"glow", c"Highlight Glow"),
    switch!(c"glowOn", c"Highlight Glow", c"Light spreads from the bright parts of the picture, as it does inside film", c"glow", glow.on),
    num!(c"glowStrength", c"Strength", c"How strong the glow is", c"glow", 0.0, 100.0, 100.0, glow.strength),
    num!(c"glowFrom", c"Brightness From", c"Only what is brighter than this glows; 100 is white", c"glow", 0.0, 95.0, 100.0, glow.from),
    num!(c"glowSize", c"Size", c"How far the light spreads, in pixels of an HD picture", c"glow", 3.0, 200.0, 1.0, glow.size),
    num!(c"glowWarmth", c"Warmth", c"0 glows in the light's own colour, 100 in red", c"glow", 0.0, 100.0, 100.0, glow.warmth),
    group(c"grain", c"Grain"),
    switch!(c"grainOn", c"Grain", c"Film grain, new on every frame; dirt and scratches lie on top of it", c"grain", grain.on),
    num!(c"grainStrength", c"Strength", c"How strong the grain is; it is strongest in the mid greys", c"grain", 0.0, 100.0, 100.0, grain.strength),
    num!(c"grainSize", c"Size", c"Size of a grain, in pixels of an HD picture", c"grain", 1.0, 10.0, 1.0, grain.size),
    num!(c"grainColour", c"Colour", c"0 is grey grain, 100 a different grain in red, green and blue", c"grain", 0.0, 100.0, 100.0, grain.colour),
    group(c"tone", c"Faded Colour"),
    switch!(c"toneOn", c"Faded Colour", c"Colour that has faded with age", c"tone", tone.on),
    num!(c"fade", c"Fade", c"Greyer blacks and duller whites", c"tone", 0.0, 100.0, 100.0, tone.fade),
    num!(c"colourLoss", c"Colour Loss", c"100 is black and white", c"tone", 0.0, 100.0, 100.0, tone.loss),
    Control {
        id: c"tint",
        label: c"Tint",
        hint: c"What the colour has turned to",
        group: c"tone",
        kind: Kind::Menu { names: &TINT_NAMES, get: |s| entry(&TINTS, s.tone.tint), set: |s, i| s.tone.tint = TINTS[i] },
    },
    num!(c"tintStrength", c"Tint Strength", c"How far the colour has turned", c"tone", 0.0, 100.0, 100.0, tone.tint_strength),
    group(c"vignette", c"Vignette"),
    switch!(c"vignetteOn", c"Vignette", c"Darker corners, as from a projector", c"vignette", vignette.on),
    num!(c"vignetteStrength", c"Strength", c"How dark the corners get", c"vignette", 0.0, 100.0, 100.0, vignette.strength),
    num!(c"vignetteSize", c"Size", c"How far out it starts: 0 is the middle, 100 the corners", c"vignette", 0.0, 100.0, 100.0, vignette.size),
    num!(c"vignetteSoftness", c"Softness", c"How slowly it gets darker", c"vignette", 1.0, 100.0, 100.0, vignette.softness),
    group(c"gate", c"Film Frame"),
    switch!(c"gateOn", c"Film Frame", c"Black around the picture, in the shape of an old film frame", c"gate", gate.on),
    Control {
        id: c"gateShape",
        label: c"Shape",
        hint: c"4:3 is the shape of silent, 16mm and home movie film; Whole Picture only changes the edges",
        group: c"gate",
        kind: Kind::Menu { names: &SHAPE_NAMES, get: |s| entry(&SHAPES, s.gate.shape), set: |s, i| s.gate.shape = SHAPES[i] },
    },
    num!(c"gateRounding", c"Rounding", c"How round the corners are", c"gate", 0.0, 100.0, 100.0, gate.rounding),
    num!(c"gateSoftness", c"Softness", c"How blurred the edge is", c"gate", 0.0, 100.0, 100.0, gate.softness),
    group(c"cadence", c"Film Speed"),
    switch!(c"cadenceOn", c"Film Speed", c"Holds each film frame until the next is due, for the stutter of slow film", c"cadence", cadence.on),
    num!(fixed c"cadenceFps", c"Frames a Second", c"18 for home movies, 16 for silent film; no effect from the clip's own speed up", c"cadence", 1.0, 60.0, 1.0, cadence.fps),
];

fn controls() -> impl Iterator<Item = &'static Control> {
    CONTROLS.iter()
}

/// A shown default, without the noise of the f32 to f64 conversion.
fn shown(v: f32, unit: f64) -> f64 {
    (f64::from(v) * unit * 1e4).round() / 1e4
}

// ---- exports ---------------------------------------------------------------------------------

struct Plug(OfxPlugin);
// SAFETY: the table is never changed and only points to 'static data.
unsafe impl Sync for Plug {}

static PLUGIN: Plug = Plug(OfxPlugin {
    plugin_api: c"OfxImageEffectPluginAPI".as_ptr(),
    api_version: 1,
    // Saved projects refer to this id: settle it before sharing the plugin.
    plugin_identifier: c"com.nangtani.WornReel".as_ptr(),
    version_major: 0,
    version_minor: 1,
    set_host,
    main_entry,
});

#[unsafe(no_mangle)]
pub extern "C" fn OfxGetNumberOfPlugins() -> c_int {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn OfxGetPlugin(nth: c_int) -> *mut OfxPlugin {
    if nth == 0 { (&raw const PLUGIN.0).cast_mut() } else { null_mut() }
}

unsafe extern "C" fn set_host(host: *mut OfxHost) {
    HOST.store(host, Ordering::SeqCst);
}

unsafe extern "C" fn main_entry(action: *const c_char, handle: *const c_void, in_args: Props, out_args: Props) -> Status {
    // A panic must not reach the host.
    catch_unwind(AssertUnwindSafe(|| {
        if action.is_null() {
            return FAILED;
        }
        // SAFETY: the host passes a C string, and handles and property sets that belong to the action.
        unsafe {
            let action = CStr::from_ptr(action).to_bytes();
            if action == b"OfxActionLoad" {
                let Some(s) = Suites::fetch(HOST.load(Ordering::SeqCst)) else { return ERR_UNSUPPORTED };
                let _ = SUITES.set(s);
                return OK;
            }
            let Some(s) = SUITES.get() else { return FAILED };
            let effect = handle.cast_mut();
            match action {
                b"OfxActionDescribe" => describe(s, effect),
                b"OfxImageEffectActionDescribeInContext" => describe_in_context(s, effect),
                // Resolve does not start an effect that answers "reply default" here.
                b"OfxActionCreateInstance" => OK,
                // The damage changes on every frame, even over a still. Without this a host may draw
                // one frame and reuse it (Natron does).
                b"OfxImageEffectActionGetClipPreferences" => {
                    s.set_int(out_args, c"OfxImageEffectFrameVarying", 0, 1);
                    OK
                }
                b"OfxActionInstanceChanged" => changed(s, effect, in_args),
                b"OfxImageEffectActionGetRegionsOfInterest" => regions_of_interest(s, effect, in_args, out_args),
                b"OfxImageEffectActionGetFramesNeeded" => frames_needed(s, effect, in_args, out_args),
                b"OfxImageEffectActionIsIdentity" => is_identity(s, effect, in_args, out_args),
                b"OfxImageEffectActionRender" => render(s, effect, in_args).unwrap_or(FAILED),
                _ => REPLY_DEFAULT,
            }
        }
    }))
    .unwrap_or(FAILED)
}

// ---- description -----------------------------------------------------------------------------

unsafe fn describe(s: &Suites, effect: Effect) -> Status {
    unsafe {
        let mut p = null_mut();
        if (s.fx.get_property_set)(effect, &mut p) != OK {
            return FAILED;
        }
        s.set_str(p, c"OfxPropLabel", 0, c"Worn Reel");
        s.set_str(p, c"OfxImageEffectPluginPropGrouping", 0, c"Stylize");
        s.set_str(p, c"OfxPropPluginDescription", 0, c"Makes footage look like a worn film print: scratches, dust and hairs, stains, flicker, gate weave, glowing highlights, grain, faded colour, dark corners, and the old frame shape and speed");
        s.set_str(p, c"OfxImageEffectPropSupportedContexts", 0, c"OfxImageEffectContextFilter");
        s.set_str(p, c"OfxImageEffectPropSupportedPixelDepths", 0, c"OfxBitDepthFloat");
        s.set_str(p, c"OfxImageEffectPluginRenderThreadSafety", 0, c"OfxImageEffectRenderFullySafe");
        // Each pixel depends only on the seed, the frame and its position, so tiles join up.
        // The maths brings its own threads.
        s.set_int(p, c"OfxImageEffectPropSupportsTiles", 0, 1);
        s.set_int(p, c"OfxImageEffectPluginPropHostFrameThreading", 0, 0);
        s.set_int(p, c"OfxImageEffectPropSupportsMultiResolution", 0, 1);
        // Slower film shows earlier frames.
        s.set_int(p, c"OfxImageEffectPropTemporalClipAccess", 0, 1);
    }
    OK
}

unsafe fn describe_in_context(s: &Suites, effect: Effect) -> Status {
    unsafe {
        for name in [c"Output", c"Source"] {
            let mut p = null_mut();
            if (s.fx.clip_define)(effect, name.as_ptr(), &mut p) != OK {
                return FAILED;
            }
            s.set_str(p, c"OfxImageEffectPropSupportedComponents", 0, c"OfxImageComponentRGBA");
            s.set_int(p, c"OfxImageEffectPropSupportsTiles", 0, 1);
            s.set_int(p, c"OfxImageEffectPropTemporalClipAccess", 0, c_int::from(name == c"Source"));
        }
        let mut set = null_mut();
        if (s.fx.get_param_set)(effect, &mut set) != OK {
            return FAILED;
        }
        let d = Settings::default();
        for c in controls() {
            let kind = match c.kind {
                Kind::Group => c"OfxParamTypeGroup",
                Kind::Seed => c"OfxParamTypeInteger",
                Kind::Num { .. } => c"OfxParamTypeDouble",
                Kind::Switch { .. } => c"OfxParamTypeBoolean",
                Kind::Preset | Kind::Menu { .. } => c"OfxParamTypeChoice",
            };
            let mut p = null_mut();
            if (s.param.define)(set, kind.as_ptr(), c.id.as_ptr(), &mut p) != OK || p.is_null() {
                return FAILED;
            }
            s.set_str(p, c"OfxPropLabel", 0, c.label);
            if !c.hint.is_empty() {
                s.set_str(p, c"OfxParamPropHint", 0, c.hint);
            }
            if !c.group.is_empty() {
                s.set_str(p, c"OfxParamPropParent", 0, c.group);
            }
            match c.kind {
                Kind::Group => {}
                Kind::Preset => {
                    for (i, name) in std::iter::once(NO_PRESET).chain(PRESETS.map(|(shown, _)| shown)).enumerate() {
                        s.set_str(p, c"OfxParamPropChoiceOption", i as c_int, name);
                    }
                    s.set_int(p, c"OfxParamPropDefault", 0, 0);
                    s.set_int(p, c"OfxParamPropAnimates", 0, 0);
                }
                Kind::Seed => {
                    s.set_int(p, c"OfxParamPropDefault", 0, d.seed as c_int);
                    for (lo, hi) in [(c"OfxParamPropMin", c"OfxParamPropMax"), (c"OfxParamPropDisplayMin", c"OfxParamPropDisplayMax")] {
                        s.set_int(p, lo, 0, 0);
                        s.set_int(p, hi, 0, 9999);
                    }
                    s.set_int(p, c"OfxParamPropAnimates", 0, 0);
                }
                Kind::Num { min, max, unit, animates, get, .. } => {
                    s.set_dbl(p, c"OfxParamPropDefault", 0, shown(get(&d), unit));
                    for (lo, hi) in [(c"OfxParamPropMin", c"OfxParamPropMax"), (c"OfxParamPropDisplayMin", c"OfxParamPropDisplayMax")] {
                        s.set_dbl(p, lo, 0, min);
                        s.set_dbl(p, hi, 0, max);
                    }
                    s.set_int(p, c"OfxParamPropDigits", 0, if max <= 2.0 { 3 } else { 1 });
                    s.set_int(p, c"OfxParamPropAnimates", 0, c_int::from(animates));
                }
                Kind::Switch { get, .. } => {
                    s.set_int(p, c"OfxParamPropDefault", 0, c_int::from(get(&d)));
                    s.set_int(p, c"OfxParamPropAnimates", 0, 0);
                }
                Kind::Menu { names, get, .. } => {
                    for (i, name) in names.iter().enumerate() {
                        s.set_str(p, c"OfxParamPropChoiceOption", i as c_int, name);
                    }
                    s.set_int(p, c"OfxParamPropDefault", 0, get(&d) as c_int);
                    s.set_int(p, c"OfxParamPropAnimates", 0, 0);
                }
            }
        }
    }
    OK
}

// ---- settings --------------------------------------------------------------------------------

unsafe fn param(s: &Suites, effect: Effect, name: &CStr) -> Option<Param> {
    let (mut set, mut p) = (null_mut(), null_mut());
    unsafe {
        ((s.fx.get_param_set)(effect, &mut set) == OK && (s.param.get_handle)(set, name.as_ptr(), &mut p, null_mut()) == OK && !p.is_null()).then_some(p)
    }
}

/// The settings at `time`, for a picture `scale` times the size of HD. A control the host can't
/// give keeps its default.
unsafe fn settings(s: &Suites, effect: Effect, time: f64, scale: f64) -> Settings {
    let mut set = Settings { scale: scale as f32, ..Settings::default() };
    for c in controls() {
        // SAFETY: `effect` is the instance the action is for; each value is read into the type
        // its parameter kind gives (double, or int for integers, booleans and choices).
        unsafe {
            let Some(p) = param(s, effect, c.id) else { continue };
            match c.kind {
                Kind::Group | Kind::Preset => {}
                Kind::Num { min, max, unit, set: put, .. } => {
                    let mut v = 0.0f64;
                    if (s.param.get_value_at_time)(p, time, &raw mut v) == OK && v.is_finite() {
                        put(&mut set, (v.clamp(min, max) / unit) as f32);
                    }
                }
                Kind::Seed | Kind::Switch { .. } | Kind::Menu { .. } => {
                    let mut v: c_int = 0;
                    if (s.param.get_value_at_time)(p, time, &raw mut v) != OK {
                        continue;
                    }
                    match c.kind {
                        Kind::Seed => set.seed = v.max(0).unsigned_abs(),
                        Kind::Switch { set: put, .. } => put(&mut set, v != 0),
                        Kind::Menu { names, set: put, .. } => {
                            if let Some(i) = usize::try_from(v).ok().filter(|i| *i < names.len()) {
                                put(&mut set, i);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    set
}

/// Whether these settings leave the picture exactly as it is.
fn unchanged(s: &Settings) -> bool {
    s.amount <= 0.0 || !(s.scratches.on || s.dust.on || s.stains.on || s.flicker.on || s.weave.on || s.glow.on || s.grain.on || s.tone.on || s.vignette.on || s.gate.on || s.cadence.on)
}

// ---- clips and images ------------------------------------------------------------------------

unsafe fn clip(s: &Suites, effect: Effect, name: &CStr) -> Option<Clip> {
    let mut handle = null_mut();
    unsafe { ((s.fx.clip_get_handle)(effect, name.as_ptr(), &mut handle, null_mut()) == OK && !handle.is_null()).then_some(handle) }
}

unsafe fn pixel_aspect(s: &Suites, clip: Clip) -> f64 {
    let mut props = null_mut();
    unsafe {
        if (s.fx.clip_get_property_set)(clip, &mut props) != OK || props.is_null() {
            return 1.0;
        }
        s.get_dbl(props, c"OfxImagePropPixelAspectRatio", 0).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(1.0)
    }
}

/// The whole source picture in pixels at this size, `[x1, y1, x2, y2)` with y up.
unsafe fn frame_bounds(s: &Suites, clip: Clip, time: f64, scale: [f64; 2], aspect: f64) -> Option<[i32; 4]> {
    let mut r = RectD::default();
    if unsafe { (s.fx.clip_get_region_of_definition)(clip, time, &mut r) } != OK {
        return None;
    }
    let px = |v: f64, k: f64| {
        let v = (v * k).round();
        // A generator's endless picture has no size to scale the damage to.
        (v.abs() < 1e6).then_some(v as i32)
    };
    let b = [px(r.x1, scale[0] / aspect)?, px(r.y1, scale[1])?, px(r.x2, scale[0] / aspect)?, px(r.y2, scale[1])?];
    (b[0] < b[2] && b[1] < b[3]).then_some(b)
}

/// The full-size source compared with HD, which the sizes of the controls are for.
unsafe fn hd_scale(s: &Suites, clip: Clip, time: f64, aspect: f64) -> f32 {
    let full = unsafe { frame_bounds(s, clip, time, [1.0, 1.0], aspect) };
    full.map_or(1.0, |b| damage_core::hd_scale((b[2] - b[0]) as usize, (b[3] - b[1]) as usize, aspect as f32))
}

/// A float RGBA image from the host, given back when dropped.
struct Img<'a> {
    s: &'a Suites,
    props: Props,
    data: *mut u8,
    row_bytes: isize,
    /// `[x1, y1, x2, y2)`, y up.
    bounds: [i32; 4],
}

impl<'a> Img<'a> {
    unsafe fn fetch(s: &'a Suites, clip: Clip, time: f64) -> Option<Self> {
        unsafe {
            let mut props = null_mut();
            if (s.fx.clip_get_image)(clip, time, null(), &mut props) != OK || props.is_null() {
                return None;
            }
            let bounds = [0, 1, 2, 3].map(|i| s.get_int(props, c"OfxImagePropBounds", i).unwrap_or(0));
            let img = Img {
                s,
                props,
                data: s.get_ptr(props, c"OfxImagePropData").unwrap_or(null_mut()).cast(),
                row_bytes: s.get_int(props, c"OfxImagePropRowBytes", 0).unwrap_or(0) as isize,
                bounds,
            };
            let float = s.get_string(props, c"OfxImageEffectPropPixelDepth").is_none_or(|d| d == "OfxBitDepthFloat");
            let rgba = s.get_string(props, c"OfxImageEffectPropComponents").is_none_or(|c| c == "OfxImageComponentRGBA");
            let fits = img.row_bytes.unsigned_abs() >= img.width() * 16;
            (!img.data.is_null() && float && rgba && fits).then_some(img)
        }
    }
    fn width(&self) -> usize {
        self.bounds[2].saturating_sub(self.bounds[0]).max(0) as usize
    }
    fn height(&self) -> usize {
        self.bounds[3].saturating_sub(self.bounds[1]).max(0) as usize
    }
    /// The first byte of the `n` pixels from `x`, `y`, if they are all inside.
    fn run(&self, x: i32, y: i32, n: usize) -> Option<*mut u8> {
        let [x1, y1, x2, y2] = self.bounds;
        let end = x.checked_add(i32::try_from(n).ok()?)?;
        (x >= x1 && end <= x2 && (y1..y2).contains(&y)).then(|| {
            // SAFETY: inside the bounds, so inside the image's memory.
            unsafe { self.data.offset((y - y1) as isize * self.row_bytes + (x - x1) as isize * 16) }
        })
    }
}

impl Drop for Img<'_> {
    fn drop(&mut self) {
        // SAFETY: fetched from the host, given back once.
        unsafe { (self.s.fx.clip_release_image)(self.props) };
    }
}

// ---- actions ---------------------------------------------------------------------------------

/// Presets fill in every control in a group, but not Seed and Overall Amount.
fn from_preset(c: &&Control) -> bool {
    !c.group.is_empty()
}

/// The user changed a control: if it is the Preset menu, fill in the others. If it is one that a
/// preset fills in, the settings are no longer the preset's, so the menu stops naming it.
unsafe fn changed(s: &Suites, effect: Effect, in_args: Props) -> Status {
    unsafe {
        let Some(name) = s.get_string(in_args, c"OfxPropName") else { return REPLY_DEFAULT };
        let filled_in = controls().any(|c| from_preset(&c) && c.id.to_str() == Ok(name.as_str()));
        if !(name == "preset" || filled_in) || s.get_string(in_args, c"OfxPropChangeReason").is_some_and(|r| r != "OfxChangeUserEdited") {
            return REPLY_DEFAULT;
        }
        // Losing track of the menu must not get in the way of the other controls.
        let lost = if filled_in { REPLY_DEFAULT } else { FAILED };
        let Some(menu) = param(s, effect, c"preset") else { return lost };
        let mut picked: c_int = 0;
        if (s.param.get_value_at_time)(menu, 0.0, &raw mut picked) != OK {
            return lost;
        }
        if filled_in {
            if picked == 0 {
                return REPLY_DEFAULT;
            }
            (s.param.set_value)(menu, 0 as c_int);
            return OK;
        }
        let preset = usize::try_from(picked).ok().and_then(|i| PRESETS.get(i.checked_sub(1)?)).and_then(|(_, name)| damage_core::preset(name));
        let Some(preset) = preset else { return REPLY_DEFAULT };
        let mut set = null_mut();
        if (s.fx.get_param_set)(effect, &mut set) != OK {
            return FAILED;
        }
        // One undo step for all of it, in hosts that group changes.
        (s.param.edit_begin)(set, c"Preset".as_ptr());
        for c in controls().filter(from_preset) {
            let Some(p) = param(s, effect, c.id) else { continue };
            // Each value has the type its parameter kind takes, as in `settings`.
            match c.kind {
                Kind::Num { unit, get, .. } => (s.param.set_value)(p, shown(get(&preset), unit)),
                Kind::Switch { get, .. } => (s.param.set_value)(p, c_int::from(get(&preset))),
                Kind::Menu { get, .. } => (s.param.set_value)(p, get(&preset) as c_int),
                Kind::Group | Kind::Preset | Kind::Seed => OK,
            };
        }
        (s.param.edit_end)(set);
    }
    OK
}

/// Gate weave moves the picture and highlights glow, so each output pixel may need input from a way off.
unsafe fn regions_of_interest(s: &Suites, effect: Effect, in_args: Props, out_args: Props) -> Status {
    unsafe {
        let Some(time) = s.get_dbl(in_args, c"OfxPropTime", 0) else { return REPLY_DEFAULT };
        let r = [0, 1, 2, 3].map(|i| s.get_dbl(in_args, c"OfxImageEffectPropRegionOfInterest", i));
        let [Some(x1), Some(y1), Some(x2), Some(y2)] = r else { return REPLY_DEFAULT };
        let Some(source) = clip(s, effect, c"Source") else { return REPLY_DEFAULT };
        // Worked out at full size, in canonical coordinates.
        let aspect = pixel_aspect(s, source);
        let set = settings(s, effect, time, f64::from(hd_scale(s, source, time, aspect)));
        let Some(b) = frame_bounds(s, source, time, [1.0, 1.0], aspect) else { return REPLY_DEFAULT };
        let m = f64::from(damage_core::margin(&set, Rect::new(0, 0, (b[2] - b[0]) as usize, (b[3] - b[1]) as usize)));
        if m <= 0.0 {
            return REPLY_DEFAULT;
        }
        let (mx, my) = (m * aspect, m);
        for (i, v) in [x1 - mx, y1 - my, x2 + mx, y2 + my].into_iter().enumerate() {
            s.set_dbl(out_args, c"OfxImageClipPropRoI_Source", i as c_int, v);
        }
    }
    OK
}

/// The time whose damage to draw at `time`, and the time of the picture to draw it on. They differ
/// only where a clip starts in the middle of a film frame.
unsafe fn held(s: &Suites, effect: Effect, set: &Settings, time: f64) -> (f64, f64) {
    unsafe {
        let mut props = null_mut();
        if (s.fx.get_property_set)(effect, &mut props) != OK || props.is_null() {
            return (time, time);
        }
        let Some(rate) = s.get_dbl(props, c"OfxImageEffectPropFrameRate", 0) else { return (time, time) };
        let damage = damage_core::held(set, time, rate);
        let mut props = null_mut();
        let first = clip(s, effect, c"Source")
            .filter(|&c| (s.fx.clip_get_property_set)(c, &mut props) == OK && !props.is_null())
            .and_then(|_| s.get_dbl(props, c"OfxImageEffectPropFrameRange", 0))
            .filter(|first| *first <= time);
        (damage, first.map_or(damage, |first| damage.max(first)))
    }
}

unsafe fn frames_needed(s: &Suites, effect: Effect, in_args: Props, out_args: Props) -> Status {
    unsafe {
        let Some(time) = s.get_dbl(in_args, c"OfxPropTime", 0) else { return REPLY_DEFAULT };
        let (_, picture) = held(s, effect, &settings(s, effect, time, 1.0), time);
        if picture == time {
            return REPLY_DEFAULT;
        }
        for i in 0..2 {
            s.set_dbl(out_args, c"OfxImageClipPropFrameRange_Source", i, picture);
        }
    }
    OK
}

unsafe fn is_identity(s: &Suites, effect: Effect, in_args: Props, out_args: Props) -> Status {
    unsafe {
        let Some(time) = s.get_dbl(in_args, c"OfxPropTime", 0) else { return REPLY_DEFAULT };
        if !unchanged(&settings(s, effect, time, 1.0)) {
            return REPLY_DEFAULT;
        }
        s.set_str(out_args, c"OfxPropName", 0, c"Source");
        s.set_dbl(out_args, c"OfxPropTime", 0, time);
    }
    OK
}

unsafe fn render(s: &Suites, effect: Effect, in_args: Props) -> Option<Status> {
    unsafe {
        let time = s.get_dbl(in_args, c"OfxPropTime", 0)?;
        let sx = s.get_dbl(in_args, c"OfxImageEffectPropRenderScale", 0).filter(|v| *v > 0.0).unwrap_or(1.0);
        let sy = s.get_dbl(in_args, c"OfxImageEffectPropRenderScale", 1).filter(|v| *v > 0.0).unwrap_or(sx);
        let source = clip(s, effect, c"Source")?;
        let aspect = pixel_aspect(s, source);
        let mut set = settings(s, effect, time, sx * f64::from(hd_scale(s, source, time, aspect)));
        let (damage_time, picture_time) = held(s, effect, &set, time);
        // Not every host has other frames everywhere (FilmCraft has none on adjustment layers):
        // then the picture moves on as usual.
        let (picture_time, src) = match Img::fetch(s, source, picture_time) {
            Some(src) => (picture_time, src),
            None if picture_time != time => (time, Img::fetch(s, source, time)?),
            None => return None,
        };
        let out = Img::fetch(s, clip(s, effect, c"Output")?, time)?;
        let window = [0, 1, 2, 3].map(|i| s.get_int(in_args, c"OfxImageEffectPropRenderWindow", i).unwrap_or(out.bounds[i as usize]));
        let ob = out.bounds;
        let win = [window[0].max(ob[0]), window[1].max(ob[1]), window[2].min(ob[2]), window[3].min(ob[3])];
        if win[0] >= win[2] || win[1] >= win[3] {
            return Some(OK);
        }
        let frame = frame_bounds(s, source, picture_time, [sx, sy], aspect).unwrap_or(src.bounds);

        // damage-core counts rows down from the top of the frame.
        let top = frame[3];
        let core = |b: [i32; 4]| Rect::new(b[0], top - b[3], (b[2] - b[0]) as usize, (b[3] - b[1]) as usize);

        let (iw, ih) = (src.width(), src.height());
        let mut input = vec![[0.0f32; 4]; iw * ih];
        if iw > 0 {
            for (r, row) in input.chunks_exact_mut(iw).enumerate() {
                let from = src.run(src.bounds[0], src.bounds[3] - 1 - r as i32, iw)?;
                // SAFETY: `run` checked that the whole row is inside the image; the copy is bytewise
                // so the host's alignment does not matter.
                std::ptr::copy_nonoverlapping(from, row.as_mut_ptr().cast::<u8>(), iw * 16);
            }
        }

        let (ow, oh) = ((win[2] - win[0]) as usize, (win[3] - win[1]) as usize);
        let mut pixels = vec![[0.0f32; 4]; ow * oh];
        // A preview can be smaller one way than the other.
        set.pixel_aspect = (aspect * sy / sx) as f32;
        damage_core::render(Image { pixels: &input, rect: core(src.bounds) }, &mut pixels, core(win), core(frame), damage_time, &set);

        for (r, row) in pixels.chunks_exact(ow).enumerate() {
            let to = out.run(win[0], win[3] - 1 - r as i32, ow)?;
            // SAFETY: as above, for the output image.
            std::ptr::copy_nonoverlapping(row.as_ptr().cast::<u8>(), to, ow * 16);
        }
    }
    Some(OK)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffi::fake;

    /// Runs an action through the plug-in's entry point, as a host does.
    fn act(action: &CStr, effect: &fake::Effect, in_args: &fake::Set, out_args: &fake::Set) -> Status {
        let plugin = OfxGetPlugin(0);
        // SAFETY: the fake host's tables are 'static, and the handles outlive the calls.
        unsafe {
            ((*plugin).set_host)(fake::host());
            assert_eq!(((*plugin).main_entry)(c"OfxActionLoad".as_ptr(), null(), null_mut(), null_mut()), OK);
            ((*plugin).main_entry)(action.as_ptr(), (&raw const *effect).cast(), in_args.handle(), out_args.handle())
        }
    }

    fn described() -> fake::Effect {
        let effect = fake::Effect::default();
        assert_eq!(act(c"OfxImageEffectActionDescribeInContext", &effect, &fake::Set::default(), &fake::Set::default()), OK);
        effect
    }

    /// Changes a menu and tells the plug-in, as a host does.
    fn pick(effect: &fake::Effect, menu: &str, entry: c_int, reason: &str) -> Status {
        effect.set(menu, entry.into());
        let args = fake::Set::default();
        args.put_text("OfxPropName", menu);
        args.put_text("OfxPropChangeReason", reason);
        act(c"OfxActionInstanceChanged", effect, &args, &fake::Set::default())
    }

    /// The settings the plug-in would draw with, apart from the number of threads.
    fn drawn(effect: &fake::Effect) -> String {
        // SAFETY: `effect` is the fake host's own, and outlives the call.
        let s = unsafe { settings(SUITES.get().unwrap(), (&raw const *effect).cast_mut().cast(), 0.0, 1.0) };
        format!("{:?}", Settings { threads: 1, ..s })
    }

    #[test]
    fn each_preset_fills_in_the_controls() {
        for (i, (_, name)) in PRESETS.iter().enumerate() {
            let effect = described();
            let wanted = damage_core::preset(name).unwrap();
            // Away from every preset first, to see that each control is set.
            for c in controls() {
                match c.kind {
                    Kind::Num { max, .. } => effect.set(c.id.to_str().unwrap(), max),
                    Kind::Switch { get, .. } => effect.set(c.id.to_str().unwrap(), f64::from(!get(&wanted))),
                    Kind::Menu { names, get, .. } => effect.set(c.id.to_str().unwrap(), ((get(&wanted) + 1) % names.len()) as f64),
                    _ => {}
                }
            }
            effect.set("seed", 77.0);
            effect.set("amount", 40.0);
            assert_eq!(pick(&effect, "preset", i as c_int + 1, "OfxChangeUserEdited"), OK);
            let want = Settings { seed: 77, amount: 0.4, threads: 1, ..wanted };
            assert_eq!(drawn(&effect), format!("{want:?}"), "{name}");
            assert_eq!(effect.get("preset"), Some(f64::from(i as c_int + 1)), "the menu keeps its name");
        }
    }

    #[test]
    fn the_menu_stops_naming_a_preset_that_was_changed() {
        let effect = described();
        assert_eq!(pick(&effect, "preset", 3, "OfxChangeUserEdited"), OK);
        for (control, reason) in [("seed", "OfxChangeUserEdited"), ("amount", "OfxChangeUserEdited"), ("dustAmount", "OfxChangePluginEdited")] {
            assert_eq!(pick(&effect, control, 5, reason), REPLY_DEFAULT, "{control} {reason}");
            assert_eq!(effect.get("preset"), Some(3.0), "{control} {reason}");
        }
        assert_eq!(pick(&effect, "dustAmount", 7, "OfxChangeUserEdited"), OK);
        assert_eq!(effect.get("preset"), Some(0.0));
        assert_eq!(effect.get("dustAmount"), Some(7.0), "the change itself stays");
    }

    #[test]
    fn only_a_picked_preset_changes_the_controls() {
        let effect = described();
        effect.set("dustAmount", 123.0);
        let before = drawn(&effect);
        for (menu, entry, reason) in [
            ("dustColour", 0, "OfxChangeUserEdited"),
            ("preset", 0, "OfxChangeUserEdited"),
            ("preset", 99, "OfxChangeUserEdited"),
            ("preset", -1, "OfxChangeUserEdited"),
            ("preset", 3, "OfxChangePluginEdited"),
            ("preset", 3, "OfxChangeTime"),
        ] {
            assert_eq!(pick(&effect, menu, entry, reason), REPLY_DEFAULT, "{menu} {entry} {reason}");
            assert_eq!(drawn(&effect), before, "{menu} {entry} {reason}");
        }
    }

    #[test]
    fn says_that_every_frame_differs() {
        let out = fake::Set::default();
        assert_eq!(act(c"OfxImageEffectActionGetClipPreferences", &fake::Effect::default(), &fake::Set::default(), &out), OK);
        assert_eq!(out.int("OfxImageEffectFrameVarying"), Some(1));
    }

    #[test]
    fn asks_for_the_held_frame() {
        let effect = described();
        effect.props().put_double("OfxImageEffectPropFrameRate", 24.0);
        let ask = |time: f64| {
            let (args, out) = (fake::Set::default(), fake::Set::default());
            args.put_double("OfxPropTime", time);
            let status = act(c"OfxImageEffectActionGetFramesNeeded", &effect, &args, &out);
            (status, out.double("OfxImageClipPropFrameRange_Source"))
        };
        assert_eq!(ask(5.0), (REPLY_DEFAULT, None), "off");
        effect.set("cadenceOn", 1.0);
        assert_eq!(ask(5.0), (OK, Some(4.0)));
        assert_eq!(ask(4.0), (REPLY_DEFAULT, None));
    }

    #[test]
    fn asks_for_more_around_a_bigger_picture() {
        let effect = described();
        effect.set("weaveAmount", 20.0);
        let extra = |w: f64, h: f64| {
            effect.picture.set(Some((w, h)));
            let (args, out) = (fake::Set::default(), fake::Set::default());
            args.put_double("OfxPropTime", 0.0);
            args.put_double("OfxImageEffectPropRegionOfInterest", 0.0);
            assert_eq!(act(c"OfxImageEffectActionGetRegionsOfInterest", &effect, &args, &out), OK);
            // Of the four edges, the fake host keeps the last one set.
            out.double("OfxImageClipPropRoI_Source").unwrap()
        };
        let hd = extra(1920.0, 1080.0);
        assert!(hd > 20.0);
        // Apart from 2 spare pixels and rounding.
        assert!((extra(3840.0, 2160.0) - 2.0 - 2.0 * (hd - 2.0)).abs() <= 2.0);
        assert!((extra(960.0, 540.0) - 2.0 - 0.5 * (hd - 2.0)).abs() <= 1.0);
    }

    #[test]
    fn sliders_that_scale_time_cannot_be_keyframed() {
        let effect = described();
        for c in controls() {
            if let Kind::Num { .. } = c.kind {
                let id = c.id.to_str().unwrap();
                let fixed = ["scratchLife", "stainLife", "burstLength", "flickerSpeed", "weaveSpeed", "cadenceFps"].contains(&id);
                assert_eq!(effect.param_int(id, "OfxParamPropAnimates"), Some(c_int::from(!fixed)), "{id}");
            }
        }
    }

    #[test]
    fn ids_are_unique() {
        let ids: Vec<_> = controls().map(|c| c.id).collect();
        for (i, id) in ids.iter().enumerate() {
            assert!(!ids[i + 1..].contains(id), "{id:?} twice");
        }
    }

    #[test]
    fn groups_come_before_their_controls() {
        let mut seen = Vec::new();
        for c in controls() {
            assert!(c.group.is_empty() || seen.contains(&c.group), "{:?} before its group", c.id);
            if matches!(c.kind, Kind::Group) {
                seen.push(c.id);
            }
        }
    }

    #[test]
    fn defaults_and_presets_fit_the_sliders() {
        for (_, name) in PRESETS {
            let p = damage_core::preset(name).unwrap();
            for c in controls() {
                if let Kind::Num { min, max, unit, get, .. } = c.kind {
                    let v = shown(get(&p), unit);
                    assert!((min..=max).contains(&v), "{name}: {:?} = {v} is outside {min} to {max}", c.id);
                }
            }
        }
    }

    #[test]
    fn every_slider_reaches_its_setting() {
        // Setting a slider through its table entry and reading it back gives the same value.
        for c in controls() {
            if let Kind::Num { max, unit, get, set, .. } = c.kind {
                let mut s = Settings::default();
                set(&mut s, (max / unit) as f32);
                assert!((shown(get(&s), unit) - max).abs() < 1e-3, "{:?}", c.id);
            }
        }
    }

    #[test]
    fn everything_off_is_unchanged() {
        assert!(unchanged(&damage_core::preset("none").unwrap()));
        assert!(unchanged(&Settings { amount: 0.0, ..Settings::default() }));
        assert!(!unchanged(&Settings::default()));
    }
}
