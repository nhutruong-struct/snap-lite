//! Timing log, off unless the SNAPLITE_TRACE environment variable names a file.

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

struct Log {
    file: PathBuf,
    pending: String,
    start: Instant,
    paints: u32,
    paint_total: f64,
    paint_max: f64,
}

fn log(write: impl FnOnce(&mut Log)) {
    static LOG: OnceLock<Option<Mutex<Log>>> = OnceLock::new();
    let log = LOG.get_or_init(|| {
        let file = std::env::var_os("SNAPLITE_TRACE")?.into();
        Some(Mutex::new(Log { file, pending: String::new(), start: Instant::now(), paints: 0, paint_total: 0.0, paint_max: 0.0 }))
    });
    if let Some(log) = log {
        write(&mut log.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

pub fn start(name: &str) {
    log(|l| {
        l.start = Instant::now();
        let _ = writeln!(l.pending, "-- {name}");
    });
}

/// Goes on with a log that a click or a shortcut started a moment ago, so that it counts from there; else starts one.
pub fn go_on(name: &str) {
    log(|l| {
        if l.pending.is_empty() || l.start.elapsed().as_secs() >= 2 {
            l.start = Instant::now();
            let _ = writeln!(l.pending, "-- {name}");
        } else {
            let _ = writeln!(l.pending, "{:8.1} ms  {name}", ms(l.start));
        }
    });
}

/// Only remembers the time; writing here would slow down the steps being measured.
pub fn mark(step: &str) {
    log(|l| {
        let _ = writeln!(l.pending, "{:8.1} ms  {step}", ms(l.start));
    });
}

/// Records how long one repaint took; the summary is written when the capture ends.
pub fn paint(since: Instant) {
    log(|l| {
        let ms = ms(since);
        l.paints += 1;
        l.paint_total += ms;
        l.paint_max = l.paint_max.max(ms);
    });
}

pub fn flush() {
    log(|l| {
        if l.paints > 0 {
            let average = l.paint_total / l.paints as f64;
            let _ = writeln!(l.pending, "   {} repaints: average {average:.1} ms, longest {:.1} ms", l.paints, l.paint_max);
        }
        (l.paints, l.paint_total, l.paint_max) = (0, 0.0, 0.0);
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&l.file) {
            let _ = file.write_all(l.pending.as_bytes());
        }
        l.pending.clear();
    });
}
