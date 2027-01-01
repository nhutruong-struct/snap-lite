//! The app's side of screen recording: opens the overlay to choose the area, runs the recorder process and reports how each
//! recording ended. Nothing here touches video until the user asks to record.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command as Process, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use snaplite_core::corners::Corners;
use snaplite_core::geometry::Rect;
use snaplite_core::recording::flow::{Command, RecordingFlow, RecordingReport, RecordingRequest, RecordingStage};
use snaplite_core::recording::plan::{RecordingEnd, RecordingIssues};
use snaplite_core::recording::protocol::Report;
use snaplite_core::strings;

use crate::platform::overlay::{self, Purpose};
use crate::platform::{app, local_time, own_program, scroll_capture, show_file};
use crate::state::settings;
use crate::{error_log, export};

/// The argument that makes the program a recorder.
pub const RECORDER: &str = "--recorder";
/// The kind of video that every system can write, whatever is installed.
pub const OTHER_VIDEO: &str = "webm";

/// What recorders said, each with the number of its process. `None` when it said its last word.
static HEARD_LINES: Mutex<VecDeque<(u32, Option<Report>)>> = Mutex::new(VecDeque::new());

struct Recorder {
    process: Child,
    /// Closed when it does not listen any more.
    input: Option<ChildStdin>,
}

#[derive(Default)]
struct Control {
    flow: RecordingFlow,
    recorder: Option<Recorder>,
    /// Have said how they ended, and are over in a moment. Most systems keep something of a process until it was waited for.
    leaving: Vec<Child>,
}

thread_local!(static CONTROL: RefCell<Control> = RefCell::default());

fn with<R>(use_it: impl FnOnce(&mut Control) -> R) -> R {
    CONTROL.with_borrow_mut(use_it)
}

fn stage() -> RecordingStage {
    with(|c| c.flow.stage())
}

pub fn is_recording() -> bool {
    matches!(stage(), RecordingStage::Starting | RecordingStage::Recording)
}

/// Whether there is a video that can be paused, or is paused now.
pub fn can_pause() -> bool {
    stage() == RecordingStage::Recording
}

pub fn is_paused() -> bool {
    with(|c| c.flow.paused())
}

/// Tells the recorder what the flow says, if anything.
fn tell(next: impl FnOnce(&mut RecordingFlow) -> Option<Command>) {
    with(|c| {
        if let (Some(command), Some(recorder)) = (next(&mut c.flow), &mut c.recorder) {
            recorder.tell(&command);
        }
    });
}

impl Recorder {
    fn tell(&mut self, command: &Command) {
        // If it is gone, its last word is on the way.
        if let Some(input) = &mut self.input {
            let _ = writeln!(input, "{}", command.to_line()).and_then(|()| input.flush());
        }
    }
}

/// The record shortcut or menu item: stops a recording, or opens the overlay to choose what to record.
pub fn toggle() {
    let mut stops = false;
    tell(|flow| {
        let stop = flow.request_stop();
        stops = stop.is_some();
        stop.flatten()
    });
    if stops {
        return app::on_recording_changed();
    }
    if overlay::is_open() || scroll_capture::is_open() {
        return;
    }
    // Choosing without an overlay: the last one could not open (the screen could not be read, for example).
    tell(|flow| flow.chosen(None));
    if !with(|c| c.flow.choose()) {
        return;
    }
    match overlay::open(Purpose::Record) {
        Ok(()) => app::soon(launch), // once the overlay is up, behind it
        Err(reason) => {
            tell(|flow| flow.chosen(None));
            error_log::log(&reason);
            app::report_recording(strings::error_title(), &reason, true, None);
        }
    }
}

/// The pause shortcut or menu item.
pub fn toggle_pause() {
    tell(RecordingFlow::toggle_pause);
}

/// From the overlay: the area in screen coordinates, or `None` when the user closed it.
/// `area` comes with the corners of the window that it is, in screen pixels as well.
pub fn chosen(area: Option<(Rect, Corners)>) {
    let Some((area, corners)) = area.filter(|_| can_save_videos()) else { return tell(|flow| flow.chosen(None)) };
    let (setup, folder) = settings(|s| (s.recording, s.video_folder.clone()));
    let watermark = settings(|s| if s.watermark { s.watermark_text.clone() } else { String::new() });
    let path = export::new_file_path(&folder, if setup.gif { ".gif" } else { ".mp4" }, local_time());
    tell(|flow| flow.chosen(Some(RecordingRequest { area, setup, corners, watermark, path })));
    // The tray shows the recording from now on, while the recorder gets its first frame.
    app::on_recording_changed();
}

/// Checked before the recording rather than when it is lost: the folder may be on a drive that is not there.
fn can_save_videos() -> bool {
    let folder = settings(|s| s.video_folder.clone());
    let usable = fs::create_dir_all(&folder).is_ok();
    if !usable {
        let text = strings::video_folder_unusable(&folder.to_string_lossy());
        app::report_recording(strings::recording_failed_title(), &text, true, None);
    }
    usable
}

fn launch() {
    if with(|c| c.flow.launch())
        && let Err(e) = start_recorder()
    {
        with(|c| c.flow.launch_failed());
        overlay::close();
        let text = strings::recorder_failed(e.raw_os_error().unwrap_or(0));
        app::report_recording(strings::recording_failed_title(), &text, true, None);
    }
}

/// The recorder has said something.
fn listen() {
    loop {
        let heard = HEARD_LINES.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
        let Some((id, report)) = heard else { return };
        if with(|c| c.recorder.as_ref().is_some_and(|r| r.process.id() == id)) {
            on_report(report);
        } else if report.is_none() {
            let gone = with(|c| c.leaving.extract_if(.., |p| p.id() == id).next());
            gone.map(|mut p| p.wait());
        }
    }
}

fn start_recorder() -> std::io::Result<()> {
    let mut process =
        Process::new(own_program()?).arg(RECORDER).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let (id, input, output) = (process.id(), process.stdin.take(), process.stdout.take());
    if let Some(output) = output {
        thread::Builder::new().name("Recorder".into()).stack_size(64 * 1024).spawn(move || {
            let hear = |report| {
                HEARD_LINES.lock().unwrap_or_else(PoisonError::into_inner).push_back((id, report));
                app::soon(listen);
            };
            for line in BufReader::with_capacity(256, output).lines().map_while(Result::ok) {
                if let Some(report) = Report::from_line(&line) {
                    hear(Some(report));
                }
            }
            hear(None);
        })?;
    }
    with(|c| c.recorder = Some(Recorder { process, input }));
    Ok(())
}

fn on_report(report: Option<Report>) {
    match report {
        Some(Report::Ready) => tell(RecordingFlow::ready),
        Some(Report::Started) => {
            with(|c| c.flow.started());
            app::on_recording_changed();
            // The next recorder prepares from this file. Not before this one has started: until then it may be reading it.
            app::save_settings();
        }
        Some(Report::Paused(paused)) => {
            with(|c| c.flow.pause_changed(paused));
            app::on_recording_changed();
        }
        Some(Report::Finished(end, issues)) => {
            let (path, failed) = with(|c| {
                let path = c.flow.path().map(PathBuf::from);
                let failed = c.flow.finished();
                c.leaving.extend(c.recorder.take().map(|r| r.process));
                (path, failed)
            });
            app::on_recording_changed();
            match path {
                _ if failed => failed_while_choosing(RecordingReport::new(end, RecordingIssues::NONE, "".as_ref(), false)),
                Some(path) => finished(end, issues, path),
                None => {} // cancelled before anything was chosen
            }
            choose_if_queued();
        }
        None => {
            let (path, was_choosing, unexpected, recorder) = with(|c| {
                let (path, was_choosing) = (c.flow.path().map(PathBuf::from), c.flow.stage() == RecordingStage::Choosing);
                (path, was_choosing, c.flow.exited(), c.recorder.take())
            });
            // It has closed its end, so it is over in a moment.
            let code = recorder.and_then(|mut r| r.process.wait().ok()).and_then(|s| s.code()).unwrap_or(0);
            app::on_recording_changed();
            if was_choosing {
                failed_while_choosing(Some(failure(strings::recorder_failed(code))));
            } else if unexpected {
                let lost = path.filter(|p| p.exists());
                let text = lost.as_ref().map(|p| strings::recorder_lost(&p.to_string_lossy()));
                let text = text.unwrap_or_else(|| strings::recording_failed_text().into());
                app::report_stopped(strings::recording_failed_title(), &text, lost);
            }
            choose_if_queued();
        }
    }
}

fn failure(text: String) -> RecordingReport {
    RecordingReport { title: strings::recording_failed_title(), text, warning: true, file: None }
}

fn finished(end: RecordingEnd, issues: RecordingIssues, mut path: PathBuf) {
    // Where nothing can write MP4 files, the recorder has chosen another kind.
    let other = path.with_extension(OTHER_VIDEO);
    if !path.exists() && other.exists() {
        path = other;
    }
    // A file without a frame is of no use.
    if matches!(end, RecordingEnd::NothingRecorded | RecordingEnd::Failed) {
        let _ = fs::remove_file(&path);
    }
    let Some(report) = RecordingReport::new(end, issues, &path, path.exists()) else { return };
    if matches!(end, RecordingEnd::Saved) {
        app::report_recording(report.title, &report.text, report.warning, report.file.clone());
    } else {
        app::report_stopped(report.title, &report.text, report.file.clone());
    }
    if let Some(file) = report.file
        && settings(|s| s.show_video_in_folder)
    {
        show_file(&file);
    }
}

/// The recorder failed while the user was still choosing: close the overlay, whose choice could not be recorded, and say why. The
/// shortcut works again at once.
fn failed_while_choosing(report: Option<RecordingReport>) {
    overlay::close();
    let report = report.unwrap_or_else(|| failure(strings::recording_failed_text().into()));
    app::report_recording(report.title, &report.text, report.warning, report.file);
}

/// The user pressed the record shortcut while the last recorder was closing: choose now that it is gone.
fn choose_if_queued() {
    if with(|c| c.flow.take_queued()) {
        toggle();
    }
}

/// The app is closing: let the recorder finish the file first.
pub fn shutdown() {
    if stage() == RecordingStage::Idle {
        return;
    }
    tell(|flow| flow.request_stop().flatten());
    let Some(mut recorder) = with(|c| c.recorder.take()) else { return };
    recorder.tell(&Command::Stop);
    // Without anyone to talk to, it stops by itself, whatever it is doing.
    recorder.input = None;
    let is_over = |r: &mut Recorder| !matches!(r.process.try_wait(), Ok(None));
    for _ in 0..500 {
        if is_over(&mut recorder) {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
}
