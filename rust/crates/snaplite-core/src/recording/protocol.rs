//! What the app and its recorder, a process of its own, say to each other: one line of text for each message. When either of them
//! is gone, the other one hears the end of the lines.

use super::flow::{Command, RecordingRequest};
use super::plan::{RecordingEnd, RecordingIssues};
use super::setup::RecordingSetup;
use crate::corners::Corners;
use crate::geometry::Rect;
use crate::stamp::StampPlace;

/// What the recorder tells the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Report {
    /// It has a window and hears commands.
    Ready,
    /// The first frame is taken.
    Started,
    /// A pause began or ended.
    Paused(bool),
    /// The file is complete; it exits right after.
    Finished(RecordingEnd, RecordingIssues),
}

fn number<T: std::str::FromStr>(part: Option<&str>) -> Option<T> {
    part?.parse().ok()
}

/// A text as one word: spaces divide the parts of a line. A line has no word that is empty, so that is a dash.
fn to_word(text: &str) -> String {
    match text {
        "" => "-".into(),
        "-" => "%2D".into(),
        _ => text.replace('%', "%25").replace(' ', "%20"),
    }
}

fn from_word(word: &str) -> String {
    if word == "-" { String::new() } else { word.replace("%20", " ").replace("%2D", "-").replace("%25", "%") }
}

impl Command {
    pub fn to_line(&self) -> String {
        match self {
            Self::Start(request) => {
                let (a, s) = (request.area, request.setup);
                let switches: String = [s.system_sound, s.microphone, s.pointer, s.click_mark, s.click_sound, s.gif]
                    .map(|on| if on { '1' } else { '0' })
                    .into_iter()
                    .collect();
                let (watermark, path) = (to_word(&request.watermark), request.path.display());
                let corners = request.corners.to_word();
                let (fps, countdown, stamp) = (s.fps, s.countdown, s.stamp as u8);
                format!("start {} {} {} {} {fps} {countdown} {switches} {stamp} {corners} {watermark} {path}", a.l, a.t, a.r, a.b)
            }
            Self::TogglePause => "pause".into(),
            Self::Stop => "stop".into(),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        match line {
            "pause" => return Some(Self::TogglePause),
            "stop" => return Some(Self::Stop),
            _ => {}
        }
        let mut parts = line.strip_prefix("start ")?.splitn(11, ' ');
        let mut next = || number::<i32>(parts.next());
        let area = Rect::new(next()?, next()?, next()?, next()?);
        let (fps, countdown) = (next()?, next()?);
        let switches: Vec<bool> = parts.next()?.chars().map(|c| c == '1').collect();
        let &[system_sound, microphone, pointer, click_mark, click_sound, gif] = switches.as_slice() else { return None };
        let stamp = *StampPlace::ALL.get(number::<usize>(parts.next())?)?;
        let setup = RecordingSetup { fps, countdown, system_sound, microphone, pointer, click_mark, click_sound, gif, stamp };
        let corners = Corners::from_word(parts.next()?)?;
        Some(Self::Start(RecordingRequest { area, setup, corners, watermark: from_word(parts.next()?), path: parts.next()?.into() }))
    }
}

impl Report {
    pub fn to_line(self) -> String {
        match self {
            Self::Ready => "ready".into(),
            Self::Started => "started".into(),
            Self::Paused(paused) => format!("paused {}", paused as u8),
            Self::Finished(end, issues) => format!("finished {} {}", end as u8, issues.bits()),
        }
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let mut parts = line.split(' ');
        match parts.next()? {
            "ready" => Some(Self::Ready),
            "started" => Some(Self::Started),
            "paused" => Some(Self::Paused(number::<u8>(parts.next())? != 0)),
            "finished" => {
                let end = *RecordingEnd::ALL.get(number::<usize>(parts.next())?)?;
                Some(Self::Finished(end, RecordingIssues::from_bits(number(parts.next())?)))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_arrives_as_it_was_sent() {
        let setup = RecordingSetup {
            fps: 60,
            microphone: true,
            pointer: false,
            click_sound: true,
            stamp: StampPlace::Bottom,
            ..Default::default()
        };
        let texts = [
            (r"D:\Videos\SnapLite_2026-12-24.mp4", ""),
            (r"E:\Video = 動画\ảnh  của tôi 1.gif", " © Cty  ABC 100%20 "),
            ("/home/me/a b", "-"),
            ("/a", "%2D%25"),
        ];
        for (path, watermark) in texts {
            let area = Rect::new(-1920, 0, 5, 1080);
            let corners = Corners::round(area, watermark.len() as f32);
            let request = RecordingRequest { area, setup, corners, watermark: watermark.into(), path: path.into() };
            let line = Command::Start(request.clone()).to_line();
            assert!(!line.contains('\n'));
            assert_eq!(Command::from_line(&line), Some(Command::Start(request)));
        }
        for command in [Command::TogglePause, Command::Stop] {
            assert_eq!(Command::from_line(&command.to_line()), Some(command));
        }
    }

    #[test]
    fn every_report_arrives_as_it_was_sent() {
        let issues = RecordingIssues::NO_MICROPHONE | RecordingIssues::REDUCED;
        let ends = RecordingEnd::ALL.map(|end| Report::Finished(end, issues));
        for report in [Report::Ready, Report::Started, Report::Paused(true), Report::Paused(false)].into_iter().chain(ends) {
            assert_eq!(Report::from_line(&report.to_line()), Some(report));
        }
    }

    #[test]
    fn nonsense_is_not_a_message() {
        for line in
            ["", "start", "start 1 2 3", "start 1 2 3 4 30 3 11 0 - x", "start 1 2 3 4 30 3 111111 9 - x", "finished", "finished 99 0"]
        {
            assert_eq!(Command::from_line(line), None, "{line}");
            assert_eq!(Report::from_line(line), None, "{line}");
        }
    }
}
