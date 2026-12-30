//! What is different when Rewarp comes from the Microsoft Store. The programs
//! are the same; they notice that they run from a Store package. Windows then
//! keeps their data apart, starts them at sign-in its own way and brings the
//! updates.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use windows::core::{h, w, PCWSTR, PWSTR};
use windows::ApplicationModel::{StartupTask, StartupTaskState};
use windows::Graphics::Capture::{GraphicsCaptureAccess, GraphicsCaptureAccessKind};
use windows::Security::Authorization::AppCapabilityAccess::{AppCapability, AppCapabilityAccessStatus};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Storage::Packaging::Appx::{GetCurrentPackageFamilyName, PACKAGE_FAMILY_NAME_MAX_LENGTH};
use windows::Win32::System::Recovery::{RegisterApplicationRestart, RESTART_NO_CRASH, RESTART_NO_HANG, RESTART_NO_REBOOT};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO, MESSAGEBOX_STYLE, SW_SHOWNORMAL,
};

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
/// Not worth moving: logs, old installers, videos made for the clipboard and
/// what the replay holds.
const STAYS: [&str; 6] = ["logs", "updates", "exports", "replay", "clips.db-shm", NOT_USED_YET];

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
    /// Removes it. The one of versions up to 2.5.5 would ask too much.
    remover: Option<PathBuf>,
}

impl Website {
    fn find() -> Option<Self> {
        WEBSITE_KEYS.into_iter().find_map(Self::noted_in)
    }

    fn noted_in(key: &str) -> Option<Self> {
        let read = |name| win_ffi::reg_string(HKEY_CURRENT_USER, key, name);
        let dir = PathBuf::from(read("InstallLocation")?);
        let version = read("DisplayVersion").unwrap_or_default();
        let remover = read("UninstallString").map(|path| PathBuf::from(path.trim_matches('"')));
        let remover = remover.filter(|path| path.parent() == Some(&dir) && is_inno_setup(path) && path.is_file());
        dir.join("rewarp.exe").is_file().then_some(Self { dir, version, remover })
    }

    /// Up to 2.5.1 it did that in another way, which counts as yes.
    fn starts_with_windows(&self) -> bool {
        win_ffi::startup_entry_is_on(&self.dir.join(ipc::RECORDER_EXE)) || !updater::is_newer_version(&self.version, "2.5.1")
    }
}

/// Inno Setup calls it unins000.exe, or with the next number that is free.
fn is_inno_setup(remover: &Path) -> bool {
    let name = remover.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    name.starts_with("unins") && name.ends_with(".exe")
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
    let mut copied = Ok(());
    if AppConfig::exists_in(from) {
        fs::create_dir_all(to)?;
        fs::write(&mark, if with_windows { "" } else { NOT_WITH_WINDOWS })?;
        // One of an earlier copy would not fit the new list of clips.
        remove_if_there(&to.join("clips.db-wal"))?;
        remove_if_there(&to.join("clips.db-shm"))?;
        // Whatever it could not copy: a later copy would undo what is changed
        // here once this one is used.
        copied = copy_all(from, to, &STAYS);
    }
    let there = mark.exists();
    if still_there.is_none() {
        remove_if_there(&mark)?;
    }
    copied.map(|()| there.then_some(with_windows))
}

fn remove_if_there(file: &Path) -> io::Result<()> {
    match fs::remove_file(file) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A file that cannot be copied does not keep the others from it. The error is
/// that of the first one.
fn copy_all(from: &Path, to: &Path, skip: &[&str]) -> io::Result<()> {
    fs::create_dir_all(to)?;
    let mut result = Ok(());
    for entry in fs::read_dir(from)? {
        let copy = |entry: fs::DirEntry| {
            let name = entry.file_name();
            if skip.iter().any(|s| name.eq_ignore_ascii_case(s)) {
                return Ok(());
            }
            let (path, target) = (entry.path(), to.join(&name));
            if entry.file_type()?.is_dir() {
                return copy_all(&path, &target, &[]);
            }
            fs::copy(&path, target).map(drop).map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
        };
        result = result.and(entry.and_then(copy));
    }
    result
}

/// Offers to remove the version from the website, which is in the way, and does
/// it. True once it is gone and this one can go on.
pub fn replace_the_website_version() -> bool {
    /// It says itself what is in the way, like an open picture.
    const TRIES: usize = 3;
    for _ in 0..TRIES {
        let Some(remover) = Website::find().and_then(|website| website.remover) else { break };
        let question = w!("Rewarp from the website is still installed. Remove it and use the one from the Microsoft Store? Your clips and settings stay.");
        if message(question, MB_YESNO | MB_ICONQUESTION) != IDYES.0 {
            return false;
        }
        // It closes Rewarp, and without questions the settings stay.
        match Command::new(&remover).arg("/SILENT").status() {
            Ok(end) => log::info("store", &format!("the website version was to be removed: {end}")),
            Err(e) => log::warn("store", &format!("the website version could not be removed: {e}")),
        }
        if is_ready() {
            return true;
        }
    }
    if Website::find().is_some() {
        message(
            w!("Rewarp from the website is still installed. In the Windows settings, remove the one by reqonn and keep your settings. Then open Rewarp again."),
            MB_OK | MB_ICONINFORMATION,
        );
        open(INSTALLED_APPS);
    }
    false
}

fn message(text: PCWSTR, kind: MESSAGEBOX_STYLE) -> i32 {
    // SAFETY: both texts are part of the program.
    unsafe { MessageBoxW(None, text, w!("Rewarp"), kind | MB_SETFOREGROUND) }.0
}

/// Windows closes Rewarp to put in a new version. With this it starts the
/// recorder again afterwards, with this argument.
pub fn come_back_after_update(argument: &str) {
    if !is_store_app() {
        return;
    }
    let argument = win_ffi::to_wide_null(argument);
    // A crash is taken care of by the recorder itself, and after signing in
    // Windows starts it anyway.
    let only_updates = RESTART_NO_CRASH | RESTART_NO_HANG | RESTART_NO_REBOOT;
    // SAFETY: the argument ends with 0, and Windows makes a copy of it.
    if let Err(e) = unsafe { RegisterApplicationRestart(PCWSTR(argument.as_ptr()), only_updates) } {
        log::warn("store", &format!("the recorder will not start again after an update: {e}"));
    }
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
        for file in ["Rewarp.exe", "unins000.exe", "Rewarp-Uninstall.exe"] {
            fs::write(dir.join(file), "").unwrap();
        }
        let after = Website::noted_in(&key);
        // Only that of its Setup, and only from its folder.
        let own = dir.join("unins000.exe");
        let removers = [own.clone(), dir.join("unins001.exe"), dir.join("Rewarp-Uninstall.exe"), PathBuf::from(r"C:\Windows\unins000.exe")];
        let found = removers.map(|path| {
            assert!(win_ffi::reg_set_string(HKEY_CURRENT_USER, &key, "UninstallString", &format!("\"{}\"", path.display())));
            Website::noted_in(&key).and_then(|found| found.remover)
        });
        assert!(win_ffi::reg_delete_key(HKEY_CURRENT_USER, &key));
        assert!(!before, "without its program it is gone");
        assert!(after.is_some_and(|found| found.dir == *dir && found.version == "2.6.0" && found.remover.is_none()));
        assert_eq!(found, [Some(own), None, None, None]);
    }

    #[test]
    fn one_bad_file_does_not_stop_the_copy() {
        let root = TestDir::new("store-bad-file");
        let (from, to) = (root.join("Rewarp"), root.join("LocalState"));
        for folder in ["edits", "replay", "sounds"] {
            fs::create_dir_all(from.join(folder)).unwrap();
            fs::write(from.join(folder).join("1"), "x").unwrap();
        }
        for file in ["clips.db", "settings.toml", "zz.json"] {
            fs::write(from.join(file), "x").unwrap();
        }
        // Folders of these names are in the way.
        fs::create_dir_all(to.join("clips.db")).unwrap();
        fs::create_dir_all(to.join("edits").join("1")).unwrap();
        let error = take_over(&from, &to, None).unwrap_err().to_string();
        assert!(error.contains("clips.db") || error.contains("edits"), "{error}");
        assert!(to.join("settings.toml").is_file() && to.join("zz.json").is_file() && to.join("sounds/1").is_file());
        assert!(!to.join("replay").exists(), "what the replay holds stays");
        assert!(!to.join(NOT_USED_YET).exists(), "it is not copied over later changes");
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
