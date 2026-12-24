//! What copies of SnapLite tell each other through the title of their hidden main window, by which a newer one knows that
//! it may offer to replace the one that runs.

pub const NAME: &str = "SnapLite";
/// The title of a copy that is closing, perhaps still finishing a video: messages to it go nowhere.
pub const CLOSING: &str = "SnapLite closing";

/// Major, minor, build and revision; a part that a title does not have is -1, which is older than 0.
pub type Version = [i32; 4];

pub fn title(major: u16, minor: u16, build: u16) -> String {
    format!("{NAME} {major}.{minor}.{build}")
}

/// Versions before 1.5.0 did not write theirs.
pub fn version_in(title: &str) -> Version {
    let parse = |text: &str| {
        let mut version = [-1; 4];
        let mut count = 0;
        for part in text.split('.') {
            *version.get_mut(count)? = part.trim().parse().ok().filter(|&n| n >= 0)?;
            count += 1;
        }
        (count >= 2).then_some(version)
    };
    title.strip_prefix(NAME).and_then(|rest| rest.strip_prefix(' ')).and_then(parse).unwrap_or([0, 0, 0, -1])
}

pub fn is_newer(own: (u16, u16, u16), title: &str) -> bool {
    [own.0.into(), own.1.into(), own.2.into(), -1] > version_in(title)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_exe_is_recognized() {
        for (running, newer) in [
            ("SnapLite", true), // before 1.5.0
            ("SnapLite 1.5.0", true),
            ("SnapLite 1.9.9", true),
            ("SnapLite 1.10.0", false),
            ("SnapLite 1.10.1", false),
            ("SnapLite 2.0.0", false),
            ("", true),
            ("SnapLite something", true),
        ] {
            assert_eq!(is_newer((1, 10, 0), running), newer, "{running}");
        }
    }

    #[test]
    fn the_window_title_carries_the_version() {
        let own = title(1, 6, 1);
        assert!(!is_newer((1, 6, 1), &own));
        assert_eq!(version_in(&own), [1, 6, 1, -1]);
        assert_ne!(own, CLOSING);
    }
}
