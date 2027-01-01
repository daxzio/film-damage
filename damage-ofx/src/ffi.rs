//! From the test plug-in of FilmCraft's OpenFX host (MIT OR Apache-2.0).
//!
//! The minimal slice of the OpenFX C API this plug-in needs (struct layouts and suite member
//! order from the BSD-3 headers ofxCore.h, ofxProperty.h, ofxParam.h and ofxImageEffect.h).

#![allow(dead_code)]

use std::ffi::{CStr, c_char, c_double, c_int, c_uint, c_void};

pub type Status = c_int;
pub type Props = *mut c_void; // OfxPropertySetHandle
pub type Effect = *mut c_void; // OfxImageEffectHandle
pub type ParamSet = *mut c_void;
pub type Param = *mut c_void;
pub type Clip = *mut c_void;

pub const OK: Status = 0;
pub const FAILED: Status = 1;
pub const ERR_UNSUPPORTED: Status = 5;
pub const REPLY_DEFAULT: Status = 14;

#[repr(C)]
pub struct OfxHost {
    pub host: Props,
    pub fetch_suite: unsafe extern "C" fn(Props, *const c_char, c_int) -> *const c_void,
}

pub type EntryPoint = unsafe extern "C" fn(*const c_char, *const c_void, Props, Props) -> Status;

#[repr(C)]
pub struct OfxPlugin {
    pub plugin_api: *const c_char,
    pub api_version: c_int,
    pub plugin_identifier: *const c_char,
    pub version_major: c_uint,
    pub version_minor: c_uint,
    pub set_host: unsafe extern "C" fn(*mut OfxHost),
    pub main_entry: EntryPoint,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RectD {
    pub x1: c_double,
    pub y1: c_double,
    pub x2: c_double,
    pub y2: c_double,
}

#[repr(C)]
pub struct PropertySuite {
    pub set_pointer: unsafe extern "C" fn(Props, *const c_char, c_int, *mut c_void) -> Status,
    pub set_string: unsafe extern "C" fn(Props, *const c_char, c_int, *const c_char) -> Status,
    pub set_double: unsafe extern "C" fn(Props, *const c_char, c_int, c_double) -> Status,
    pub set_int: unsafe extern "C" fn(Props, *const c_char, c_int, c_int) -> Status,
    _set_n: [*const c_void; 4],
    pub get_pointer: unsafe extern "C" fn(Props, *const c_char, c_int, *mut *mut c_void) -> Status,
    pub get_string: unsafe extern "C" fn(Props, *const c_char, c_int, *mut *mut c_char) -> Status,
    pub get_double: unsafe extern "C" fn(Props, *const c_char, c_int, *mut c_double) -> Status,
    pub get_int: unsafe extern "C" fn(Props, *const c_char, c_int, *mut c_int) -> Status,
    _get_n: [*const c_void; 4],
    _reset: *const c_void,
    _get_dimension: *const c_void,
}

#[repr(C)]
pub struct ParameterSuite {
    pub define: unsafe extern "C" fn(ParamSet, *const c_char, *const c_char, *mut Props) -> Status,
    pub get_handle: unsafe extern "C" fn(ParamSet, *const c_char, *mut Param, *mut Props) -> Status,
    _set_get_property_set: *const c_void,
    _get_property_set: *const c_void,
    _get_value: *const c_void,
    pub get_value_at_time: unsafe extern "C" fn(Param, c_double, ...) -> Status,
    _get_derivative_and_integral: [*const c_void; 2],
    pub set_value: unsafe extern "C" fn(Param, ...) -> Status,
    _keys_and_copy: [*const c_void; 7],
    pub edit_begin: unsafe extern "C" fn(ParamSet, *const c_char) -> Status,
    pub edit_end: unsafe extern "C" fn(ParamSet) -> Status,
}

#[repr(C)]
pub struct MessageSuite {
    pub message: unsafe extern "C" fn(Effect, *const c_char, *const c_char, *const c_char, ...) -> Status,
}

#[repr(C)]
pub struct ImageEffectSuite {
    pub get_property_set: unsafe extern "C" fn(Effect, *mut Props) -> Status,
    pub get_param_set: unsafe extern "C" fn(Effect, *mut ParamSet) -> Status,
    pub clip_define: unsafe extern "C" fn(Effect, *const c_char, *mut Props) -> Status,
    pub clip_get_handle: unsafe extern "C" fn(Effect, *const c_char, *mut Clip, *mut Props) -> Status,
    pub clip_get_property_set: unsafe extern "C" fn(Clip, *mut Props) -> Status,
    pub clip_get_image: unsafe extern "C" fn(Clip, c_double, *const RectD, *mut Props) -> Status,
    pub clip_release_image: unsafe extern "C" fn(Props) -> Status,
    pub clip_get_region_of_definition: unsafe extern "C" fn(Clip, c_double, *mut RectD) -> Status,
    _abort_and_memory: [*const c_void; 5],
}

/// The suites fetched from the host in the Load action.
pub struct Suites {
    pub prop: &'static PropertySuite,
    pub param: &'static ParameterSuite,
    pub fx: &'static ImageEffectSuite,
}

impl Suites {
    /// # Safety
    /// `host` must be the pointer the host passed to `setHost`.
    pub unsafe fn fetch(host: *const OfxHost) -> Option<Suites> {
        unsafe {
            let h = host.as_ref()?;
            let get = |name: &CStr| (h.fetch_suite)(h.host, name.as_ptr(), 1);
            Some(Suites {
                prop: (get(c"OfxPropertySuite") as *const PropertySuite).as_ref()?,
                param: (get(c"OfxParameterSuite") as *const ParameterSuite).as_ref()?,
                fx: (get(c"OfxImageEffectSuite") as *const ImageEffectSuite).as_ref()?,
            })
        }
    }

    // Property helpers (index 0 unless given). Errors are ignored: a missing optional host
    // property just leaves the default.
    pub unsafe fn set_str(&self, p: Props, key: &CStr, i: c_int, v: &CStr) {
        unsafe { (self.prop.set_string)(p, key.as_ptr(), i, v.as_ptr()) };
    }
    pub unsafe fn set_int(&self, p: Props, key: &CStr, i: c_int, v: c_int) {
        unsafe { (self.prop.set_int)(p, key.as_ptr(), i, v) };
    }
    pub unsafe fn set_dbl(&self, p: Props, key: &CStr, i: c_int, v: f64) {
        unsafe { (self.prop.set_double)(p, key.as_ptr(), i, v) };
    }
    pub unsafe fn get_int(&self, p: Props, key: &CStr, i: c_int) -> Option<c_int> {
        let mut v = 0;
        (unsafe { (self.prop.get_int)(p, key.as_ptr(), i, &mut v) } == OK).then_some(v)
    }
    pub unsafe fn get_dbl(&self, p: Props, key: &CStr, i: c_int) -> Option<f64> {
        let mut v = 0.0;
        (unsafe { (self.prop.get_double)(p, key.as_ptr(), i, &mut v) } == OK).then_some(v)
    }
    pub unsafe fn get_ptr(&self, p: Props, key: &CStr) -> Option<*mut c_void> {
        let mut v = std::ptr::null_mut();
        (unsafe { (self.prop.get_pointer)(p, key.as_ptr(), 0, &mut v) } == OK).then_some(v)
    }
    pub unsafe fn get_string(&self, p: Props, key: &CStr) -> Option<String> {
        let mut v: *mut c_char = std::ptr::null_mut();
        if unsafe { (self.prop.get_string)(p, key.as_ptr(), 0, &mut v) } != OK || v.is_null() {
            return None;
        }
        Some(unsafe { CStr::from_ptr(v) }.to_string_lossy().into_owned())
    }
}

// SAFETY: the suites are immutable tables of function pointers owned by the host for the whole
// process lifetime.
unsafe impl Send for Suites {}
unsafe impl Sync for Suites {}

/// Just enough of a host to run the plug-in's actions in tests, apart from drawing.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::ffi::CString;
    use std::ptr::null;

    /// A property set. It keeps whole numbers, fractions and texts; of a list, the last one set.
    #[derive(Default)]
    pub struct Set {
        ints: RefCell<HashMap<String, c_int>>,
        doubles: RefCell<HashMap<String, f64>>,
        texts: RefCell<HashMap<String, CString>>,
    }

    impl Set {
        pub fn handle(&self) -> Props {
            (&raw const *self).cast_mut().cast()
        }
        pub fn int(&self, key: &str) -> Option<c_int> {
            self.ints.borrow().get(key).copied()
        }
        pub fn double(&self, key: &str) -> Option<f64> {
            self.doubles.borrow().get(key).copied()
        }
        pub fn put_double(&self, key: &str, v: f64) {
            self.doubles.borrow_mut().insert(key.into(), v);
        }
        pub fn put_text(&self, key: &str, v: &str) {
            self.texts.borrow_mut().insert(key.into(), CString::new(v).unwrap());
        }
    }

    /// A parameter. Its value is empty until something sets it.
    struct Param {
        props: Set,
        double: bool,
        value: Cell<Option<f64>>,
    }

    /// An effect. It is its own parameter set; it and its clips share one property set.
    #[derive(Default)]
    pub struct Effect {
        clip: Set,
        params: RefCell<HashMap<String, Box<Param>>>,
        /// The size of its source picture; without one it has no clips.
        pub picture: Cell<Option<(f64, f64)>>,
    }

    impl Effect {
        pub fn props(&self) -> &Set {
            &self.clip
        }
        pub fn param_int(&self, param: &str, key: &str) -> Option<c_int> {
            self.params.borrow().get(param)?.props.int(key)
        }
        pub fn get(&self, param: &str) -> Option<f64> {
            self.params.borrow()[param].value.get()
        }
        pub fn set(&self, param: &str, v: f64) {
            self.params.borrow()[param].value.set(Some(v));
        }
    }

    unsafe fn text(s: *const c_char) -> String {
        unsafe { CStr::from_ptr(s) }.to_str().unwrap().into()
    }

    unsafe extern "C" fn set_pointer(_: Props, _: *const c_char, _: c_int, _: *mut c_void) -> Status {
        OK
    }
    unsafe extern "C" fn set_string(_: Props, _: *const c_char, _: c_int, _: *const c_char) -> Status {
        OK
    }
    unsafe extern "C" fn set_double(p: Props, key: *const c_char, _: c_int, v: c_double) -> Status {
        unsafe { (*p.cast::<Set>()).put_double(&text(key), v) };
        OK
    }
    unsafe extern "C" fn set_int(p: Props, key: *const c_char, _: c_int, v: c_int) -> Status {
        unsafe { (*p.cast::<Set>()).ints.borrow_mut().insert(text(key), v) };
        OK
    }
    unsafe extern "C" fn get_string(p: Props, key: *const c_char, _: c_int, out: *mut *mut c_char) -> Status {
        unsafe {
            let texts = (*p.cast::<Set>()).texts.borrow();
            let Some(v) = texts.get(&text(key)) else { return FAILED };
            *out = v.as_ptr().cast_mut();
        }
        OK
    }
    unsafe extern "C" fn get_double(p: Props, key: *const c_char, _: c_int, out: *mut c_double) -> Status {
        unsafe {
            let Some(v) = (*p.cast::<Set>()).double(&text(key)) else { return FAILED };
            *out = v;
        }
        OK
    }
    unsafe extern "C" fn get<T>(_: Props, _: *const c_char, _: c_int, _: *mut T) -> Status {
        FAILED
    }
    unsafe extern "C" fn define(set: ParamSet, kind: *const c_char, name: *const c_char, out: *mut Props) -> Status {
        unsafe {
            let new = Box::new(Param { props: Set::default(), double: text(kind) == "OfxParamTypeDouble", value: Cell::new(None) });
            *out = new.props.handle();
            (*set.cast::<Effect>()).params.borrow_mut().insert(text(name), new);
        }
        OK
    }
    unsafe extern "C" fn param_handle(set: ParamSet, name: *const c_char, out: *mut super::Param, _: *mut Props) -> Status {
        unsafe {
            let params = (*set.cast::<Effect>()).params.borrow();
            let Some(p) = params.get(&text(name)) else { return FAILED };
            *out = (&raw const **p).cast_mut().cast();
        }
        OK
    }
    /// A clip is its effect.
    unsafe extern "C" fn clip_handle(effect: *mut c_void, _: *const c_char, out: *mut *mut c_void, _: *mut Props) -> Status {
        unsafe {
            if (*effect.cast::<Effect>()).picture.get().is_none() {
                return FAILED;
            }
            *out = effect;
        }
        OK
    }
    unsafe extern "C" fn itself(effect: *mut c_void, out: *mut *mut c_void) -> Status {
        unsafe { *out = effect };
        OK
    }
    unsafe extern "C" fn effect_props(effect: super::Effect, out: *mut Props) -> Status {
        unsafe { *out = (*effect.cast::<Effect>()).clip.handle() };
        OK
    }
    unsafe extern "C" fn clip_define(effect: super::Effect, _: *const c_char, out: *mut Props) -> Status {
        unsafe { *out = (*effect.cast::<Effect>()).clip.handle() };
        OK
    }
    unsafe extern "C" fn no_image(_: Clip, _: c_double, _: *const RectD, _: *mut Props) -> Status {
        FAILED
    }
    unsafe extern "C" fn release(_: Props) -> Status {
        OK
    }
    unsafe extern "C" fn region(clip: Clip, _: c_double, out: *mut RectD) -> Status {
        unsafe {
            let Some((x2, y2)) = (*clip.cast::<Effect>()).picture.get() else { return FAILED };
            *out = RectD { x1: 0.0, y1: 0.0, x2, y2 };
        }
        OK
    }
    // The suite's functions with any number of arguments, which Rust can't define. These take the
    // arguments where a caller on x86-64 puts them.
    unsafe extern "C" fn get_value_at_time(p: super::Param, _: c_double, out: *mut c_void) -> Status {
        unsafe {
            let p = &*p.cast::<Param>();
            let Some(v) = p.value.get() else { return FAILED };
            if p.double { *out.cast::<f64>() = v } else { *out.cast::<c_int>() = v as c_int }
        }
        OK
    }
    /// Windows passes a fraction in the whole-number register as well.
    #[cfg(windows)]
    unsafe extern "C" fn set_value(p: super::Param, v: u64) -> Status {
        unsafe { store(p, v as c_int, f64::from_bits(v)) }
    }
    /// Linux passes whole numbers and fractions each in their own first register.
    #[cfg(not(windows))]
    unsafe extern "C" fn set_value(p: super::Param, whole: u64, fraction: f64) -> Status {
        unsafe { store(p, whole as c_int, fraction) }
    }
    unsafe fn store(p: super::Param, whole: c_int, fraction: f64) -> Status {
        let p = unsafe { &*p.cast::<Param>() };
        p.value.set(Some(if p.double { fraction } else { whole.into() }));
        OK
    }
    unsafe extern "C" fn edit_begin(_: ParamSet, _: *const c_char) -> Status {
        OK
    }
    unsafe extern "C" fn edit_end(_: ParamSet) -> Status {
        OK
    }

    unsafe extern "C" fn fetch_suite(_: Props, name: *const c_char, _: c_int) -> *const c_void {
        match unsafe { text(name) }.as_str() {
            "OfxPropertySuite" => (&raw const *Box::leak(Box::new(PropertySuite {
                set_pointer,
                set_string,
                set_double,
                set_int,
                _set_n: [null(); 4],
                get_pointer: get,
                get_string,
                get_double,
                get_int: get,
                _get_n: [null(); 4],
                _reset: null(),
                _get_dimension: null(),
            })))
                .cast(),
            "OfxParameterSuite" => (&raw const *Box::leak(Box::new(ParameterSuite {
                define,
                get_handle: param_handle,
                _set_get_property_set: null(),
                _get_property_set: null(),
                _get_value: null(),
                // SAFETY: called with the arguments these expect; see above.
                get_value_at_time: unsafe { std::mem::transmute::<*const (), unsafe extern "C" fn(super::Param, c_double, ...) -> Status>(get_value_at_time as *const ()) },
                _get_derivative_and_integral: [null(); 2],
                set_value: unsafe { std::mem::transmute::<*const (), unsafe extern "C" fn(super::Param, ...) -> Status>(set_value as *const ()) },
                _keys_and_copy: [null(); 7],
                edit_begin,
                edit_end,
            })))
                .cast(),
            "OfxImageEffectSuite" => (&raw const *Box::leak(Box::new(ImageEffectSuite {
                get_property_set: effect_props,
                get_param_set: itself,
                clip_define,
                clip_get_handle: clip_handle,
                clip_get_property_set: itself,
                clip_get_image: no_image,
                clip_release_image: release,
                clip_get_region_of_definition: region,
                _abort_and_memory: [null(); 5],
            })))
                .cast(),
            _ => null(),
        }
    }

    pub fn host() -> *mut OfxHost {
        Box::leak(Box::new(OfxHost { host: std::ptr::null_mut(), fetch_suite }))
    }
}
