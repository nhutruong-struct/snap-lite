//! The sound of a picture that was taken, from the theme of the desktop. libcanberra plays it, which GNOME and KDE bring along for
//! their own sounds; without it nothing is heard.

use std::ffi::{c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::OnceLock;

use super::library::library;
use crate::state::settings;

library!(Canberra, [c"libcanberra.so.0"], {
    fn ca_context_create(*mut *mut c_void) -> c_int;
    fn ca_context_play_full(*mut c_void, u32, *mut c_void, *const c_void, *mut c_void) -> c_int;
    fn ca_proplist_create(*mut *mut c_void) -> c_int;
    fn ca_proplist_sets(*mut c_void, *const c_char, *const c_char) -> c_int;
    fn ca_proplist_destroy(*mut c_void) -> c_int;
});

/// Does not wait for its end.
pub fn play_shutter() {
    /// A connection to the sound of the desktop, kept until the program ends. Zero where there is none.
    static CONTEXT: OnceLock<usize> = OnceLock::new();
    if !settings(|s| s.capture_sound) {
        return;
    }
    let Some(api) = Canberra::get() else { return };
    // SAFETY: as its header says. The list is copied by `ca_context_play_full`, and the texts end with a zero.
    unsafe {
        let context = *CONTEXT.get_or_init(|| {
            let mut context = null_mut();
            if (api.ca_context_create)(&mut context) == 0 { context as usize } else { 0 }
        });
        let mut about = null_mut();
        if context == 0 || (api.ca_proplist_create)(&mut about) != 0 {
            return;
        }
        for (name, value) in
            [(c"event.id", c"screen-capture"), (c"event.description", c"SnapLite"), (c"canberra.cache-control", c"permanent")]
        {
            (api.ca_proplist_sets)(about, name.as_ptr(), value.as_ptr());
        }
        (api.ca_context_play_full)(context as *mut c_void, 0, about, std::ptr::null(), null_mut());
        (api.ca_proplist_destroy)(about);
    }
}
