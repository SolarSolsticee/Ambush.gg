//! The entry in the Start menu. Windows search finds programs by it; a lone exe in some folder it does not list.

use std::path::{Path, PathBuf};
use windows::core::{Interface, Result, HSTRING};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink, SLGP_RAWPATH};

/// Make the entry open this very program, or take it away.
pub fn keep(on: bool) {
    let (Ok(exe), Some(roaming)) = (std::env::current_exe(), std::env::var_os("APPDATA")) else { return };
    // Started from inside a zip, the program is gone again soon.
    if on && exe.starts_with(std::env::temp_dir()) {
        return;
    }
    let at = PathBuf::from(roaming).join("Microsoft\\Windows\\Start Menu\\Programs\\Ambush.gg.lnk");
    if !on {
        let _ = std::fs::remove_file(at);
    } else if !leads_to(&at, &exe) {
        let _ = write(&at, &exe);
    }
}

fn leads_to(link: &Path, exe: &Path) -> bool {
    let target = || unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.cast::<IPersistFile>()?.Load(&HSTRING::from(link), STGM_READ)?;
        let mut to = [0u16; 1024];
        l.GetPath(&mut to, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)?;
        Result::Ok(String::from_utf16_lossy(to.split(|c| *c == 0).next().unwrap_or_default()))
    };
    target().is_ok_and(|t| t.eq_ignore_ascii_case(&exe.to_string_lossy()))
}

fn write(at: &Path, exe: &Path) -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe))?;
        if let Some(d) = exe.parent() {
            l.SetWorkingDirectory(&HSTRING::from(d))?;
        }
        l.SetDescription(&HSTRING::from("Ambush.gg: League of Legends stats, tier list and in-game overlay"))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(at), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_link_is_written_and_known_again() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        }
        let at = std::env::temp_dir().join(format!("ambush-link-{}.lnk", std::process::id()));
        let exe = std::env::current_exe().unwrap();
        assert!(!leads_to(&at, &exe));
        write(&at, &exe).unwrap();
        assert!(leads_to(&at, &exe) && !leads_to(&at, Path::new("C:\\else\\ambush.exe")));
        std::fs::remove_file(at).unwrap();
    }
}
