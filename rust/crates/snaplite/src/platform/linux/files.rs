//! Dialogs for files, and showing files and pages in the programs that the user has for them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use snaplite_core::app::settings::{ImageFormat, Settings};
use snaplite_core::strings;

use super::bus::value::{Value, texts};
use super::portal::{self, Refusal};
use super::{bus, crash, local_time};
use crate::export;

/// Where to save a picture and as what: asks if the user wants to be asked, else a new name in the folder of the settings.
/// `None` when the user cancels.
pub fn image_path(owner: u32, settings: &Settings) -> Option<(PathBuf, ImageFormat)> {
    let format = settings.format;
    let path = export::new_file_path(&settings.save_folder, export::extension(format), local_time());
    if settings.ask_where_to_save { ask(owner, path, format) } else { Some((path, format)) }
}

fn ask(owner: u32, suggested: PathBuf, format: ImageFormat) -> Option<(PathBuf, ImageFormat)> {
    let filter = |name: &str, patterns: &[&str]| {
        let all = patterns.iter().map(|&p| Value::Struct(vec![0u32.into(), p.into()])).collect();
        Value::Struct(vec![format!("{name} ({})", patterns.join(", ")).as_str().into(), Value::List("(us)".into(), all)])
    };
    let filters = [filter(strings::png_files(), &["*.png"]), filter(strings::jpg_files(), &["*.jpg", "*.jpeg"])];
    let chosen = filters[(format == ImageFormat::Jpg) as usize].clone();
    let name = suggested.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut about = vec![
        ("current_name", name.as_str().into()),
        ("filters", Value::List("(sa(us))".into(), filters.to_vec())),
        ("current_filter", chosen),
    ];
    // For example an unplugged drive: then the dialog starts in a folder of its own.
    if let Some(folder) = suggested.parent().filter(|folder| fs::create_dir_all(folder).is_ok()) {
        about.push(("current_folder", portal::path_value(folder)));
    }
    let body = vec![portal::name_of(owner), strings::save_title().into()];
    let results = match portal::request("FileChooser", "SaveFile", body, about, 0) {
        Ok(results) => results,
        Err(Refusal::Cancelled) => return None,
        Err(Refusal::Failed(why)) => {
            // Better in the folder of the settings than nowhere.
            crash::log(&why);
            return Some((suggested, format));
        }
    };
    let mut path = portal::chosen_path(&results)?;
    // The type that was chosen in the dialog, which does not change the name.
    let is_jpg = results.get("current_filter").and_then(|f| f.entries().first()?.text()).map(|name| name.contains("jpg"));
    let wanted = is_jpg.map_or(format, |jpg| if jpg { ImageFormat::Jpg } else { ImageFormat::Png });
    let given = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
    match given.as_deref() {
        Some("png" | "jpg" | "jpeg") if is_jpg.is_none() || wanted == format => {}
        Some("png" | "jpg" | "jpeg") => _ = path.set_extension(&export::extension(wanted)[1..]),
        _ => path.as_mut_os_string().push(export::extension(wanted)),
    }
    let format = export::format_of(&path, wanted);
    Some((path, format))
}

/// `None` when the user cancels.
pub fn pick_folder(owner: u32, start: &Path) -> Option<PathBuf> {
    let mut about = vec![("directory", true.into())];
    if start.is_dir() {
        about.push(("current_folder", portal::path_value(start)));
    }
    let body = vec![portal::name_of(owner), strings::folder().into()];
    match portal::request("FileChooser", "OpenFile", body, about, 0) {
        Ok(results) => portal::chosen_path(&results),
        Err(Refusal::Cancelled) => None,
        Err(Refusal::Failed(why)) => {
            crash::log(&why);
            None
        }
    }
}

/// Shows a file in its folder, marked.
pub fn show(file: &Path) {
    const SERVICE: &str = "org.freedesktop.FileManager1";
    let uris = texts(&[&portal::uri_of(file)]);
    let folder = file.parent().map(Path::to_owned);
    // A window that the user asked for, which GNOME leaves without the keyboard behind a window that stays in front, such as a pin.
    if let Some(name) = folder.as_deref().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned())
        && !super::screen::is_wayland()
    {
        super::x::bring_forward_next(move |w| super::x::process_of(w) != Some(std::process::id()) && super::x::title_of(w).contains(&name));
    }
    bus::ask(SERVICE, "/org/freedesktop/FileManager1", SERVICE, "ShowItems", vec![uris, "".into()], move |shown| {
        if let (Err(_), Some(folder)) = (shown, folder) {
            open(&folder.to_string_lossy());
        }
    });
}

pub fn open_folder(folder: &Path) {
    let _ = fs::create_dir_all(folder);
    open(&folder.to_string_lossy());
}

/// Opens a folder or a page with the program that the user has for it.
pub fn open(what: &str) {
    let quiet = Command::new("xdg-open").arg(what).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    match quiet {
        // Waited for on the side, or it would stay behind as a dead process. It fails where no program takes it, as for a package.
        Ok(mut child) => {
            let what = what.to_owned();
            let wait = move || match child.wait() {
                Ok(status) if !status.success() => crash::log(&format!("xdg-open {what}: {status}")),
                _ => {}
            };
            _ = std::thread::Builder::new().stack_size(64 * 1024).spawn(wait);
        }
        Err(e) => crash::log(&format!("xdg-open: {e}")),
    }
}
