//! The dialogs of Windows for files.

use std::fs;
use std::path::PathBuf;

use snaplite_core::app::settings::{ImageFormat, Settings};
use snaplite_core::strings;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Controls::Dialogs::{
    GetSaveFileNameW, OFN_EXPLORER, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::{FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, PCWSTR, PWSTR};

use super::local_time;
use crate::export;

/// Where to save a picture and as what: asks if the user wants to be asked, else a new name in the folder of the settings.
/// `None` when the user cancels.
pub fn image_path(owner: HWND, settings: &Settings) -> Option<(PathBuf, ImageFormat)> {
    let format = settings.format;
    let path = export::new_file_path(&settings.save_folder, export::extension(format), local_time());
    if settings.ask_where_to_save { ask(owner, path, format) } else { Some((path, format)) }
}

/// `None` when the user cancels.
pub fn pick_folder(owner: HWND) -> Option<PathBuf> {
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        dialog.Show(Some(owner)).ok()?;
        let name = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = HSTRING::from_wide(name.as_wide()).to_os_string().into();
        CoTaskMemFree(Some(name.0.cast()));
        Some(path)
    }
}

fn ask(owner: HWND, suggested: PathBuf, format: ImageFormat) -> Option<(PathBuf, ImageFormat)> {
    let filter = HSTRING::from(format!("{} (*.png)\0*.png\0{} (*.jpg)\0*.jpg;*.jpeg\0\0", strings::png_files(), strings::jpg_files()));
    // For example an unplugged drive: then the dialog starts in its own default folder.
    let folder = suggested.parent().filter(|folder| fs::create_dir_all(folder).is_ok()).map(HSTRING::from);
    let extension = HSTRING::from(&export::extension(format)[1..]);
    let mut file = vec![0u16; 4096];
    // Without the extension, so that switching the type in the dialog gives the matching one.
    let name = suggested.file_stem().map(HSTRING::from).unwrap_or_default();
    file[..name.len()].copy_from_slice(&name);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: if format == ImageFormat::Jpg { 2 } else { 1 },
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrInitialDir: folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
        lpstrDefExt: PCWSTR(extension.as_ptr()),
        Flags: OFN_OVERWRITEPROMPT | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER,
        ..Default::default()
    };
    // SAFETY: all texts live until the dialog is closed.
    if !unsafe { GetSaveFileNameW(&mut dialog) }.as_bool() {
        return None;
    }
    let length = file.iter().position(|&c| c == 0).unwrap_or(0);
    let path: PathBuf = HSTRING::from_wide(&file[..length]).to_os_string().into();
    // Exiting the app ends the dialog as if a name had been chosen, but without the folder.
    if !path.is_absolute() {
        return None;
    }
    let format = export::format_of(&path, if dialog.nFilterIndex == 2 { ImageFormat::Jpg } else { ImageFormat::Png });
    Some((path, format))
}
