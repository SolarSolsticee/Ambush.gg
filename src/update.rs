//! Installing, updating and removing. The setup is this very program under another name, and nothing needs an administrator:
//! everything goes into the user's own Programs folder. New versions come from the releases on GitHub.

use crate::http::{Fail, Host};
use crate::shortcut;
use serde::Deserialize;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, REG_SZ};
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::*;

const FULL: &str = env!("CARGO_PKG_VERSION");
const EXE: &str = "ambush.exe";
/// The file of a release that is downloaded, by people and by this.
const SETUP: &str = "Ambush.GG-Setup.exe";
const RELEASES: &str = "https://github.com/SolarSolsticee/Ambush.gg/releases/download/";

/// "1.0.0" is shown as 1.0.
pub fn version() -> &'static str {
    FULL.strip_suffix(".0").unwrap_or(FULL)
}
/// "v1.2" or "1.2.3"
fn number(v: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let mut parts = v.strip_prefix('v').unwrap_or(v).split('.');
    for (i, o) in out.iter_mut().enumerate() {
        match parts.next() {
            Some(p) => *o = p.parse().ok()?,
            None if i > 0 => break,
            None => return None,
        }
    }
    parts.next().is_none().then_some(out)
}

fn place() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join("Ambush.GG"))
}
fn is_in(exe: &Path, dir: &Path) -> bool {
    exe.parent().is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&dir.to_string_lossy()))
}
/// A copy started from elsewhere while there is an installed one, for a trial. The Start menu stays with the other.
pub fn guest() -> bool {
    !installed() && place().is_some_and(|p| p.join("ambush.exe").exists())
}
/// Only the installed copy looks after itself; one that somebody put elsewhere is left alone.
pub fn installed() -> bool {
    matches!((std::env::current_exe(), place()), (Ok(e), Some(p)) if is_in(&e, &p))
}

// ---------- starting ----------

/// Deals with everything that is not an ordinary start. True when there is nothing left to do.
pub fn first() -> bool {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(pid) = args.iter().position(|a| a == "--after").and_then(|i| args.get(i + 1)?.parse().ok()) {
        wait_for(pid);
    }
    let exe = std::env::current_exe().unwrap_or_default();
    let setup = exe.file_name().is_some_and(|n| n.to_string_lossy().to_ascii_lowercase().contains("setup"));
    if args.iter().any(|a| a == "--uninstall") {
        remove();
        return true;
    }
    if setup || args.iter().any(|a| a == "--install") {
        install(&exe);
        return true;
    }
    if installed() {
        let _ = std::fs::remove_file(exe.with_file_name("ambush.old.exe"));
        register(&exe);
    }
    false
}
fn wait_for(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(h, 10_000);
            let _ = CloseHandle(h);
        }
    }
}
fn say(text: &str, how: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Ambush.GG"), how | MB_SETFOREGROUND) }
}
/// Ask the running one to leave. False if the user gave up on it.
fn alone() -> bool {
    loop {
        for _ in 0..40 {
            let Ok(h) = (unsafe { FindWindowW(crate::class(), PCWSTR::null()) }) else { return true };
            unsafe {
                let _ = PostMessageW(Some(h), crate::WM_LEAVE, WPARAM(0), LPARAM(0));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        // Versions before 1.0 do not know the message.
        if say("Ambush.GG is still running.\n\nRight-click its icon next to the clock, choose Quit, and then press Retry.", MB_RETRYCANCEL | MB_ICONINFORMATION) != IDRETRY {
            return false;
        }
    }
}

// ---------- installing ----------

fn install(from: &Path) {
    let Some(dir) = place() else { return };
    if !alone() {
        return;
    }
    let done = std::fs::create_dir_all(&dir).and_then(|_| std::fs::read(from)).and_then(|b| std::fs::write(dir.join("ambush.new.exe"), b)).and_then(|_| swap(&dir));
    match done {
        Ok(()) => {
            register(&dir.join(EXE));
            let _ = Command::new(dir.join(EXE)).current_dir(&dir).spawn();
        }
        Err(e) => drop(say(&format!("Ambush.GG could not be installed.\n\n{e}"), MB_ICONERROR)),
    }
}
/// Puts `ambush.new.exe` in the place of `ambush.exe`, which may be running: Windows lets a running program be renamed.
fn swap(dir: &Path) -> std::io::Result<()> {
    let (exe, new, old) = (dir.join(EXE), dir.join("ambush.new.exe"), dir.join("ambush.old.exe"));
    if exe.exists() {
        if old.exists() && std::fs::remove_file(&old).is_err() {
            // The old one is the one that runs; this one was only put here by the update before.
            std::fs::remove_file(&exe)?;
        } else {
            std::fs::rename(&exe, &old)?;
        }
    }
    std::fs::rename(&new, &exe).inspect_err(|_| {
        let _ = std::fs::rename(&old, &exe);
    })
}
fn key() -> PCWSTR {
    if crate::work::testing() { w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Ambush.GG Test") } else { w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Ambush.GG") }
}
/// The entry in the list of installed apps.
fn register(exe: &Path) {
    let path = exe.to_string_lossy();
    for (name, v) in [(w!("DisplayName"), "Ambush.GG".to_string()), (w!("DisplayVersion"), version().into()), (w!("Publisher"), "Ambush.GG".into()), (w!("DisplayIcon"), path.to_string()), (w!("UninstallString"), format!("\"{path}\" --uninstall"))] {
        let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
        let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key(), name, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2) };
    }
    let size = std::fs::metadata(exe).map_or(0, |m| (m.len() / 1024) as u32);
    for (name, v) in [(w!("NoModify"), 1u32), (w!("NoRepair"), 1), (w!("EstimatedSize"), size)] {
        let _ = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key(), name, REG_DWORD.0, Some(&v as *const _ as _), 4) };
    }
}
fn remove() {
    let Some(dir) = place().filter(|_| installed()) else { return };
    let all = match say("Remove Ambush.GG from this PC.\n\nAlso delete its settings, invite and saved matches?", MB_YESNOCANCEL | MB_ICONQUESTION) {
        IDYES => true,
        IDNO => false,
        _ => return,
    };
    if !alone() {
        return;
    }
    shortcut::keep(false);
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key()) };
    if all {
        let _ = std::fs::remove_dir_all(crate::data::folder());
    }
    // A running program cannot delete itself, but it can move out of the way. Windows empties the temporary folder.
    let temp = std::env::temp_dir();
    let _ = std::env::set_current_dir(&temp);
    let _ = std::fs::rename(dir.join(EXE), temp.join(format!("ambush-removed-{}.exe", std::process::id())));
    let _ = std::fs::remove_dir_all(dir);
}

// ---------- new versions ----------

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
}
/// Address and checksum of a release that is newer than `than`.
fn newer(r: Release, than: &str) -> Option<(String, String, String)> {
    if number(&r.tag_name)? <= number(than)? {
        return None;
    }
    let a = r.assets.into_iter().find(|a| a.name == SETUP)?;
    let path = a.browser_download_url.strip_prefix(RELEASES)?;
    let sum = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let v = r.tag_name.trim_start_matches('v').to_string();
    Some((v, format!("/SolarSolsticee/Ambush.gg/releases/download/{path}"), sum))
}
fn sha256(b: &[u8]) -> String {
    let mut out = [0u8; 32];
    let ok = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut out) }.is_ok();
    if ok { out.iter().map(|b| format!("{b:02x}")).collect() } else { String::new() }
}
/// How the search for a new version stands.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Search {
    #[default]
    NotYet,
    Looking,
    Latest,
    /// This version lies ready for the next start.
    Ready(String),
    Failed(Trouble),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    NoAnswer,
    Busy,
    Odd,
    Damaged,
    Blocked,
}
impl Trouble {
    pub fn text(self) -> &'static str {
        match self {
            Trouble::NoAnswer => "Couldn\u{2019}t reach GitHub. Check the connection, or whether a firewall blocks Ambush.GG",
            Trouble::Busy => "GitHub wants a break. Try again in an hour",
            Trouble::Odd => "GitHub gave an unexpected answer. Try again later",
            Trouble::Damaged => "The download arrived damaged. Try again",
            Trouble::Blocked => "Couldn\u{2019}t replace the program. An antivirus may be blocking it",
        }
    }
}
impl From<Fail> for Trouble {
    fn from(f: Fail) -> Trouble {
        match f {
            Fail::Offline => Trouble::NoAnswer,
            Fail::Status(403 | 429) => Trouble::Busy,
            Fail::Status(_) => Trouble::Odd,
        }
    }
}
/// Fetches a newer version, if there is one, and puts it in place for the next start.
fn check(have: &str) -> Result<Option<String>, Trouble> {
    // Tests bring a GitHub of their own.
    let test = std::env::var("AMBUSH_UPDATE").ok().filter(|_| crate::work::testing()).and_then(|p| p.parse().ok());
    let host = |name| test.map_or_else(|| Host::remote(name), |p| Host::local(p, None));
    let r: Release = host("api.github.com")?.json("/repos/SolarSolsticee/Ambush.gg/releases/latest")?;
    let Some((v, path, sum)) = newer(r, have) else { return Ok(None) };
    let dir = place().ok_or(Trouble::Blocked)?;
    // A release under a wrong number would otherwise be installed again and again.
    if std::fs::read(dir.join(EXE)).is_ok_and(|b| sha256(&b) == sum) {
        return Ok(None);
    }
    let exe = host("github.com")?.get(&path)?;
    if !exe.starts_with(b"MZ") || sha256(&exe) != sum {
        return Err(Trouble::Damaged);
    }
    std::fs::write(dir.join("ambush.new.exe"), exe).and_then(|_| swap(&dir)).map_err(|_| Trouble::Blocked)?;
    Ok(Some(v))
}
/// Why to look before it is time.
#[derive(Clone, Copy, PartialEq)]
pub enum Nudge {
    /// Somebody pressed the button.
    Asked,
    /// The window was opened. Not worth it if it was just looked.
    Opened,
}
/// Looks for new versions for as long as the program runs.
pub fn look_out(tell: impl Fn(Search) + Send + 'static) -> Sender<Nudge> {
    let (nudge, nudged) = channel();
    if !installed() {
        return nudge;
    }
    std::thread::spawn(move || {
        let mut have = FULL.to_string();
        let mut ready = false;
        let mut wait = Duration::from_secs(if crate::work::testing() { 1 } else { 20 });
        let mut last: Option<Instant> = None;
        let fresh = Duration::from_secs(if crate::work::testing() { 2 } else { 600 });
        loop {
            let until = Instant::now() + wait;
            loop {
                match nudged.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(Nudge::Opened) if last.is_none_or(|l| l.elapsed() < fresh) => {}
                    Ok(_) | Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            // One that lies ready stays on show while a newer one still is looked for.
            if !ready {
                tell(Search::Looking);
            }
            let got = check(&have);
            last = Some(Instant::now());
            wait = Duration::from_secs(if got.is_ok() { 6 * 3600 } else { 900 });
            // Whoever pressed twice meant it once.
            while nudged.try_recv().is_ok() {}
            match got {
                Ok(Some(v)) => {
                    have = v.clone();
                    ready = true;
                    tell(Search::Ready(v));
                }
                _ if ready => {}
                Ok(None) => tell(Search::Latest),
                Err(e) => tell(Search::Failed(e)),
            }
        }
    });
    nudge
}
/// Start the version that lies ready. It waits until this one is gone.
pub fn renew(hidden: bool) -> bool {
    let Some(dir) = place() else { return false };
    let mut c = Command::new(dir.join(EXE));
    c.current_dir(&dir).args(["--after", &std::process::id().to_string()]);
    if hidden {
        c.arg("--tray");
    }
    c.creation_flags(0).spawn().is_ok()
}
/// Turn a loose copy into an installed one.
pub fn settle() -> bool {
    std::env::current_exe().and_then(|e| Command::new(e).args(["--after", &std::process::id().to_string(), "--install"]).spawn()).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions_are_compared_as_numbers() {
        assert_eq!((number("v1.0"), number("1.2.10"), number("v2")), (Some([1, 0, 0]), Some([1, 2, 10]), Some([2, 0, 0])));
        assert!(number("1.10") > number("1.9.9"));
        for bad in ["", "v", "1.0-beta", "1.2.3.4", "latest"] {
            assert_eq!(number(bad), None, "{bad}");
        }
        assert!(number(FULL).is_some());
    }
    #[test]
    fn only_a_newer_setup_of_ours_is_taken() {
        let get = |tag: &str, name: &str, url: &str, digest: &str| {
            let r = serde_json::from_str(&format!(r#"{{"tag_name":"{tag}","assets":[{{"name":"other.zip","browser_download_url":"x","digest":null}},{{"name":"{name}","browser_download_url":"{url}","digest":{digest}}}]}}"#)).unwrap();
            newer(r, "1.0.0")
        };
        let (url, sum) = (format!("{RELEASES}v1.1/{SETUP}"), "\"sha256:AB\"");
        assert_eq!(get("v1.1", SETUP, &url, sum), Some(("1.1".into(), format!("/SolarSolsticee/Ambush.gg/releases/download/v1.1/{SETUP}"), "ab".into())));
        assert_eq!(get("v1.0", SETUP, &url, sum), None);
        assert_eq!(get("v0.9", SETUP, &url, sum), None);
        assert_eq!(get("v1.1", "else.exe", &url, sum), None);
        assert_eq!(get("v1.1", SETUP, "https://github.com/somebody/else/releases/download/v1.1/x.exe", sum), None);
        assert_eq!(get("v1.1", SETUP, &url, "null"), None);
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
    #[test]
    fn troubles_have_names() {
        assert_eq!([Fail::Offline, Fail::Status(403), Fail::Status(429), Fail::Status(500)].map(Trouble::from), [Trouble::NoAnswer, Trouble::Busy, Trouble::Busy, Trouble::Odd]);
    }
    #[test]
    fn a_new_program_takes_the_place_of_the_old() {
        let dir = std::env::temp_dir().join(format!("ambush-swap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap_or_default();
        for (new, old) in [("1", ""), ("2", "1"), ("3", "2")] {
            std::fs::write(dir.join("ambush.new.exe"), new).unwrap();
            swap(&dir).unwrap();
            assert_eq!((read(EXE).as_str(), read("ambush.old.exe").as_str()), (new, old));
        }
        // Nothing new to put there: the old one stays.
        assert!(swap(&dir).is_err());
        assert_eq!(read(EXE), "3");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
