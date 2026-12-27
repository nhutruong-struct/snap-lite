//! The layout of the settings and the start window is in `snaplite-core`. Here it is tried with the real letters of each system.

pub use snaplite_core::app::settings_layout::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::install_for_tests;
    use snaplite_core::app::settings::Settings;
    use snaplite_core::app::update::Update;
    use snaplite_core::geometry::Rect;
    use snaplite_core::stamp::StampPlace;
    use snaplite_core::strings::{self, Language};
    use snaplite_core::text::{self, Font};
    use std::collections::HashSet;
    use std::sync::{Mutex, PoisonError};

    fn defaults() -> Settings {
        Settings::new("/home/someone/Pictures".into(), "/home/someone/Videos".into())
    }

    /// The language is one for all threads, and tests run side by side.
    static LANGUAGE: Mutex<()> = Mutex::new(());

    fn every_layout(check: impl Fn(&Layout)) {
        let _alone = LANGUAGE.lock().unwrap_or_else(PoisonError::into_inner);
        install_for_tests();
        for language in Language::ALL {
            strings::set_language(language);
            let usual = |taken: &str| Desktop::usual(taken.to_owned());
            let other = |keys| Desktop {
                keys,
                shows_icons: false,
                clicks_unknown: true,
                pointer_unknown: true,
                missing: vec![Permission::Screen, Permission::Parts],
                shortcut: Some(true),
                update: Update::Unknown,
            };
            let refused = || other(Keys::Refused("snaplite --capture".into()));
            for desktop in [usual(""), other(Keys::Listed(true))] {
                check(&Layout::settings(&defaults(), true, "2.0.0", &desktop));
            }
            let v = || "10.20.30".to_owned();
            use Update::{Busy, ByHand, Checking, Damaged, Found, Handed, Loading, Newest, Offline};
            for update in [Checking, Newest, Found(v()), Busy(v()), Loading(v()), Handed(v()), Offline, ByHand(v()), Damaged] {
                check(&Layout::settings(&defaults(), true, "2.0.0", &Desktop { update, ..usual("") }));
            }
            for desktop in [usual(""), usual("Shift+PrtSc, Ctrl+PrtSc"), other(Keys::Listed(false)), refused()] {
                for program in
                    [r"C:\Users\someone\Downloads\SnapLite.exe", "/Applications/SnapLite.app", "/Users/someone/Downloads/SnapLite.app"]
                {
                    check(&Layout::start(&defaults(), false, &desktop, program));
                }
            }
        }
        strings::set_language(Language::Vietnamese);
    }

    #[test]
    fn the_move_note_is_hidden_when_the_app_is_already_in_applications_on_mac() {
        let _alone = LANGUAGE.lock().unwrap_or_else(PoisonError::into_inner);
        install_for_tests();
        strings::set_language(Language::Vietnamese);
        let desktop = Desktop::usual(String::new());
        let shows_note = |program| Layout::start(&defaults(), false, &desktop, program).controls.iter().any(|c| c.id == id::SHOW_FILE);
        let hidden = cfg!(target_os = "macos");
        assert_eq!(shows_note("/Applications/SnapLite.app"), !hidden);
        assert_eq!(shows_note("/Users/someone/Applications/SnapLite.app"), !hidden);
        assert!(shows_note("/Users/someone/Downloads/SnapLite.app"));
        assert!(shows_note(r"C:\Users\someone\Downloads\SnapLite.exe"));
        strings::set_language(Language::Vietnamese);
    }

    #[test]
    fn nothing_overlaps_and_everything_is_in_the_window() {
        every_layout(|l| {
            let window = Rect::new(0, 0, l.width, l.height);
            for (i, a) in l.controls.iter().enumerate() {
                assert!(window.contains_rect(a.rect), "{} at {:?}", a.text, a.rect);
                for b in &l.controls[..i] {
                    let together = a.page == b.page || a.page.is_none() || b.page.is_none();
                    assert!(!together || !a.rect.intersects(b.rect), "{} and {}", a.text, b.text);
                }
            }
        });
    }

    #[test]
    fn every_number_is_there_once_and_one_choice_is_on() {
        every_layout(|l| {
            let ids: Vec<i32> = l.controls.iter().map(|c| c.id).filter(|&id| id != 0).collect();
            assert_eq!(ids.len(), ids.iter().collect::<HashSet<_>>().len());
            let mut on = 0;
            for c in l.controls.iter().filter(|c| c.kind == Kind::Segment) {
                on = if c.first { 0 } else { on } + c.on as i32;
                assert!(!c.last || on == 1, "the choices that end with {}", c.text);
            }
        });
    }

    /// Texts are shown in one line of what they are given; only the paragraph and what is shortened may be longer.
    #[test]
    fn every_text_fits_where_it_is_shown() {
        every_layout(|l| {
            for c in &l.controls {
                let room = c.rect.width()
                    - match c.kind {
                        Kind::Nav => 42 + 4,
                        Kind::Switch => 40 + 8,
                        Kind::Button | Kind::Primary => 12,
                        Kind::Segment => 4,
                        Kind::Key => 6,
                        Kind::Field | Kind::Shortcut => 18,
                        _ => 0,
                    };
                let size = match c.kind {
                    Kind::Header | Kind::Hint => 12,
                    Kind::Title => 22,
                    _ => 14,
                };
                let shortened = c.shortened != Shortened::Never && c.kind == Kind::Hint;
                if c.kind != Kind::Paragraph && c.place == StampPlace::None && !shortened && c.id != id::VIDEO_FOLDER && c.id != id::FOLDER
                {
                    let width = text::width(&c.text, Font::label(size));
                    assert!(width <= room, "\"{}\" needs {width} px of {room}", c.text);
                }
            }
        });
    }
}
