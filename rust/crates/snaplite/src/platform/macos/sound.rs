//! The sound of a picture that was taken: the one that macOS makes for its own.

use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_app_kit::NSSound;
use objc2_foundation::{NSString, ns_string};

/// Not promised by Apple, but there since Mac OS X 10.2.
const SHUTTER: &str = "/System/Library/Components/CoreAudio.component/Contents/SharedSupport/SystemSounds/system/Screen Capture.aif";

thread_local!(static PLAYING: std::cell::RefCell<Option<Retained<NSSound>>> = const { std::cell::RefCell::new(None) });

/// Does not wait for its end.
pub fn play_shutter() {
    let own = NSSound::initWithContentsOfFile_byReference(NSSound::alloc(), &NSString::from_str(SHUTTER), true);
    let Some(sound) = own.or_else(|| NSSound::soundNamed(ns_string!("Tink"))) else { return };
    sound.play();
    // It has to live for as long as it is heard.
    PLAYING.set(Some(sound));
}
