//! The storage limit. For it only clips are deleted that the user knows of:
//! nobody agreed to that for a folder full of videos that was just chosen.

use super::*;

const OVER_NOW: &str = "Over the storage limit, so old clips are no longer deleted";
const NOT_ON: &str = "Over the storage limit, so old clips are not deleted";

/// Runs `work`, which can bring in clips from elsewhere and returns what the
/// user is told. The limit waits for it. If there are too many afterwards, the
/// oldest are no longer deleted.
pub(super) fn bring_in(core: &Core, work: impl FnOnce() -> Result<String, String>) -> Answer {
    let folder = || PathBuf::from(&hold(core).config.library.folder);
    hold(core).clips_coming_in += 1;
    let before = folder();
    let known = used(core, &before);
    let worked = work();
    // Of another folder the user knows nothing yet.
    let known = if folder() == before { known } else { 0 };
    let library = hold(core).config.library.clone();
    let over = library.delete_oldest && is_over(core, library.limit_gb, known);

    let mut c = hold(core);
    if over {
        c.config.library.delete_oldest = false;
        c.save_settings();
        c.push_event(OVER_NOW.to_owned());
        rewarp::log::info("library", OVER_NOW);
    }
    c.clips_coming_in -= 1;
    c.clips_dirty = true;
    let message = worked?;
    done(&mut c, if over { format!("{message}. {OVER_NOW}") } else { message })
}

/// Sets the limit. `known`: the bytes the clips took when the user chose it.
pub(super) fn set(core: &Core, gb: u32, delete_oldest: bool, known: u64) -> Answer {
    const SAVED_SINCE: u64 = 1 << 30;
    let over = delete_oldest && is_over(core, gb, known.saturating_add(SAVED_SINCE));
    {
        let mut c = hold(core);
        let old = c.config.clone();
        let library = &mut c.config.library;
        (library.limit_gb, library.delete_oldest) = (gb, delete_oldest && !over);
        c.save_settings();
        let changed = rewarp::report::settings_changes(&old, &c.config);
        if !changed.is_empty() {
            rewarp::log::info("settings", &changed);
        }
    }
    if over {
        return Err(NOT_ON.to_owned());
    }
    let shared = core.clone();
    thread::spawn(move || enforce_quota(&shared, &[]));
    plain(&mut hold(core))
}

fn used(core: &Core, folder: &Path) -> u64 {
    with_library(core, |library| Ok(library.used_bytes(folder))).unwrap_or(0)
}

/// Whether the clips take more than `gb`, and more than the user knows of.
fn is_over(core: &Core, gb: u32, known: u64) -> bool {
    let folder = PathBuf::from(&hold(core).config.library.folder);
    let used = used(core, &folder);
    gb > 0 && used > u64::from(gb) << 30 && used > known
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::TestCore;
    use super::*;
    use rewarp::remuxer::Mp4Metadata;

    const GB: u64 = 1 << 30;

    fn ask(core: &TestCore, request: Request) -> Reply {
        handle_ipc_request(request, &core.arc())
    }

    /// A limit of 50 GB that deletes clips, and one clip of 30 GB.
    fn recorder() -> TestCore {
        let core = TestCore::new();
        add(&core, &core.clips_folder(), 30);
        {
            let library = &mut core.hold().config.library;
            (library.limit_gb, library.delete_oldest) = (50, true);
        }
        core
    }

    /// A clip as large as the list says; its file is not.
    fn add(core: &TestCore, folder: &Path, gb: u64) {
        std::fs::create_dir_all(folder).unwrap();
        let file = folder.join(format!("{gb}.mp4"));
        std::fs::write(&file, "clip").unwrap();
        let meta = Mp4Metadata { duration_secs: 1.0, width: 1920, height: 1080, fps: 60, codec: "HEVC".into(), track_count: 1 };
        let c = core.hold();
        let clip = c.library.register_clip(&file, folder, "a", "Quake", &meta, 1).unwrap();
        c.library.update_clip_after_edit(clip.id, &meta, gb * GB).unwrap();
    }

    fn limit(core: &TestCore) -> (u32, bool) {
        let library = &core.hold().config.library;
        (library.limit_gb, library.delete_oldest)
    }

    #[test]
    fn a_folder_with_too_many_clips_keeps_them() {
        let core = recorder();
        let (small, large) = (core.clips_folder().with_file_name("small"), core.clips_folder().with_file_name("large"));
        add(&core, &small, 50);
        add(&core, &large, 51);
        let choose = |folder: &Path| {
            let to = folder.to_string_lossy().into_owned();
            let reply = ask(&core, Request::MoveLibrary { to });
            assert_eq!(reply.state.unwrap().config.library.delete_oldest, limit(&core).1);
            reply.message.unwrap()
        };
        assert_eq!(choose(&small), "Clips folder updated");
        assert_eq!(limit(&core), (50, true), "they fit");
        assert_eq!(choose(&large), format!("Clips folder updated. {OVER_NOW}"));
        assert_eq!(limit(&core), (50, false));
        core.wait_for_saves();
        assert!(!core.saved_settings().library.delete_oldest);
        // Nobody switched it on again.
        choose(&small);
        assert_eq!(limit(&core), (50, false));
    }

    #[test]
    fn only_what_came_in_counts() {
        let core = recorder();
        let bring = |gb: u64, says: &str| {
            let message = bring_in(&core.arc(), || {
                assert!(!core.hold().may_delete_oldest(), "the limit waits");
                if gb > 0 {
                    add(&core, &core.clips_folder(), gb);
                }
                Ok("Imported".to_owned())
            });
            assert_eq!(message.unwrap().message.unwrap(), says);
        };
        bring(10, "Imported");
        assert!(core.hold().may_delete_oldest());
        // Favorites can be over the limit by themselves.
        add(&core, &core.clips_folder(), 20);
        bring(0, "Imported");
        assert!(core.hold().may_delete_oldest());
        bring(1, &format!("Imported. {OVER_NOW}"));
        assert!(!core.hold().may_delete_oldest());
    }

    #[test]
    fn it_looks_again_also_when_something_failed() {
        let core = recorder();
        let failed = bring_in(&core.arc(), || {
            add(&core, &core.clips_folder(), 40);
            Err("the drive is gone".to_owned())
        });
        assert_eq!(failed.unwrap_err(), "the drive is gone");
        assert_eq!((limit(&core), core.hold().clips_coming_in), ((50, false), 0));
    }

    #[test]
    fn the_user_decides_about_the_clips_they_know_of() {
        let core = recorder();
        let set = |gb, delete_oldest, known| ask(&core, Request::Limit { gb, delete_oldest, known });
        assert!(set(20, false, 0).ok);
        assert_eq!(limit(&core), (20, false));
        // Another folder was chosen, and the window had not heard of its clips.
        let refused = set(20, true, 0);
        assert_eq!((refused.ok, refused.message.as_deref()), (false, Some(NOT_ON)));
        assert_eq!(limit(&core), (20, false));
        // It asked.
        assert!(set(20, true, 30 * GB).ok);
        assert_eq!(limit(&core), (20, true));
        core.wait_for_saves();
        assert!(core.saved_settings().library.delete_oldest);
        assert!(set(40, true, 0).ok && set(0, true, 0).ok, "all of them fit");
        assert_eq!(limit(&core), (0, true));
    }
}
