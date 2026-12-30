//! What is different when Rewarp comes from the Microsoft Store. The programs
//! are the same; they notice that they run from a Store package. Windows then
//! keeps their data apart, starts them at sign-in its own way and brings the
//! updates.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use windows::core::{h, w, PCWSTR, PWSTR};
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
use windows::Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::{GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK, SW_SHOWNORMAL};

use crate::config::AppConfig;
use crate::{ipc, log, updater, win_ffi};

const STORE_PAGE: PCWSTR = w!("ms-windows-store://pdp/?productid=9PHSC4N4824L");
const INSTALLED_APPS: PCWSTR = w!("ms-settings:appsfeatures");
/// Where Setup from the website notes what it installed: under its `AppId`,
/// and up to 2.5.5 under the plain name.
const WEBSITE_KEYS: [&str; 2] = [
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rewarp_is1",
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rewarp",
];
/// There until Rewarp from the Store is used for the first time.
const NOT_USED_YET: &str = "from_website";
/// Stands in that file when the website version did not start with Windows.
const NOT_WITH_WINDOWS: &str = "not with windows";
/// Not worth moving: logs, old installers and videos made for the clipboard.
const STAYS: [&str; 5] = ["logs", "updates", "exports", "clips.db-shm", NOT_USED_YET];

/// The name Windows knows the package by; `None` for the website version.
pub(crate) fn family() -> Option<&'static str> {
    static FAMILY: OnceLock<Option<String>> = OnceLock::new();
    let ask = || {
        let mut name = [0u16; PACKAGE_FAMILY_NAME_MAX_LENGTH as usize + 1];
        let mut length = name.len() as u32;
        // SAFETY: `length` is the room in `name`.
        let result = unsafe { GetCurrentPackageFamilyName(&mut length, PWSTR(name.as_mut_ptr())) };
        let text = name.get(..(length as usize).saturating_sub(1))?;
        (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(text))
    };
    FAMILY.get_or_init(ask).as_deref()
}

pub fn is_store_app() -> bool {
    family().is_some()
}

/// The folder Windows gives the package. It goes when Rewarp is removed.
pub fn data_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(Path::new(&local).join("Packages").join(family()?).join("LocalState"))
}

/// Whether this program may go on. It may not while the version from the
/// website is installed: both would record, under the same names. Takes over
/// the settings and the list of clips of that version.
pub fn is_ready() -> bool {
    let Some(own) = data_dir() else { return true };
    let website = Website::find();
    if AppConfig::exists_in(&own) && !own.join(NOT_USED_YET).exists() {
        return website.is_none();
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        let still_there = website.as_ref().map(Website::starts_with_windows);
        match take_over(&Path::new(&roaming).join("Rewarp"), &own, still_there) {
            Ok(Some(with_windows)) if website.is_none() => {
                log::info("store", "settings and clips of the website version taken over");
                // The package does so by itself.
                if !with_windows {
                    if let Err(e) = start_with_windows(false) {
                        log::warn("store", &e);
                    }
                }
            }
            Ok(_) => {}
            Err(e) => log::warn("store", &format!("the settings of the website version could not be taken over: {e}")),
        }
    }
    website.is_none()
}

/// The version from the website, while it is installed.
struct Website {
    dir: PathBuf,
    version: String,
}

impl Website {
    fn find() -> Option<Self> {
        WEBSITE_KEYS.into_iter().find_map(Self::noted_in)
    }

    fn noted_in(key: &str) -> Option<Self> {
        let read = |name| win_ffi::reg_string(HKEY_CURRENT_USER, key, name);
        let dir = PathBuf::from(read("InstallLocation")?);
        let version = read("DisplayVersion").unwrap_or_default();
        dir.join("rewarp.exe").is_file().then_some(Self { dir, version })
    }

    /// Up to 2.5.1 it did that in another way, which counts as yes.
    fn starts_with_windows(&self) -> bool {
        win_ffi::startup_entry_is_on(&self.dir.join(ipc::RECORDER_EXE)) || !updater::is_newer_version(&self.version, "2.5.1")
    }
}

/// Copies the data of the website version. While that is `still_there` (and
/// starts with Windows or not) the next start copies once more. Removing it may
/// delete its data; then what was copied before stays. Gives back whether it
/// started with Windows, or `None` if there was nothing to copy.
fn take_over(from: &Path, to: &Path, still_there: Option<bool>) -> io::Result<Option<bool>> {
    let mark = to.join(NOT_USED_YET);
    // Once it is gone only the mark knows.
    let noted = || !fs::read_to_string(&mark).is_ok_and(|text| text == NOT_WITH_WINDOWS);
    let with_windows = still_there.unwrap_or_else(noted);
    if AppConfig::exists_in(from) {
        fs::create_dir_all(to)?;
        fs::write(&mark, if with_windows { "" } else { NOT_WITH_WINDOWS })?;
        // One of an earlier copy would not fit the new list of clips.
        remove_if_there(&to.join("clips.db-wal"))?;
        remove_if_there(&to.join("clips.db-shm"))?;
        copy_all(from, to, &STAYS)?;
    }
    let copied = mark.exists();
    if still_there.is_none() {
        remove_if_there(&mark)?;
    }
    Ok(copied.then_some(with_windows))
}

fn remove_if_there(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn copy_all(from: &Path, to: &Path, skip: &[&str]) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if skip.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type()?.is_dir() {
            copy_all(&entry.path(), &target, &[])?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Tells the user to remove the version from the website and opens the page of
/// Windows for it.
pub fn ask_to_remove_the_website_version() {
    let text = w!("Rewarp from the website is still installed. Remove it in the Windows settings, then open Rewarp again. Your clips and settings stay.");
    // SAFETY: both texts are part of the program.
    unsafe { MessageBoxW(None, text, w!("Rewarp"), MB_OK | MB_ICONINFORMATION) };
    open(INSTALLED_APPS);
}

/// Where the Store shows Rewarp and its updates.
pub fn open_store_page() {
    open(STORE_PAGE);
}

fn open(page: PCWSTR) {
    // SAFETY: only called with the constants above.
    unsafe { ShellExecuteW(None, w!("open"), page, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
}

/// The entry of the package in Windows' list, as named in its manifest.
fn startup_task() -> windows::core::Result<StartupTask> {
    StartupTask::GetAsync(h!("RewarpStartup"))?.get()
}

fn is_on(state: StartupTaskState) -> bool {
    matches!(state, StartupTaskState::Enabled | StartupTaskState::EnabledByPolicy)
}

/// Whether Windows starts the recorder at sign-in.
pub(crate) fn starts_with_windows() -> bool {
    startup_task().and_then(|task| task.State()).is_ok_and(is_on)
}

/// Windows does not let an app switch on what the user has switched off in the
/// Windows settings. That is no error: ask again whether it is on.
pub(crate) fn start_with_windows(on: bool) -> Result<(), String> {
    let switch = || -> windows::core::Result<()> {
        let task = startup_task()?;
        if is_on(task.State()?) == on {
            return Ok(());
        }
        if on {
            task.RequestEnableAsync()?.get()?;
        } else {
            task.Disable()?;
        }
        Ok(())
    };
    switch().map_err(|e| format!("starting with Windows could not be changed: {e}"))
}

static NO_BORDER: AtomicBool = AtomicBool::new(false);

/// Store apps have to ask before they may record a window without the yellow
/// border. Windows asks the user the first time, so this takes until they
/// answer. For a thread of its own; recording goes on with the border.
pub fn ask_for_no_border() {
    let ask = || GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)?.get();
    match ask() {
        Ok(answer) => NO_BORDER.store(answer == AppCapabilityAccessStatus::Allowed, Ordering::Release),
        Err(e) => log::warn("store", &format!("recording without a border: {e}")),
    }
}

/// Whether the microphone opens at once. In a Store app Windows asks the user
/// the first time, and opening it takes until they answer. So they are asked on
/// a thread of its own, and the other sound is recorded meanwhile.
pub fn microphone_opens() -> bool {
    static ASKED: AtomicBool = AtomicBool::new(false);
    if !is_store_app() {
        return true;
    }
    let Ok(microphone) = AppCapability::Create(h!("microphone")) else { return true };
    if microphone.CheckAccess() != Ok(AppCapabilityAccessStatus::UserPromptRequired) {
        return true;
    }
    if !ASKED.swap(true, Ordering::AcqRel) {
        std::thread::spawn(move || {
            if let Err(e) = microphone.RequestAccessAsync().and_then(|wait| wait.get()) {
                log::warn("store", &format!("asking for the microphone: {e}"));
            }
        });
    }
    false
}

/// Whether windows may be recorded without the border by now.
pub fn may_hide_border() -> bool {
    !is_store_app() || NO_BORDER.load(Ordering::Acquire)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn tests_are_no_store_app() {
        assert!(!is_store_app() && data_dir().is_none() && is_ready());
    }

    #[test]
    fn the_website_version_is_found_where_setup_notes_it() {
        let setup = include_str!("../installer/setup.iss");
        let id = setup.lines().find_map(|line| line.strip_prefix("AppId=")).unwrap();
        assert!(WEBSITE_KEYS[0].ends_with(&format!(r"\Uninstall\{id}_is1")));

        let dir = TestDir::new("store-website");
        let key = format!(r"Software\RewarpTestStore{}", std::process::id());
        assert!(Website::noted_in(&key).is_none());
        for (name, text) in [("InstallLocation", format!(r"{}\", dir.display())), ("DisplayVersion", "2.6.0".to_owned())] {
            assert!(win_ffi::reg_set_string(HKEY_CURRENT_USER, &key, name, &text));
        }
        let before = Website::noted_in(&key).is_some();
        fs::write(dir.join("Rewarp.exe"), "").unwrap();
        let after = Website::noted_in(&key);
        assert!(win_ffi::reg_delete_key(HKEY_CURRENT_USER, &key));
        assert!(!before, "without its program it is gone");
        assert!(after.is_some_and(|found| found.dir == *dir && found.version == "2.6.0"));
    }

    #[test]
    fn data_is_copied_until_the_website_version_is_gone() {
        let root = TestDir::new("store-take-over");
        let (from, to) = (root.join("Rewarp"), root.join("LocalState"));
        assert_eq!(take_over(&from, &to, None).unwrap(), None, "nothing to copy");
        fs::create_dir_all(from.join("edits")).unwrap();
        fs::create_dir_all(from.join("logs")).unwrap();
        for (file, text) in [("settings.toml", "1"), ("clips.db", "a"), ("clips.db-wal", "b"), ("logs/rewarp.log", "c"), ("edits/1.json", "d")] {
            fs::write(from.join(file), text).unwrap();
        }
        assert_eq!(take_over(&from, &to, Some(true)).unwrap(), Some(true));
        assert!(to.join(NOT_USED_YET).exists() && to.join("edits/1.json").exists() && !to.join("logs").exists());
        // It was used once more, and closed properly.
        fs::write(from.join("settings.toml"), "2").unwrap();
        fs::remove_file(from.join("clips.db-wal")).unwrap();
        assert_eq!(take_over(&from, &to, Some(false)).unwrap(), Some(false));
        assert_eq!(fs::read_to_string(to.join("settings.toml")).unwrap(), "2");
        assert!(!to.join("clips.db-wal").exists());
        // Its data went with it: the last copy counts.
        fs::remove_dir_all(&from).unwrap();
        assert_eq!(take_over(&from, &to, None).unwrap(), Some(false), "it did not start with Windows");
        assert!(to.join("settings.toml").exists() && !to.join(NOT_USED_YET).exists());
    }
}
