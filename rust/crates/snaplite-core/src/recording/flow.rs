//! The app's side of a recording: the recorder starts while the user chooses the area, so that it is ready when they have
//! chosen. The methods say what the owner has to tell the recorder.

use std::path::{Path, PathBuf};

use super::plan::{RecordingEnd, RecordingIssues};
use super::setup::RecordingSetup;
use crate::corners::Corners;
use crate::geometry::Rect;
use crate::strings;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecordingStage {
    /// No recorder.
    #[default]
    Idle,
    /// The user is choosing what to record while the recorder gets ready.
    Choosing,
    /// The area is chosen; waiting for the first frame.
    Starting,
    Recording,
    /// Finishing the file, or closing a recorder that was not needed.
    Stopping,
}

/// One recording the user asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingRequest {
    /// In screen pixels.
    pub area: Rect,
    pub setup: RecordingSetup,
    /// Of the window that is recorded, in screen pixels too: what is outside them is not in the video.
    pub corners: Corners,
    /// The text all over it, or nothing.
    pub watermark: String,
    pub path: PathBuf,
}

/// What the recorder has to be told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Start(RecordingRequest),
    /// Pauses the recording, or goes on with a paused one.
    TogglePause,
    /// Stops the recording, or closes the recorder when nothing was started.
    Stop,
}

#[derive(Default)]
pub struct RecordingFlow {
    stage: RecordingStage,
    launched: bool,
    ready: bool,
    stop_sent: bool,
    queued: bool,
    paused: bool,
    pending: Option<RecordingRequest>,
    path: Option<PathBuf>,
}

impl RecordingFlow {
    pub fn stage(&self) -> RecordingStage {
        self.stage
    }

    /// The file being recorded, once the area is chosen.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether the recording stands still, as the recorder last said.
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The user wants to choose an area: true to open the overlay now. A recorder left over from a choice that was just
    /// cancelled is used again if it has not been told to close yet. While one is closing or saving, the choice waits:
    /// [`take_queued`](Self::take_queued) says when to open the overlay.
    pub fn choose(&mut self) -> bool {
        if self.stage == RecordingStage::Stopping && self.path.is_none() && !self.stop_sent {
            self.stage = RecordingStage::Choosing;
            return true;
        }
        if self.stage == RecordingStage::Stopping {
            self.queued = true;
        }
        if self.stage != RecordingStage::Idle {
            return false;
        }
        self.stage = RecordingStage::Choosing;
        self.pending = None;
        self.path = None;
        true
    }

    /// After a recorder has gone: whether the user asked to record again meanwhile. Asks only once.
    pub fn take_queued(&mut self) -> bool {
        if !self.queued || self.stage != RecordingStage::Idle {
            return false;
        }
        self.queued = false;
        true
    }

    /// Once the overlay is up: true when the owner has to start the recorder now. If that fails, it says so with
    /// [`launch_failed`](Self::launch_failed).
    pub fn launch(&mut self) -> bool {
        if self.stage != RecordingStage::Choosing || self.launched {
            return false;
        }
        self.launched = true;
        true
    }

    pub fn launch_failed(&mut self) {
        self.launched = false;
        self.stage = RecordingStage::Idle;
    }

    fn stop(&mut self) -> Command {
        self.stop_sent = true;
        Command::Stop
    }

    /// The overlay closed: with something to record, or `None` when the user cancelled or the overlay could not be opened
    /// at all.
    pub fn chosen(&mut self, chosen: Option<RecordingRequest>) -> Option<Command> {
        if self.stage != RecordingStage::Choosing {
            return None;
        }
        let Some(request) = chosen else {
            // Without a recorder there is nothing to wait for.
            if !self.launched {
                self.reset();
            } else {
                self.stage = RecordingStage::Stopping;
            }
            return self.ready.then(|| self.stop());
        };
        self.stage = RecordingStage::Starting;
        self.path = Some(request.path.clone());
        if self.ready {
            return Some(Command::Start(request));
        }
        self.pending = Some(request);
        None
    }

    /// The recorder has prepared the GPU and the encoder.
    pub fn ready(&mut self) -> Option<Command> {
        if self.ready {
            return None;
        }
        self.ready = true;
        if self.stage == RecordingStage::Stopping { Some(self.stop()) } else { self.pending.take().map(Command::Start) }
    }

    pub fn started(&mut self) {
        if self.stage == RecordingStage::Starting {
            self.stage = RecordingStage::Recording;
        }
    }

    /// The user asked to pause or to go on. `None` when nothing is being recorded.
    pub fn toggle_pause(&mut self) -> Option<Command> {
        (self.stage == RecordingStage::Recording).then_some(Command::TogglePause)
    }

    /// The recorder paused or went on, also when the user used its own bar for that.
    pub fn pause_changed(&mut self, paused: bool) {
        if self.stage == RecordingStage::Recording {
            self.paused = paused;
        }
    }

    /// The user asked to stop. `None` when there is nothing to stop; else what to tell the recorder, if anything.
    pub fn request_stop(&mut self) -> Option<Option<Command>> {
        if !matches!(self.stage, RecordingStage::Starting | RecordingStage::Recording) {
            return None;
        }
        self.stage = RecordingStage::Stopping;
        self.paused = false;
        // Before it is ready the recorder has not been told the area yet: it just closes.
        self.pending = None;
        Some(self.ready.then(|| self.stop()))
    }

    /// The recorder said how it ended; it exits right after. True when it ended on its own while the user was still
    /// choosing, which only a failure does: the user has to be told, and the overlay closed.
    pub fn finished(&mut self) -> bool {
        let failed = self.stage == RecordingStage::Choosing;
        self.reset();
        failed
    }

    fn reset(&mut self) {
        self.stage = RecordingStage::Idle;
        (self.launched, self.ready, self.stop_sent, self.pending, self.paused) = (false, false, false, None, false);
    }

    /// The recorder is gone. True when that was not expected: what was recorded may be cut short, or, while the user is
    /// still choosing, it failed to start and the overlay has to close.
    pub fn exited(&mut self) -> bool {
        let unexpected = matches!(self.stage, RecordingStage::Choosing | RecordingStage::Starting | RecordingStage::Recording)
            || (self.stage == RecordingStage::Stopping && self.path.is_some());
        self.reset();
        unexpected
    }
}

/// What the user is told when a recording ends, and which file a click on the notification opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordingReport {
    pub title: &'static str,
    pub text: String,
    pub warning: bool,
    pub file: Option<PathBuf>,
}

impl RecordingReport {
    /// `None` when there is nothing to say: the user cancelled, or nothing was recorded. `exists` is whether the file is
    /// there.
    pub fn new(end: RecordingEnd, issues: RecordingIssues, path: &Path, exists: bool) -> Option<Self> {
        let name = path.to_string_lossy();
        let notes = if issues.is_empty() { String::new() } else { format!("\n{}", issues.long_text()) };
        let report = |title, text: String, warning, file: bool| Some(Self { title, text, warning, file: file.then(|| path.to_path_buf()) });
        match end {
            RecordingEnd::Saved => report(strings::video_saved_title(), strings::saved_text(&name) + &notes, !issues.is_empty(), true),
            RecordingEnd::DisplayChanged => report(strings::display_changed_title(), strings::saved_text(&name) + &notes, true, true),
            RecordingEnd::DiskFull => {
                let text = if exists { strings::saved_text(&name) } else { name.into_owned() };
                report(strings::disk_full_title(), text, true, exists)
            }
            // Something broke after frames were written: they are in the file, which stays playable up to there.
            RecordingEnd::CutShort if exists => report(strings::recording_failed_title(), strings::recording_cut_short(&name), true, true),
            RecordingEnd::Failed | RecordingEnd::CutShort => {
                report(strings::recording_failed_title(), strings::recording_failed_text().into(), true, false)
            }
            RecordingEnd::NoMediaFoundation => {
                report(strings::no_media_foundation_title(), strings::no_media_foundation_text().into(), true, false)
            }
            RecordingEnd::EncoderBusy => {
                let saved = if exists { format!("\n{}", strings::saved_text(&name)) } else { String::new() };
                report(strings::encoder_busy_title(), strings::encoder_busy_text().to_owned() + &saved, true, exists)
            }
            RecordingEnd::NothingRecorded => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(path: &str) -> RecordingRequest {
        RecordingRequest {
            area: Rect::new(10, 20, 330, 260),
            setup: RecordingSetup::default(),
            corners: Corners::default(),
            watermark: String::new(),
            path: path.into(),
        }
    }

    /// A flow together with what a recorder would have heard from it.
    #[derive(Default)]
    struct Owner {
        flow: RecordingFlow,
        calls: Vec<String>,
    }

    impl Owner {
        fn tell(&mut self, command: Option<Command>) {
            self.calls.extend(command.map(|c| match c {
                Command::Start(r) => format!("start {},{},{},{} {}", r.area.l, r.area.t, r.area.r, r.area.b, r.path.display()),
                Command::TogglePause => "pause".into(),
                Command::Stop => "stop".into(),
            }));
        }

        fn launch(&mut self) {
            if self.flow.launch() {
                self.calls.push("launch".into());
            }
        }

        fn chosen(&mut self, path: Option<&str>) {
            let command = self.flow.chosen(path.map(request));
            self.tell(command);
        }

        fn ready(&mut self) {
            let command = self.flow.ready();
            self.tell(command);
        }

        fn request_stop(&mut self) -> bool {
            let Some(command) = self.flow.request_stop() else { return false };
            self.tell(command);
            true
        }
    }

    const START: &str = "start 10,20,330,260 ";

    #[test]
    fn area_chosen_before_the_recorder_is_ready_is_sent_when_it_is() {
        let mut o = Owner::default();
        assert!(o.flow.choose());
        o.launch();
        o.chosen(Some("a.mp4"));
        assert_eq!(o.flow.stage(), RecordingStage::Starting);
        assert_eq!(o.calls, ["launch"]);
        o.ready();
        assert_eq!(o.calls, ["launch".to_string(), format!("{START}a.mp4")]);
        o.flow.started();
        assert_eq!(o.flow.stage(), RecordingStage::Recording);
        assert!(o.request_stop());
        assert!(!o.request_stop());
        assert_eq!(o.calls.last().unwrap(), "stop");
        o.flow.finished();
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        assert!(!o.flow.exited());
    }

    #[test]
    fn area_chosen_after_the_recorder_is_ready_is_sent_at_once() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.ready();
        o.chosen(Some("b.mp4"));
        assert_eq!(o.calls.last().unwrap(), &format!("{START}b.mp4"));
        assert_eq!(o.flow.path(), Some(Path::new("b.mp4")));
    }

    #[test]
    fn cancelling_closes_the_recorder_once_it_can_hear_it() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.chosen(None);
        assert_eq!(o.flow.stage(), RecordingStage::Stopping);
        o.ready();
        assert_eq!(o.calls, ["launch", "stop"]);
        assert!(!o.flow.exited()); // nothing was being recorded
        assert!(o.flow.choose());
    }

    #[test]
    fn an_overlay_that_could_not_open_leaves_nothing_to_wait_for() {
        let mut o = Owner::default();
        assert!(o.flow.choose());
        o.chosen(None); // opening the overlay failed, before any recorder was started
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        assert!(!o.flow.take_queued());
        assert!(o.flow.choose());
        o.launch();
        assert_eq!(o.calls, ["launch"]);
    }

    #[test]
    fn a_recorder_that_fails_while_the_user_chooses_is_reported_and_the_shortcut_works_again() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        assert!(o.flow.finished()); // for example no Media Foundation: it ends before it is even ready
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        o.chosen(Some("i.mp4")); // the overlay closes afterwards
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        assert!(o.flow.choose());
        o.launch();
        assert_eq!(o.calls, ["launch", "launch"]);
    }

    #[test]
    fn a_recorder_that_disappears_while_the_user_chooses_is_reported_and_the_shortcut_works_again() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.ready();
        assert!(o.flow.exited()); // exited with an error, or was killed
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        assert!(o.flow.choose());
    }

    #[test]
    fn cancelling_stays_silent_when_the_recorder_then_ends() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.ready();
        o.chosen(None);
        assert!(!o.flow.finished());
        o.flow.choose();
        o.launch();
        o.chosen(None);
        assert!(!o.flow.exited());
    }

    #[test]
    fn recording_again_right_after_cancelling_uses_the_recorder_still_getting_ready() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.chosen(None); // Esc before the recorder is ready
        assert!(o.flow.choose());
        assert_eq!(o.flow.stage(), RecordingStage::Choosing);
        o.launch();
        o.ready();
        o.chosen(Some("f.mp4"));
        assert_eq!(o.calls, ["launch".to_string(), format!("{START}f.mp4")]); // one recorder, never stopped
    }

    #[test]
    fn recording_again_while_the_last_recorder_closes_opens_the_overlay_once_it_is_gone() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.ready();
        o.chosen(None); // Esc: the ready recorder is told to close
        assert!(!o.flow.choose());
        assert!(!o.flow.take_queued()); // not gone yet
        assert!(!o.flow.exited());
        assert!(o.flow.take_queued());
        assert!(!o.flow.take_queued()); // only once
        assert!(o.flow.choose());
        o.launch();
        assert_eq!(o.calls, ["launch", "stop", "launch"]);
    }

    #[test]
    fn recording_again_while_a_video_is_being_saved_waits_for_it() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.ready();
        o.chosen(Some("g.mp4"));
        o.flow.started();
        assert!(o.request_stop());
        assert!(!o.flow.choose());
        o.flow.finished();
        assert!(o.flow.take_queued());
    }

    #[test]
    fn the_recording_is_shown_from_the_moment_the_area_is_chosen() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.chosen(Some("h.mp4"));
        assert_eq!(o.flow.stage(), RecordingStage::Starting);
        assert!(o.request_stop()); // and stopping then is possible
    }

    #[test]
    fn stopping_before_the_first_frame_tells_the_recorder_nothing_more() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.chosen(Some("c.mp4"));
        assert!(o.request_stop());
        o.ready();
        assert_eq!(o.calls, ["launch", "stop"]);
    }

    #[test]
    fn a_recorder_that_dies_while_recording_is_reported() {
        let mut o = Owner::default();
        o.flow.choose();
        o.launch();
        o.ready();
        o.chosen(Some("d.mp4"));
        o.flow.started();
        assert!(o.flow.exited());
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
    }

    #[test]
    fn a_recorder_that_cannot_start_leaves_nothing_behind() {
        let mut o = Owner::default();
        o.flow.choose();
        assert!(o.flow.launch());
        o.flow.launch_failed();
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        o.chosen(Some("e.mp4")); // the overlay closes later: ignored
        assert_eq!(o.flow.stage(), RecordingStage::Idle);
        assert!(!o.request_stop());
    }

    #[test]
    fn only_a_running_recording_can_be_paused_and_a_new_one_starts_unpaused() {
        let mut o = Owner::default();
        let setup = RecordingSetup { fps: 60, click_sound: true, ..RecordingSetup::default() };
        assert_eq!(o.flow.toggle_pause(), None);
        o.flow.choose();
        o.launch();
        o.ready();
        let request = RecordingRequest { area: Rect::new(0, 0, 100, 100), setup, ..request("a.mp4") };
        assert_eq!(o.flow.chosen(Some(request.clone())), Some(Command::Start(request)));
        assert_eq!(o.flow.toggle_pause(), None); // still counting down
        o.flow.started();
        assert_eq!(o.flow.toggle_pause(), Some(Command::TogglePause));
        assert!(!o.flow.paused()); // the recorder has not said so yet
        o.flow.pause_changed(true);
        assert!(o.flow.paused());
        assert!(o.request_stop());
        assert!(!o.flow.paused());
        assert_eq!(o.flow.toggle_pause(), None);
        o.flow.pause_changed(true); // came too late
        assert!(!o.flow.paused());
        o.flow.finished();
    }

    fn report(end: RecordingEnd, issues: RecordingIssues, path: &str, exists: bool) -> Option<RecordingReport> {
        RecordingReport::new(end, issues, Path::new(path), exists)
    }

    #[test]
    fn an_error_after_frames_were_written_says_where_the_video_is() {
        let r = report(RecordingEnd::CutShort, RecordingIssues::NONE, r"C:\v\a.mp4", true).unwrap();
        assert_eq!(r.file.as_deref(), Some(Path::new(r"C:\v\a.mp4")));
        assert!(r.text.contains(r"C:\v\a.mp4"));
        assert!(r.warning);
    }

    #[test]
    fn without_an_encoder_the_user_is_told_what_to_install() {
        let r = report(RecordingEnd::NoMediaFoundation, RecordingIssues::NONE, "", false).unwrap();
        let missing = if cfg!(windows) { "Media Feature Pack" } else { "GStreamer" };
        assert!(r.title.contains(missing));
        assert!(r.text.contains(missing));
        assert_eq!(r.file, None);
    }

    #[test]
    fn when_another_app_has_the_encoder_the_user_is_told_and_keeps_what_there_is() {
        let r = report(RecordingEnd::EncoderBusy, RecordingIssues::NONE, "a.mp4", true).unwrap();
        assert!(r.text.contains(strings::encoder_busy_text()) && r.text.contains("a.mp4") && r.warning);
        assert_eq!(r.file.as_deref(), Some(Path::new("a.mp4")));
        assert_eq!(report(RecordingEnd::EncoderBusy, RecordingIssues::NONE, "a.mp4", false).unwrap().file, None);
    }

    #[test]
    fn an_error_before_any_frame_offers_no_file() {
        assert_eq!(report(RecordingEnd::Failed, RecordingIssues::NONE, "a.mp4", true).unwrap().file, None);
        assert_eq!(report(RecordingEnd::CutShort, RecordingIssues::NONE, "a.mp4", false).unwrap().file, None);
    }

    #[test]
    fn a_saved_video_lists_what_was_missing_and_a_cancelled_one_says_nothing() {
        let r = report(RecordingEnd::Saved, RecordingIssues::REDUCED, "a.mp4", true).unwrap();
        assert!(r.text.contains(strings::reduced_text()));
        assert!(r.warning);
        assert!(!report(RecordingEnd::Saved, RecordingIssues::NONE, "a.mp4", true).unwrap().warning);
        assert_eq!(report(RecordingEnd::NothingRecorded, RecordingIssues::NONE, "a.mp4", true), None);
    }
}
