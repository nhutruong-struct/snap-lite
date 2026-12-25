//! Libraries of the desktop, opened when they are first needed: SnapLite starts without them and can say what is missing.

use std::ffi::{CStr, c_void};

/// The first of these files that is there. It stays open until the program ends.
pub fn open(names: &[&CStr]) -> Option<*mut c_void> {
    // SAFETY: the names end with a zero.
    names.iter().map(|name| unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) }).find(|library| !library.is_null())
}

pub fn symbol(library: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    // SAFETY: the library is open, and the name ends with a zero.
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

/// A struct with functions of a library, and `get`, which returns it, or `None` where the system does not have all of them.
macro_rules! library {
    ($(#[$about:meta])* $name:ident, [$($file:literal),+], { $(fn $function:ident($($argument:ty),* $(,)?) $(-> $result:ty)?;)* }) => {
        $(#[$about])*
        #[allow(clippy::type_complexity)]
        pub struct $name {
            $(pub $function: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
        }

        impl $name {
            pub fn get() -> Option<&'static Self> {
                static LOADED: std::sync::OnceLock<Option<$name>> = std::sync::OnceLock::new();
                let load = || {
                    let library = $crate::platform::linux::library::open(&[$($file),+])?;
                    Some(Self {
                        $($function: {
                            let name = std::ffi::CStr::from_bytes_with_nul(concat!(stringify!($function), "\0").as_bytes()).ok()?;
                            let found = $crate::platform::linux::library::symbol(library, name)?;
                            // SAFETY: the header of the library declares the function like this.
                            unsafe {
                                std::mem::transmute::<*mut std::ffi::c_void, unsafe extern "C" fn($($argument),*) $(-> $result)?>(found)
                            }
                        },)*
                    })
                };
                LOADED.get_or_init(load).as_ref()
            }
        }
    };
}

pub(super) use library;
