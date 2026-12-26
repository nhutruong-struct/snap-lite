//! GStreamer, which desktops bring along for their own videos: it encodes what SnapLite records, and hands over the pictures of the
//! screen on Wayland. It is loaded when a recording needs it.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::time::Duration;

use super::super::library::library;

type Object = *mut c_void;

const STATE_NULL: c_int = 1;
const STATE_PLAYING: c_int = 4;
const END_OF_STREAM: u32 = 1;
const ERROR: u32 = 2;
const READ: c_int = 1;
const TIME: c_int = 3;
/// No time at all, or no end of waiting.
const NONE: u64 = u64::MAX;
/// Of a buffer that cannot be decoded without others before it.
const DELTA_UNIT: u32 = 1 << 13;

library!(Api, [c"libgstapp-1.0.so.0"], {
    fn gst_init_check(*mut c_int, *mut c_void, *mut *mut GError) -> c_int;
    fn gst_element_factory_find(*const c_char) -> Object;
    fn gst_parse_launch(*const c_char, *mut *mut GError) -> Object;
    fn gst_bin_get_by_name(Object, *const c_char) -> Object;
    fn gst_util_set_object_arg(Object, *const c_char, *const c_char);
    fn gst_element_set_state(Object, c_int) -> c_int;
    fn gst_element_get_bus(Object) -> Object;
    fn gst_bus_timed_pop_filtered(Object, u64, u32) -> *mut Message;
    fn gst_message_parse_error(*mut Message, *mut *mut GError, *mut *mut c_char);
    fn gst_mini_object_unref(*mut c_void);
    fn gst_object_unref(Object);
    fn gst_buffer_new_wrapped_full(c_int, *const c_void, usize, usize, usize, *mut c_void, unsafe extern "C" fn(*mut c_void)) -> *mut Buffer;
    fn gst_buffer_map(*mut Buffer, *mut Map, c_int) -> c_int;
    fn gst_buffer_unmap(*mut Buffer, *mut Map);
    fn gst_app_src_push_buffer(Object, *mut Buffer) -> c_int;
    fn gst_app_src_end_of_stream(Object) -> c_int;
    fn gst_app_sink_try_pull_sample(Object, u64) -> *mut c_void;
    fn gst_sample_get_buffer(*mut c_void) -> *mut Buffer;
    fn gst_sample_get_caps(*mut c_void) -> *mut c_void;
    fn gst_caps_get_structure(*mut c_void, u32) -> *mut c_void;
    fn gst_structure_get_int(*mut c_void, *const c_char, *mut c_int) -> c_int;
    fn gst_structure_get_value(*mut c_void, *const c_char) -> *const c_void;
    fn g_value_get_boxed(*const c_void) -> *mut c_void;
    fn gst_sample_get_segment(*mut c_void) -> *mut c_void;
    fn gst_segment_to_running_time(*mut c_void, c_int, u64) -> u64;
    fn g_error_free(*mut GError);
    fn g_free(*mut c_void);
});

#[repr(C)]
pub struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

/// The beginning of everything that is passed along a pipeline.
#[repr(C)]
pub struct MiniObject {
    kind: usize,
    count: c_int,
    lock: c_int,
    flags: u32,
    functions: [*const c_void; 3],
    number: u32,
    pointer: *const c_void,
}

#[repr(C)]
pub struct Message {
    object: MiniObject,
    kind: u32,
}

#[repr(C)]
pub struct Buffer {
    object: MiniObject,
    pool: *const c_void,
    pts: u64,
    dts: u64,
    duration: u64,
}

#[repr(C)]
pub struct Map {
    memory: *const c_void,
    flags: c_int,
    data: *const u8,
    size: usize,
    room: usize,
    reserved: [*const c_void; 8],
}

/// GStreamer, once it is loaded and ready. It looks for its plugins the first time that anyone uses it, which can take seconds.
fn api() -> Option<&'static Api> {
    static READY: OnceLock<bool> = OnceLock::new();
    let api = Api::get()?;
    // SAFETY: there is nothing on the command line for it.
    READY.get_or_init(|| unsafe { (api.gst_init_check)(null_mut(), null_mut(), null_mut()) } != 0).then_some(api)
}

impl Api {
    /// What an error says; it is gone afterwards.
    unsafe fn take(&self, error: *mut GError) -> Option<String> {
        if error.is_null() {
            return None;
        }
        // SAFETY: the text belongs to the error, which is freed once.
        unsafe {
            let text = CStr::from_ptr((*error).message).to_string_lossy().into_owned();
            (self.g_error_free)(error);
            Some(text)
        }
    }
}

/// Whether there is an element with that name.
pub fn has(element: &str) -> bool {
    let (Some(api), Ok(name)) = (api(), CString::new(element)) else { return false };
    // SAFETY: the name ends with a zero, and what is found is given back.
    unsafe {
        let found = (api.gst_element_factory_find)(name.as_ptr());
        if !found.is_null() {
            (api.gst_object_unref)(found);
        }
        !found.is_null()
    }
}

/// An element of a pipeline.
pub struct Element {
    api: &'static Api,
    object: Object,
}

// SAFETY: GStreamer's objects may be used from every thread.
unsafe impl Send for Element {}
unsafe impl Sync for Element {}

impl Drop for Element {
    fn drop(&mut self) {
        // SAFETY: this was the last use.
        unsafe { (self.api.gst_object_unref)(self.object) };
    }
}

/// A chain of elements that work on threads of their own.
pub struct Pipeline {
    /// Dropped before the pipeline itself.
    bus: Element,
    whole: Element,
}

impl Pipeline {
    /// `description` is what one would write after gst-launch. A setting that an element does not have in this version is left out.
    pub fn new(description: &str) -> Result<Self, String> {
        let api = api().ok_or("GStreamer is not there")?;
        let text = CString::new(description).map_err(|e| e.to_string())?;
        let mut error = null_mut();
        // SAFETY: what is returned belongs to this pipeline.
        unsafe {
            let object = (api.gst_parse_launch)(text.as_ptr(), &mut error);
            let why = api.take(error);
            if object.is_null() {
                return Err(why.unwrap_or_else(|| "no pipeline".into()));
            }
            if let Some(why) = why {
                crate::trace::mark(&format!("GStreamer: {why}"));
            }
            let whole = Element { api, object };
            Ok(Self { bus: Element { api, object: (api.gst_element_get_bus)(object) }, whole })
        }
    }

    pub fn element(&self, name: &CStr) -> Option<Element> {
        let api = self.whole.api;
        // SAFETY: the name ends with a zero.
        let object = unsafe { (api.gst_bin_get_by_name)(self.whole.object, name.as_ptr()) };
        (!object.is_null()).then(|| Element { api, object })
    }

    pub fn play(&self) -> Result<(), String> {
        // SAFETY: the pipeline is there.
        let result = unsafe { (self.whole.api.gst_element_set_state)(self.whole.object, STATE_PLAYING) };
        if result == 0 { Err(self.error().unwrap_or_else(|| "it does not start".into())) } else { Ok(()) }
    }

    /// The next message of these kinds.
    fn hear(&self, kinds: u32, patience: Duration) -> Option<Result<(), String>> {
        let api = self.whole.api;
        // SAFETY: a message is given back after it was read.
        unsafe {
            let message = (api.gst_bus_timed_pop_filtered)(self.bus.object, patience.as_nanos() as u64, kinds);
            if message.is_null() {
                return None;
            }
            let result = if (*message).kind == ERROR {
                let (mut error, mut details) = (null_mut(), null_mut());
                (api.gst_message_parse_error)(message, &mut error, &mut details);
                let mut text = api.take(error).unwrap_or_default();
                if !details.is_null() {
                    text = format!("{text} {}", CStr::from_ptr(details).to_string_lossy());
                    (api.g_free)(details.cast());
                }
                Err(text)
            } else {
                Ok(())
            };
            (api.gst_mini_object_unref)(message.cast());
            Some(result)
        }
    }

    /// What went wrong since the last time, if anything did.
    pub fn error(&self) -> Option<String> {
        self.hear(ERROR, Duration::ZERO)?.err()
    }

    /// Waits until everything that was put in has come out at the end.
    pub fn finish(&self, patience: Duration) -> Result<(), String> {
        self.hear(ERROR | END_OF_STREAM, patience).unwrap_or_else(|| Err("it does not come to an end".into()))
    }

    /// Whether it came to its end.
    pub fn is_over(&self) -> bool {
        self.hear(ERROR | END_OF_STREAM, Duration::ZERO).is_some()
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        // SAFETY: all its threads are over when this returns.
        unsafe { (self.whole.api.gst_element_set_state)(self.whole.object, STATE_NULL) };
    }
}

unsafe extern "C" fn give_back(owner: *mut c_void) {
    // SAFETY: it was made by `push`, and this is called once.
    drop(unsafe { Box::from_raw(owner.cast::<Box<dyn Send>>()) });
}

impl Element {
    pub fn set(&self, name: &CStr, value: &str) {
        let Ok(value) = CString::new(value) else { return };
        // SAFETY: both end with a zero.
        unsafe { (self.api.gst_util_set_object_arg)(self.object, name.as_ptr(), value.as_ptr()) };
    }

    /// Hands data to an `appsrc`, without copying it. `time` and `duration` are in 100 ns units. Returns whether it was taken.
    ///
    /// # Safety
    /// The data must stay as it is until `owner` is dropped, which happens on any thread.
    pub unsafe fn push(&self, data: *const u8, length: usize, owner: Box<dyn Send>, time: i64, duration: i64) -> bool {
        let owner = Box::into_raw(Box::new(owner)).cast();
        // SAFETY: promised by the caller; the buffer belongs to the element afterwards.
        unsafe {
            let buffer = (self.api.gst_buffer_new_wrapped_full)(0, data.cast(), length, 0, length, owner, give_back);
            (*buffer).pts = time as u64 * 100;
            (*buffer).dts = (*buffer).pts;
            (*buffer).duration = duration as u64 * 100;
            (self.api.gst_app_src_push_buffer)(self.object, buffer) == 0
        }
    }

    /// Nothing more comes from this `appsrc`.
    pub fn end(&self) {
        // SAFETY: it is there.
        unsafe { (self.api.gst_app_src_end_of_stream)(self.object) };
    }

    /// What comes next out of an `appsink`.
    pub fn pull(&self, patience: Duration) -> Option<Sample> {
        self.pull_within(patience.as_nanos() as u64)
    }

    /// The same, however long it takes. `None` when nothing more comes.
    pub fn next(&self) -> Option<Sample> {
        self.pull_within(NONE)
    }

    fn pull_within(&self, time: u64) -> Option<Sample> {
        // SAFETY: what is returned belongs to the sample.
        let object = unsafe { (self.api.gst_app_sink_try_pull_sample)(self.object, time) };
        (!object.is_null()).then(|| Sample { api: self.api, object })
    }
}

/// What came out of a pipeline: a picture with 32 bits per pixel, or something encoded.
pub struct Sample {
    api: &'static Api,
    object: *mut c_void,
}

// SAFETY: nobody changes it any more.
unsafe impl Send for Sample {}

impl Sample {
    /// Its description.
    fn about(&self) -> *mut c_void {
        // SAFETY: every sample has one.
        unsafe { (self.api.gst_caps_get_structure)((self.api.gst_sample_get_caps)(self.object), 0) }
    }

    pub fn size(&self) -> Option<(i32, i32)> {
        let number = |name: &CStr| {
            let mut value = 0;
            // SAFETY: the description belongs to the sample.
            let found = unsafe { (self.api.gst_structure_get_int)(self.about(), name.as_ptr(), &mut value) };
            (found != 0 && value > 0).then_some(value)
        };
        Some((number(c"width")?, number(c"height")?))
    }

    /// Shows its rows to `use_it`, with the number of bytes from one to the next.
    pub fn read(&self, use_it: impl FnOnce(&[u8], usize)) -> bool {
        let Some((_, height)) = self.size() else { return false };
        self.map(self.buffer(), |bytes| use_it(bytes, bytes.len() / height as usize)).is_some()
    }

    /// Shows all its bytes to `use_it`.
    pub fn bytes<R>(&self, use_it: impl FnOnce(&[u8]) -> R) -> Option<R> {
        self.map(self.buffer(), use_it)
    }

    /// What a decoder has to know before the first of these.
    pub fn setup(&self) -> Option<Vec<u8>> {
        // SAFETY: the value belongs to the description, and this one is always a buffer.
        let buffer = unsafe {
            let value = (self.api.gst_structure_get_value)(self.about(), c"codec_data".as_ptr());
            if value.is_null() { null_mut() } else { (self.api.g_value_get_boxed)(value) }
        };
        self.map(buffer.cast(), <[u8]>::to_vec)
    }

    /// When it is shown or heard and for how long, in 100 ns units from the start of the pipeline.
    pub fn time(&self) -> (i64, i64) {
        let buffer = self.buffer();
        if buffer.is_null() {
            return (0, 0);
        }
        // SAFETY: the buffer and what its times are counted from belong to the sample.
        let (time, duration) = unsafe {
            let segment = (self.api.gst_sample_get_segment)(self.object);
            ((self.api.gst_segment_to_running_time)(segment, TIME, (*buffer).pts), (*buffer).duration)
        };
        let known = |t: u64| if t == NONE { 0 } else { (t / 100) as i64 };
        (known(time), known(duration))
    }

    /// Whether it can be decoded without those before it.
    pub fn stands_alone(&self) -> bool {
        let buffer = self.buffer();
        // SAFETY: the buffer belongs to the sample.
        !buffer.is_null() && unsafe { (*buffer).object.flags } & DELTA_UNIT == 0
    }

    fn buffer(&self) -> *mut Buffer {
        // SAFETY: the sample is there.
        unsafe { (self.api.gst_sample_get_buffer)(self.object) }
    }

    fn map<R>(&self, buffer: *mut Buffer, use_it: impl FnOnce(&[u8]) -> R) -> Option<R> {
        // SAFETY: the buffer is part of this sample, and its bytes are there until it is not mapped any more.
        unsafe {
            let mut map: Map = std::mem::zeroed();
            if buffer.is_null() || (self.api.gst_buffer_map)(buffer, &mut map, READ) == 0 {
                return None;
            }
            let bytes = if map.data.is_null() { &[] } else { std::slice::from_raw_parts(map.data, map.size) };
            let result = use_it(bytes);
            (self.api.gst_buffer_unmap)(buffer, &mut map);
            Some(result)
        }
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        // SAFETY: this was the last use.
        unsafe { (self.api.gst_mini_object_unref)(self.object) };
    }
}
