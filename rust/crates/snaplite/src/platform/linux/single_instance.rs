//! At most one SnapLite runs. Opening the program again is a request to see something, so it always ends in a window: that of the
//! running copy, the question whether to replace an older one, or a message why there is none. The copies find each other by a name
//! on the bus.

use std::thread;
use std::time::Duration;

use snaplite_core::app::instance;
use snaplite_core::strings;

use super::bus::value::Value;
use super::{APP_ID, VERSION, app, bus, dialog, event_loop, x};
use crate::recording_control;
use crate::state::settings;

const PATH: &str = "/io/github/nhutruong_struct/SnapLite";
/// How long another copy may take to close; it may be finishing a video.
const CLOSE_MS: u64 = 15_000;
const STEP_MS: u64 = 100;

fn own_version() -> (u16, u16, u16) {
    let mut parts = VERSION.split('.').map(|p| p.parse().unwrap_or(0));
    let mut next = || parts.next().unwrap_or(0);
    (next(), next(), next())
}

fn tell_other(member: &str, body: Vec<Value>) -> Result<Vec<Value>, String> {
    bus::call(APP_ID, PATH, APP_ID, member, body)
}

/// Returns whether this process is the one to run. `silent` when it was started by the desktop: if another copy runs, there is
/// nothing to tell. `command` is what the running copy is to do.
pub fn enter(silent: bool, command: Option<&str>) -> bool {
    if bus::fd().is_none() || try_be_first() {
        return true;
    }
    if silent {
        return false;
    }
    settings(|_| ()); // for the language
    let version = tell_other("Version", vec![]).ok().and_then(|a| Some(a.first()?.text()?.to_owned())).unwrap_or_default();
    if version.is_empty() {
        // It does not answer: it is closing, or it hangs.
        return wait_for_the_end() || tell(strings::still_closing());
    }
    if instance::is_newer(own_version(), &format!("{} {version}", instance::NAME)) && command.is_none() {
        let is_recording = tell_other("IsRecording", vec![]).is_ok_and(|a| a.first().and_then(Value::number) == Some(1));
        let mut question = strings::replace_older(VERSION);
        if is_recording {
            question = question + "\n\n" + strings::replace_stops_recording();
        }
        if dialog::ask(0, &question, strings::yes(), strings::no(), !is_recording) {
            let _ = tell_other("Do", vec!["--exit".into()]);
            return wait_for_the_end() || tell(strings::older_still_runs());
        }
    }
    let answer = tell_other("Do", vec![command.unwrap_or_default().into()]);
    answer.is_err() && tell(strings::running_out_of_reach())
}

fn try_be_first() -> bool {
    bus::take_name(APP_ID)
}

fn wait_for_the_end() -> bool {
    (0..CLOSE_MS / STEP_MS).any(|_| {
        thread::sleep(Duration::from_millis(STEP_MS));
        try_be_first()
    })
}

/// Returns false, for "do not run".
fn tell(text: &str) -> bool {
    dialog::message(0, text);
    false
}

/// Answers the copies that are opened from now on.
pub fn answer() {
    bus::export(PATH, |m| {
        if m.interface != APP_ID {
            return None;
        }
        match m.member.as_str() {
            "Version" => Some(vec![VERSION.into()]),
            "IsRecording" => Some(vec![recording_control::is_recording().into()]),
            "Do" => {
                let command = m.body.first()?.text()?.to_owned();
                // The other copy waits for the answer.
                event_loop::soon(move || {
                    x::clicked_elsewhere();
                    app::obey(&command);
                });
                Some(vec![])
            }
            _ => None,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_knows_whether_it_is_newer() {
        let (major, minor, build) = own_version();
        assert_eq!(format!("{major}.{minor}.{build}"), VERSION);
        assert!(!instance::is_newer(own_version(), &format!("SnapLite {VERSION}")));
        assert!(instance::is_newer(own_version(), "SnapLite 1.6.1"));
    }
}
