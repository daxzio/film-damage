//! Film Damage as an OpenFX filter. The damage itself is in `damage-core`; this turns the host's
//! images and settings into its terms.
//!
//! Images are float RGBA, bottom row first, with rows found through `OfxImagePropRowBytes`, which
//! may be padded or negative. `damage-core` counts rows from the top, so rows are turned over on
//! the way in and out. The filter renders in tiles and asks for a little more input than it draws,
//! as gate weave moves the picture.

#[allow(clippy::missing_safety_doc)]
mod ffi;

use damage_core::{Colour, Image, Rect, Settings};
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

enum Kind {
    Group,
    Seed,
    /// A slider. `unit` is the shown value for 1 in `damage-core` (100 for a percentage).
    Num { min: f64, max: f64, unit: f64, get: fn(&Settings) -> f32, set: fn(&mut Settings, f32) },
    Switch { get: fn(&Settings) -> bool, set: fn(&mut Settings, bool) },
    Colour { get: fn(&Settings) -> Colour, set: fn(&mut Settings, Colour) },
}

struct Control {
    id: &'static CStr,
    label: &'static CStr,
    hint: &'static CStr,
    /// The group it is shown in, or empty.
    group: &'static CStr,
    kind: Kind,
}

macro_rules! num {
    ($id:literal, $label:literal, $hint:literal, $group:literal, $min:expr, $max:expr, $unit:expr, $($f:ident).+) => {
        Control {
            id: $id,
            label: $label,
            hint: $hint,
            group: $group,
            kind: Kind::Num { min: $min, max: $max, unit: $unit, get: |s| s.$($f).+, set: |s, v| s.$($f).+ = v },
        }
    };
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
            kind: Kind::Colour { get: |s| s.$($f).+, set: |s, v| s.$($f).+ = v },
        }
    };
}

const fn group(id: &'static CStr, label: &'static CStr) -> Control {
    Control { id, label, hint: c"", group: c"", kind: Kind::Group }
}

/// Every control, in the order shown. Sizes are in pixels of the full-size picture. Defaults come
/// from `damage-core`.
const CONTROLS: [Control; 26] = [
    Control { id: c"seed", label: c"Seed", hint: c"Change it for a different, equally random version", group: c"", kind: Kind::Seed },
    num!(c"amount", c"Overall Amount", c"Scales every kind of damage at once; 0 leaves the picture unchanged", c"", 0.0, 100.0, 100.0, amount),
    group(c"scratches", c"Scratches"),
    switch!(c"scratchesOn", c"Scratches", c"Thin vertical lines that come and go", c"scratches", scratches.on),
    num!(c"scratchAmount", c"Amount", c"How many are on screen, on average", c"scratches", 0.0, 20.0, 1.0, scratches.amount),
    num!(c"scratchWidth", c"Width", c"How wide a typical scratch is, in pixels", c"scratches", 0.5, 10.0, 1.0, scratches.width),
    num!(c"scratchStrength", c"Strength", c"How strongly a scratch shows", c"scratches", 0.0, 100.0, 100.0, scratches.strength),
    num!(c"scratchLife", c"Life", c"How many frames one lasts, on average", c"scratches", 1.0, 500.0, 1.0, scratches.life),
    num!(c"scratchDrift", c"Drift", c"How far one wanders sideways over its life, in pixels", c"scratches", 0.0, 200.0, 1.0, scratches.drift),
    colour!(c"scratchColour", c"scratches", scratches.colour),
    group(c"dust", c"Dust and Hairs"),
    switch!(c"dustOn", c"Dust and Hairs", c"Specks that last one frame and hairs that stay a few", c"dust", dust.on),
    num!(c"dustAmount", c"Dust Amount", c"Specks on each frame, on average", c"dust", 0.0, 200.0, 1.0, dust.amount),
    num!(c"dustSize", c"Dust Size", c"Size of a typical speck, in pixels; a few are much bigger", c"dust", 0.5, 30.0, 1.0, dust.size),
    num!(c"hairAmount", c"Hair Amount", c"Hairs on screen, on average", c"dust", 0.0, 10.0, 1.0, dust.hairs),
    num!(c"hairLength", c"Hair Length", c"Length of a typical hair, in pixels", c"dust", 5.0, 500.0, 1.0, dust.hair_length),
    colour!(c"dustColour", c"dust", dust.colour),
    group(c"flicker", c"Flicker"),
    switch!(c"flickerOn", c"Flicker", c"The brightness pumps from frame to frame", c"flicker", flicker.on),
    num!(c"flickerStrength", c"Strength", c"How far the brightness swings", c"flicker", 0.0, 100.0, 100.0, flicker.strength),
    num!(c"flickerSpeed", c"Speed", c"How fast the slow swings are; 1 is normal", c"flicker", 0.1, 10.0, 1.0, flicker.speed),
    group(c"weave", c"Gate Weave"),
    switch!(c"weaveOn", c"Gate Weave", c"The picture drifts as if the film sat loose in the gate", c"weave", weave.on),
    num!(c"weaveAmount", c"Amount", c"How far the picture moves, in pixels", c"weave", 0.0, 30.0, 1.0, weave.amount),
    num!(c"weaveSpeed", c"Speed", c"How fast it drifts; 1 is normal", c"weave", 0.1, 10.0, 1.0, weave.speed),
    num!(c"weaveRotation", c"Rotation", c"How far the picture turns, in degrees", c"weave", 0.0, 2.0, 1.0, weave.rotation),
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
    plugin_identifier: c"local.filmdamage.FilmDamage".as_ptr(),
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
                b"OfxImageEffectActionGetRegionsOfInterest" => regions_of_interest(s, effect, in_args, out_args),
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
        s.set_str(p, c"OfxPropLabel", 0, c"Film Damage");
        s.set_str(p, c"OfxImageEffectPluginPropGrouping", 0, c"Stylize");
        s.set_str(p, c"OfxPropPluginDescription", 0, c"Makes footage look like a worn film print: scratches, dust and hairs, flicker and gate weave");
        s.set_str(p, c"OfxImageEffectPropSupportedContexts", 0, c"OfxImageEffectContextFilter");
        s.set_str(p, c"OfxImageEffectPropSupportedPixelDepths", 0, c"OfxBitDepthFloat");
        s.set_str(p, c"OfxImageEffectPluginRenderThreadSafety", 0, c"OfxImageEffectRenderFullySafe");
        // Each pixel depends only on the seed, the frame and its position, so tiles join up.
        // The maths brings its own threads.
        s.set_int(p, c"OfxImageEffectPropSupportsTiles", 0, 1);
        s.set_int(p, c"OfxImageEffectPluginPropHostFrameThreading", 0, 0);
        s.set_int(p, c"OfxImageEffectPropSupportsMultiResolution", 0, 1);
        s.set_int(p, c"OfxImageEffectPropTemporalClipAccess", 0, 0);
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
                Kind::Colour { .. } => c"OfxParamTypeChoice",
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
                Kind::Seed => {
                    s.set_int(p, c"OfxParamPropDefault", 0, d.seed as c_int);
                    for (lo, hi) in [(c"OfxParamPropMin", c"OfxParamPropMax"), (c"OfxParamPropDisplayMin", c"OfxParamPropDisplayMax")] {
                        s.set_int(p, lo, 0, 0);
                        s.set_int(p, hi, 0, 9999);
                    }
                    s.set_int(p, c"OfxParamPropAnimates", 0, 0);
                }
                Kind::Num { min, max, unit, get, .. } => {
                    s.set_dbl(p, c"OfxParamPropDefault", 0, shown(get(&d), unit));
                    for (lo, hi) in [(c"OfxParamPropMin", c"OfxParamPropMax"), (c"OfxParamPropDisplayMin", c"OfxParamPropDisplayMax")] {
                        s.set_dbl(p, lo, 0, min);
                        s.set_dbl(p, hi, 0, max);
                    }
                    s.set_int(p, c"OfxParamPropDigits", 0, if max <= 2.0 { 3 } else { 1 });
                }
                Kind::Switch { get, .. } => {
                    s.set_int(p, c"OfxParamPropDefault", 0, c_int::from(get(&d)));
                    s.set_int(p, c"OfxParamPropAnimates", 0, 0);
                }
                Kind::Colour { get, .. } => {
                    for (i, name) in COLOUR_NAMES.iter().enumerate() {
                        s.set_str(p, c"OfxParamPropChoiceOption", i as c_int, name);
                    }
                    let i = COLOURS.iter().position(|v| *v == get(&d)).unwrap_or(0);
                    s.set_int(p, c"OfxParamPropDefault", 0, i as c_int);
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

/// The settings at `time`, for a picture `scale` times the full size. A control the host can't
/// give keeps its default.
unsafe fn settings(s: &Suites, effect: Effect, time: f64, scale: f64) -> Settings {
    let mut set = Settings { scale: scale as f32, ..Settings::default() };
    for c in controls() {
        // SAFETY: `effect` is the instance the action is for; each value is read into the type
        // its parameter kind gives (double, or int for integers, booleans and choices).
        unsafe {
            let Some(p) = param(s, effect, c.id) else { continue };
            match c.kind {
                Kind::Group => {}
                Kind::Num { min, max, unit, set: put, .. } => {
                    let mut v = 0.0f64;
                    if (s.param.get_value_at_time)(p, time, &raw mut v) == OK && v.is_finite() {
                        put(&mut set, (v.clamp(min, max) / unit) as f32);
                    }
                }
                Kind::Seed | Kind::Switch { .. } | Kind::Colour { .. } => {
                    let mut v: c_int = 0;
                    if (s.param.get_value_at_time)(p, time, &raw mut v) != OK {
                        continue;
                    }
                    match c.kind {
                        Kind::Seed => set.seed = v.max(0).unsigned_abs(),
                        Kind::Switch { set: put, .. } => put(&mut set, v != 0),
                        Kind::Colour { set: put, .. } => {
                            if let Some(colour) = usize::try_from(v).ok().and_then(|i| COLOURS.get(i)) {
                                put(&mut set, *colour);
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
    s.amount <= 0.0 || !(s.scratches.on || s.dust.on || s.flicker.on || s.weave.on)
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

/// Gate weave moves the picture, so each output pixel may need input from a little way off.
unsafe fn regions_of_interest(s: &Suites, effect: Effect, in_args: Props, out_args: Props) -> Status {
    unsafe {
        let Some(time) = s.get_dbl(in_args, c"OfxPropTime", 0) else { return REPLY_DEFAULT };
        let r = [0, 1, 2, 3].map(|i| s.get_dbl(in_args, c"OfxImageEffectPropRegionOfInterest", i));
        let [Some(x1), Some(y1), Some(x2), Some(y2)] = r else { return REPLY_DEFAULT };
        let Some(source) = clip(s, effect, c"Source") else { return REPLY_DEFAULT };
        // Worked out at full size, in canonical coordinates.
        let set = settings(s, effect, time, 1.0);
        let aspect = pixel_aspect(s, source);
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
        let src = Img::fetch(s, source, time)?;
        let out = Img::fetch(s, clip(s, effect, c"Output")?, time)?;
        let window = [0, 1, 2, 3].map(|i| s.get_int(in_args, c"OfxImageEffectPropRenderWindow", i).unwrap_or(out.bounds[i as usize]));
        let ob = out.bounds;
        let win = [window[0].max(ob[0]), window[1].max(ob[1]), window[2].min(ob[2]), window[3].min(ob[3])];
        if win[0] >= win[2] || win[1] >= win[3] {
            return Some(OK);
        }
        let frame = frame_bounds(s, source, time, [sx, sy], pixel_aspect(s, source)).unwrap_or(src.bounds);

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
        let set = settings(s, effect, time, sx);
        damage_core::render(Image { pixels: &input, rect: core(src.bounds) }, &mut pixels, core(win), core(frame), time, &set);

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
        for name in ["light", "default", "old"] {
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
