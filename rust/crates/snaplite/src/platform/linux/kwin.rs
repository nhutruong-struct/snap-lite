//! What KDE's window manager tells: a picture of the screen to programs whose `.desktop` file names that interface, and to any program
//! where the windows are.

use std::fs::File;
use std::io::{Read, pipe};
use std::os::fd::{AsRawFd, OwnedFd};
use std::path::PathBuf;
use std::time::Duration;

use snaplite_core::geometry::Rect;
use snaplite_core::pixels::Bitmap;

use super::bus::value::{Value, options};
use super::bus::{self, KWIN};
use super::screen::OpenWindow;

/// A picture of all monitors, at once and as it is: the way that every app may go always shows the mouse pointer and takes longer.
pub fn screenshot(with_pointer: bool) -> Result<Bitmap, String> {
    const INTERFACE: &str = "org.kde.KWin.ScreenShot2";
    let failed = |e: std::io::Error| format!("{INTERFACE}: {e}");
    let (reader, writer) = pipe().map_err(failed)?;
    // SAFETY: only makes room for more at once, where that is possible.
    unsafe { libc::fcntl(reader.as_raw_fd(), libc::F_SETPIPE_SZ, 1 << 20) };
    let how = options(vec![("include-cursor", with_pointer.into()), ("native-resolution", true.into())]);
    let files = vec![OwnedFd::from(writer)];
    let about = bus::call_with_files(KWIN, "/org/kde/KWin/ScreenShot2", INTERFACE, "CaptureWorkspace", vec![how, Value::File(0)], files)?;
    let number = |name: &str| about.body.first().and_then(|a| a.get(name)).and_then(Value::number).filter(|n| (1..1 << 17).contains(n));
    // The formats are those of Qt with four bytes for blue, green, red and what is left.
    let (Some(width), Some(height), Some(stride), Some(4..=6)) = (number("width"), number("height"), number("stride"), number("format"))
    else {
        return Err(format!("{INTERFACE}: an unknown kind of picture"));
    };
    let mut image = Bitmap::new(width as i32, height as i32);
    let mut row = vec![0; stride.max(width * 4) as usize];
    let mut from = File::from(OwnedFd::from(reader));
    for to in image.chunks_exact_mut(width as usize) {
        from.read_exact(&mut row[..stride as usize]).map_err(failed)?;
        to.iter_mut().zip(row.as_chunks().0).for_each(|(to, &pixel)| *to = u32::from_le_bytes(pixel) & 0x00FF_FFFF);
    }
    Ok(image)
}

/// The windows that can be seen, from front to back, in the coordinates of a picture of the whole screen with this size. Only a script
/// that runs inside KWin gets to know of them; any app may give it one.
pub fn windows(picture: (i32, i32)) -> Option<Vec<OpenWindow>> {
    const SCRIPTING: &str = "org.kde.kwin.Scripting";
    const NAME: &str = "snaplite-windows";
    const ANSWER_PATH: &str = "/kwin/windows";
    let script = include_str!("kwin_windows.js")
        .replace("$NAME", &bus::own_name())
        .replace("$PATH", ANSWER_PATH)
        .replace("$INTERFACE", super::APP_ID);
    // Nobody else can write to this folder.
    let file = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("snaplite-windows.js");
    std::fs::write(&file, script).ok()?;
    let path = file.to_string_lossy().into_owned();
    let run = || {
        let loaded = bus::call(KWIN, "/Scripting", SCRIPTING, "loadScript", vec![path.as_str().into(), NAME.into()]).ok()?;
        let number = loaded.first()?.number()?;
        let start = |at: String| bus::call(KWIN, &at, "org.kde.kwin.Script", "run", vec![]);
        // Older versions have it at the second place.
        start(format!("/Scripting/Script{number}")).or_else(|_| start(format!("/{number}"))).ok()?;
        bus::wait_for_call(ANSWER_PATH, Duration::from_millis(500))
    };
    let answer = run();
    bus::tell(KWIN, "/Scripting", SCRIPTING, "unloadScript", vec![NAME.into()]);
    let _ = std::fs::remove_file(file);
    read_windows(answer?.first()?.text()?, picture)
}

/// What the script tells, for a picture of everything, which has more pixels when the user has enlarged the screen.
fn read_windows(told: &str, (width, height): (i32, i32)) -> Option<Vec<OpenWindow>> {
    let four = |numbers: &[&str]| <[f32; 4]>::try_from(numbers.iter().filter_map(|n| n.parse().ok()).collect::<Vec<_>>()).ok();
    let mut lines = told.lines();
    let [left, top, across, down] = four(&lines.next()?.split(' ').collect::<Vec<_>>())?;
    let (across, down) = (width as f32 / across.max(1.0), height as f32 / down.max(1.0));
    let x = |x: f32| ((x - left) * across).round() as i32;
    let y = |y: f32| ((y - top) * down).round() as i32;
    let in_picture = |[l, t, w, h]: [f32; 4]| Rect::new(x(l), y(t), x(l + w), y(t + h));
    let window = |(handle, line): (usize, &str)| {
        let parts: Vec<&str> = line.splitn(10, ' ').collect();
        let shapes = [in_picture(four(parts.get(1..5)?)?), in_picture(four(parts.get(5..9)?)?)];
        let title = parts.get(9).copied().unwrap_or_default().to_owned();
        OpenWindow::new(handle as isize, shapes, Rect::new(0, 0, width, height), parts[0].parse().unwrap_or(0), title)
    };
    Some(lines.enumerate().filter_map(window).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_windows_that_kwin_tells_of_are_placed_in_the_picture() {
        // Two monitors side by side, the first one left of the origin, and everything enlarged to 150 %.
        let told = "-1000 0 3000 1000\n\
                    42 100 50.5 800 600 74 27.5 852 699 Two words\n\
                    7 -1000 960 3000 40 -1000 960 3000 40 \n\
                    8 5000 0 300 300 5000 0 300 300 Far away\n\
                    no window";
        let all = read_windows(told, (4500, 1500)).unwrap();
        let [first, panel] = &all[..] else { panic!("{} windows", all.len()) };
        assert_eq!((first.process, first.title.as_str()), (42, "Two words"));
        assert_eq!(first.shapes, [Rect::new(1650, 76, 2850, 976), Rect::new(1611, 41, 2889, 1090)]);
        assert_eq!(first.window.bounds, first.shapes[0]);
        assert_eq!((panel.process, panel.title.as_str(), panel.window.bounds), (7, "", Rect::new(0, 1440, 4500, 1500)));
        assert_ne!(first.window.handle, panel.window.handle);
        assert!(read_windows("", (4500, 1500)).is_none());
    }
}
