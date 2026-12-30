//! The clips folder as a whole: which one, what is in it, importing, and
//! going back to a backup.

use super::*;

/// Looks for files that came or went, at most every 10 s. Call it on a thread
/// that has time.
pub(in super::super) fn sync_library(core: &Core) {
    let folder = {
        let Ok(mut g) = core.lock() else { return };
        if g.library_synced_at.is_some_and(|t| t.elapsed() < Duration::from_secs(10)) {
            return;
        }
        g.library_synced_at = Some(Instant::now());
        PathBuf::from(&g.config.library.folder)
    };
    let _coming = limit::ComingIn::begin(core);
    match sync(&folder) {
        Ok(()) => {
            let _ = core.lock().map(|mut g| g.clips_dirty = true);
        }
        Err(e) => log_failed(Err(e)),
    }
}

fn log_failed(synced: Result<(), String>) {
    if let Err(e) = synced {
        rewarp::log::warn("library", &format!("sync failed: {e}"));
    }
}

/// Takes a while with many new clips, so never under the core lock.
pub(super) fn sync(folder: &Path) -> Result<(), String> {
    ClipLibrary::open_own()?.sync_folder(folder)
}

/// The same change to many clips. Those that work are changed, also when
/// others fail. Their files get the details later.
pub(super) fn change_many(core: &Core, ids: &[i64], change: &ClipChange) -> Answer {
    let (root, layout) = {
        let c = hold(core);
        (PathBuf::from(&c.config.library.folder), c.config.library.layout())
    };
    let now = unix_now_secs();
    let result = with_library(core, |library| {
        let one = |id: i64| match change {
            ClipChange::Star => library.toggle_favorite(id).map(drop),
            ClipChange::Folder(to) => library.move_clip(id, to.as_deref(), &root, layout),
            ClipChange::ToTrash => library.soft_delete_clip(id, now),
            ClipChange::OutOfTrash => library.undo_delete_clip(id),
            ClipChange::Title(_) | ClipChange::DeleteForever => Err("This works for one clip only".to_owned()),
        };
        let all = || ids.iter().filter_map(|&id| one(id).err()).collect::<Vec<String>>();
        // Where files move, each one is noted at once.
        if matches!(change, ClipChange::Folder(_)) && layout == Layout::AsInApp {
            Ok(all())
        } else {
            library.all_at_once(all)
        }
    });
    let what = match change {
        ClipChange::ToTrash => "moved to the Trash",
        ClipChange::OutOfTrash => "taken out of the Trash",
        ClipChange::Folder(_) => "put into another folder",
        _ => "changed",
    };
    rewarp::log::info("request", &format!("{} clips {what}", ids.len()));
    let mut c = hold(core);
    c.clips_dirty = true;
    let message = match change {
        ClipChange::ToTrash => {
            // "Undo" is for a single clip.
            c.pending_undo = None;
            Some("Moved to the Trash".to_owned())
        }
        _ => {
            if matches!(change, ClipChange::OutOfTrash) {
                c.forget_undo(|deleted| ids.contains(&deleted));
                ids.iter().for_each(|&id| c.room.keep(id));
            }
            for &id in ids {
                c.tag_later(id);
            }
            None
        }
    };
    if let Some(why) = result?.into_iter().next() {
        return Err(why);
    }
    done(&mut c, message)
}

pub(super) fn set_folder(core: &Core, path: String) -> Answer {
    if !Path::new(&path).is_dir() {
        return Err("Clips folder does not exist".to_owned());
    }
    limit::bring_in(core, || {
        {
            let mut g = lock(core)?;
            g.use_clips_folder(path.clone());
            g.save_settings();
        }
        rewarp::log::info("request", "another clips folder was chosen");
        log_failed(sync(Path::new(&path)));
        Ok("Clips folder updated".to_owned())
    })
}

pub(super) fn import(core: &Core, folders: Vec<String>, move_files: bool) -> Answer {
    // The window does not wait for a long one, so a second could be asked for.
    static RUNS: AtomicBool = AtomicBool::new(false);
    let _claim = Claim::take(&RUNS).ok_or("Clips are being imported already")?;
    let root = PathBuf::from(&lock(core)?.config.library.folder);
    let folders: Vec<PathBuf> = folders.into_iter().map(PathBuf::from).collect();
    limit::bring_in(core, || {
        let brought = import_external_clips(&folders, &root, move_files)?;
        let synced = sync(&root);
        // They came into folders of their games, which tell the game.
        let layout = lock(core)?.config.library.layout();
        if layout != Layout::ByGame {
            file_all_away(core, &root, layout);
        }
        let message = if let Err(e) = synced {
            rewarp::log::warn("daemon", &format!("import sync failed: {e}"));
            format!("Imported {} clip(s) — library refresh failed, see log", brought.imported)
        } else {
            brought.message()
        };
        lock(core)?.push_event(message.clone());
        Ok(message)
    })
}

pub(super) fn restore(core: &Core, file: &Path, real_folders: bool) -> Answer {
    let backup = rewarp::backup::read_backup(file)?;
    // A backup sits inside its clips folder: that one is used if the current
    // one is different, as after a new installation.
    let root = match rewarp::backup::clips_root_of(file) {
        Some(root) => root,
        None => PathBuf::from(&lock(core)?.config.library.folder),
    };
    limit::bring_in(core, || {
        log_failed(sync(&root));
        // With many clips this takes a while, so the recorder's state is free.
        let (restored, missing) = with_library(core, |library| {
            rewarp::backup::apply_backup(library, &backup, &root)
        })?;
        if real_folders {
            file_all_away(core, &root, Layout::AsInApp);
        }
        let clips = with_library(core, ClipLibrary::list_active_clips).unwrap_or_default();
        let mut g = lock(core)?;
        g.use_clips_folder(root.to_string_lossy().into_owned());
        rewarp::backup::merge_config(&mut g.config, &backup);
        g.config.library.real_files = real_folders;
        for clip in clips {
            g.tag_later(clip.id);
        }
        g.save_settings();
        Ok(if missing > 0 {
            format!("Restored {restored} clips ({missing} from the backup were not found)")
        } else {
            format!("Restored {restored} clips")
        })
    })
}
