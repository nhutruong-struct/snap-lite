//! Tries the real SnapLite as a user would: with the mouse, the keyboard and the clipboard of the system, on a picture whose every
//! pixel is known. The scenarios are the same on every system; `platform` is all that each of them adds.
//!
//! `cargo run -p snaplite-e2e` in the folder `rust`, see README.md beside this folder. Nobody can use the computer meanwhile.

mod coverage;
mod feature;
mod letters;
mod picture;
mod platform;
mod scenarios;
mod scene;
mod stage;
mod video;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use feature::Feature;
use scenarios::{ALL, LISTENING, Scenario};

const HELP: &str = "snaplite-e2e [--list] [--quiet] [--app PATH] [NAME...]

  --list      say what there is, and what this system leaves out
  --quiet     leave out what records sound, as during a call
  --app PATH  try this one instead of building it
  NAME...     only the scenarios with these names";

#[derive(PartialEq)]
enum Outcome {
    Pass,
    Fail(String),
    Skip(&'static str),
}

impl Outcome {
    fn line(&self, name: &str) -> String {
        match self {
            Self::Pass => format!("PASS  {name}"),
            Self::Fail(why) => format!("FAIL  {name}: {why}"),
            Self::Skip(why) => format!("SKIP  {name}: {why}"),
        }
    }
}

/// Why this system leaves a scenario out, if it does.
fn left_out(scenario: &Scenario) -> Option<&'static str> {
    scenario.needs.iter().find_map(|&feature: &Feature| platform::missing(feature))
}

/// Everything that a run leaves behind: a folder for each scenario, and the report. Not beside the code: macOS asks for a permission
/// before an app may look into Documents, and SnapLite has no need of it.
fn results() -> PathBuf {
    env::temp_dir().join("snaplite-e2e")
}

fn main() -> ExitCode {
    let mut names = Vec::new();
    let (mut list, mut quiet, mut app) = (false, false, None);
    let mut arguments = env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            scene::ARGUMENT => return scene::run(arguments),
            "--list" => list = true,
            "--quiet" => quiet = true,
            "--app" => app = arguments.next().map(PathBuf::from),
            name if ALL.iter().any(|s| s.name == name) => names.push(argument),
            _ => {
                eprintln!("{HELP}");
                return ExitCode::from(2);
            }
        }
    }
    let is_chosen = |s: &&Scenario| names.is_empty() || names.iter().any(|n| n == s.name);
    let chosen: Vec<&Scenario> = ALL.iter().filter(is_chosen).filter(|s| !quiet || !LISTENING.contains(&s.name)).collect();
    if list {
        for s in chosen {
            println!("{:14} {}{}", s.name, s.what, left_out(s).map_or(String::new(), |why| format!(" (left out: {why})")));
        }
        return ExitCode::SUCCESS;
    }
    match run(&chosen, app) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(why) => {
            eprintln!("Cannot start: {why}");
            ExitCode::from(2)
        }
    }
}

/// The run takes the mouse and the keyboard away, so it does not begin while somebody uses them.
fn wait_until_nobody_is_here() -> Result<(), String> {
    const NOTICE: u64 = 10;
    println!("This takes the mouse, the keyboard and the clipboard. It begins in {NOTICE} s, unless somebody uses the computer.");
    println!("Moving the mouse stops it at any time.");
    thread::sleep(Duration::from_secs(NOTICE));
    if platform::quiet_seconds() < NOTICE as f64 - 1.0 {
        return Err("somebody is using the computer".into());
    }
    Ok(())
}

/// Returns whether nothing failed. An error means that nothing was tried.
fn run(chosen: &[&Scenario], app: Option<PathBuf>) -> Result<bool, String> {
    let mut problems = platform::problems();
    problems.extend(video::problem());
    if platform::is_microphone_used() && chosen.iter().any(|s| LISTENING.contains(&s.name)) {
        problems.push("an app uses the microphone; end the call first, or leave out what records sound with --quiet".into());
    }
    if !problems.is_empty() {
        return Err(problems.join("\n              "));
    }
    letters::install();
    let app = match app {
        Some(app) => fs::canonicalize(&app).map_err(|e| format!("{}: {e}", app.display()))?,
        None => platform::build()?,
    };
    let folder = results();
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let folder = fs::canonicalize(folder).map_err(|e| e.to_string())?;
    wait_until_nobody_is_here()?;

    let clipboard = platform::Clipboard::keep();
    let mouse = platform::mouse();
    let (mut report, mut failed) = (String::new(), 0);
    for scenario in chosen {
        let start = Instant::now();
        let outcome = match left_out(scenario) {
            Some(why) => Outcome::Skip(why),
            None => stage::play(scenario, &app, &folder.join(scenario.name)).map_or_else(Outcome::Fail, |()| Outcome::Pass),
        };
        failed += matches!(outcome, Outcome::Fail(_)) as i32;
        let line = format!("{} ({:.1} s)", outcome.line(scenario.name), start.elapsed().as_secs_f32());
        println!("{line}");
        report += &(line + "\n");
        if outcome == Outcome::Fail(stage::INTERRUPTED.into()) {
            println!("Stopped: the computer is yours again. The other scenarios were not tried.");
            report += "Stopped by somebody who moved the mouse.\n";
            break;
        }
    }
    if platform::mouse() != mouse && !report.contains("Stopped") {
        platform::move_mouse(mouse);
    }
    clipboard.restore();
    let file = folder.join("report.txt");
    fs::write(&file, report).map_err(|e| e.to_string())?;
    println!("{failed} failed. Report and what each scenario left: {}", file.display());
    Ok(failed == 0)
}
