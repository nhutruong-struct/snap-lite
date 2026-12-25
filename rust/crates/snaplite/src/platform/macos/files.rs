//! Dialogs for files, and showing files and pages in the programs that the user has for them.

use std::fs;
use std::path::{Path, PathBuf};

use objc2_app_kit::{NSApplication, NSModalResponse, NSModalResponseOK, NSOpenPanel, NSSavePanel, NSScreenSaverWindowLevel, NSWorkspace};
use objc2_foundation::{NSArray, NSString, NSURL};
use objc2_uniform_type_identifiers::{UTType, UTTypeJPEG, UTTypePNG};
use snaplite_core::app::settings::{ImageFormat, Settings};
use snaplite_core::strings;

use super::{local_time, main_thread};
use crate::export;

/// Where to save a picture and as what: asks if the user wants to be asked, else a new name in the folder of the settings.
/// `None` when the user cancels.
pub fn image_path(settings: &Settings) -> Option<(PathBuf, ImageFormat)> {
    let format = settings.format;
    let path = export::new_file_path(&settings.save_folder, export::extension(format), local_time());
    if settings.ask_where_to_save { ask(&path, format) } else { Some((path, format)) }
}

fn ask(suggested: &Path, format: ImageFormat) -> Option<(PathBuf, ImageFormat)> {
    let panel = NSSavePanel::savePanel(main_thread());
    // SAFETY: these are names of the system.
    let (png, jpg) = unsafe { (UTTypePNG, UTTypeJPEG) };
    let types: [&UTType; 2] = if format == ImageFormat::Jpg { [jpg, png] } else { [png, jpg] };
    panel.setAllowedContentTypes(&NSArray::from_slice(&types));
    panel.setShowsContentTypes(true);
    panel.setCanCreateDirectories(true);
    panel.setExtensionHidden(false);
    panel.setMessage(Some(&NSString::from_str(strings::save_title())));
    panel.setNameFieldStringValue(&NSString::from_str(&suggested.file_stem().unwrap_or_default().to_string_lossy()));
    // For example an unplugged drive: then the dialog starts in a folder of its own.
    if let Some(folder) = suggested.parent().filter(|folder| fs::create_dir_all(folder).is_ok()) {
        panel.setDirectoryURL(NSURL::from_directory_path(folder).as_deref());
    }
    let path = run(&panel, |p| p.runModal())?;
    let format = export::format_of(&path, format);
    Some((path, format))
}

/// `None` when the user cancels.
pub fn pick_folder(start: &Path) -> Option<PathBuf> {
    let panel = NSOpenPanel::openPanel(main_thread());
    panel.setCanChooseDirectories(true);
    panel.setCanChooseFiles(false);
    panel.setCanCreateDirectories(true);
    if start.is_dir() {
        panel.setDirectoryURL(NSURL::from_directory_path(start).as_deref());
    }
    run(&panel, |p| p.runModal())
}

/// Shows a dialog above the overlay too, and with the keys.
fn run(panel: &NSSavePanel, show: impl FnOnce(&NSSavePanel) -> NSModalResponse) -> Option<PathBuf> {
    panel.setLevel(NSScreenSaverWindowLevel + 1);
    NSApplication::sharedApplication(main_thread()).activate();
    if show(panel) != NSModalResponseOK {
        return None;
    }
    panel.URL()?.to_file_path()
}

/// Opens its folder with the file selected.
pub fn show(file: &Path) {
    if let Some(url) = NSURL::from_file_path(file) {
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[url]));
    }
}

pub fn open_folder(folder: &Path) {
    let _ = fs::create_dir_all(folder);
    if let Some(url) = NSURL::from_directory_path(folder) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// A page on the web, or one of System Settings.
pub fn open_page(address: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(address)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}
