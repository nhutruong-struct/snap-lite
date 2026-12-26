//! A shortcut to SnapLite on the desktop.

use std::path::{Path, PathBuf};
use std::{fs, io};

use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
use windows::core::{HSTRING, Interface, Result};

use super::{crash, registry};
use crate::state;

/// The desktop may be in OneDrive or on another drive. `SNAPLITE_DESKTOP` names another folder, so that the end-to-end test leaves the
/// desktop of the user alone.
fn file() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("SNAPLITE_DESKTOP") {
        return Some(PathBuf::from(folder).join("SnapLite.lnk"));
    }
    // SAFETY: the text is freed after it was copied.
    unsafe {
        let name = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None).ok()?;
        let folder: PathBuf = HSTRING::from_wide(name.as_wide()).to_os_string().into();
        CoTaskMemFree(Some(name.0.cast()));
        Some(folder.join("SnapLite.lnk"))
    }
}

pub fn exists() -> bool {
    file().is_some_and(|f| f.is_file())
}

pub fn set(on: bool) {
    let Some(file) = file() else { return };
    let done = if on { write(&file).map_err(io::Error::from) } else { fs::remove_file(&file) };
    if let Err(e) = done {
        crash::log(&format!("{}: {e}", file.display()));
    }
}

/// COM is there: the main thread uses it for the dialogs too.
fn write(file: &Path) -> Result<()> {
    let exe = std::env::current_exe().unwrap_or_default();
    // SAFETY: the texts live until the calls return.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(exe.as_path()))?;
        if let Some(folder) = exe.parent() {
            link.SetWorkingDirectory(&HSTRING::from(folder))?;
        }
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(file), true)
    }
}

/// Where one leads.
fn target(file: &Path) -> Result<PathBuf> {
    let mut path = [0u16; 1024];
    // SAFETY: the texts live until the calls return, and Windows writes no more than there is room for.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(file), STGM_READ)?;
        link.GetPath(&mut path, std::ptr::null_mut(), 0)?;
    }
    let length = path.iter().position(|&c| c == 0).unwrap_or(path.len());
    Ok(HSTRING::from_wide(&path[..length]).to_os_string().into())
}

/// Follows the exe that runs, also if the user moved it since; see `registry::follows`.
pub fn refresh() {
    let exe = std::env::current_exe().unwrap_or_default();
    if let Some(file) = file().filter(|f| f.is_file())
        && target(&file).is_ok_and(|to| to != exe && registry::follows(&to, state::is_portable()))
    {
        set(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

    #[test]
    fn it_leads_to_the_program() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let file = std::env::temp_dir().join(format!("SnapLite {}.lnk", std::process::id()));
        write(&file).unwrap();
        assert_eq!(target(&file).unwrap(), std::env::current_exe().unwrap());
        fs::remove_file(file).unwrap();
    }
}
