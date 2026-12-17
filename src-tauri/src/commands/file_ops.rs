use tauri::{AppHandle, Manager};
use super::util::open_db;
use std::fs;
use std::path::{Path, PathBuf};
use super::settings::AppSettingsState;

/// The directory that currently holds all downloaded images: the user's
/// `custom_images_dir` setting if one has been migrated to, otherwise the
/// default `{app_data_dir}/images`.
pub fn images_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    let state = app.state::<AppSettingsState>();
    let custom = state.0.read().map_err(|e| e.to_string())?.custom_images_dir.clone();
    match custom {
        Some(p) => Ok(std::path::PathBuf::from(p)),
        None => Ok(super::library::directory(app).join("images")),
    }
}

fn creator_directory(root: &Path, creator_id: &str) -> Result<PathBuf, String> {
    if creator_id.contains('/') { return Err("Invalid creator directory".into()); }
    checked_media_path(root, creator_id)
}

/// Resolves an `assets.local_path` value (e.g. `images/{creator_id}/high_res/{file}`)
/// to a full filesystem path under the current images directory. The `images/`
/// prefix is stripped before joining, since `images_dir()` already points at the
/// images root itself (whether that's the default location or a custom one).
pub fn asset_full_path(app: &AppHandle, local_path: &str) -> Result<std::path::PathBuf, String> {
    let rel = local_path.strip_prefix("images/").unwrap_or(local_path);
    checked_media_path(&images_dir(app)?, rel)
}

#[tauri::command(async)]
pub fn resolve_app_data_dir(app: AppHandle) -> Result<String, String> {
    let app_data_dir = super::library::directory(&app);
    Ok(app_data_dir.to_string_lossy().to_string())
}

#[tauri::command(async)]
pub fn resolve_images_dir(app: AppHandle) -> Result<String, String> {
    Ok(images_dir(&app)?.to_string_lossy().to_string())
}

/// Copy a downloaded asset to the user's Downloads folder.
/// Returns the destination path on success.
#[tauri::command]
pub async fn save_asset_to_downloads(app: AppHandle, local_path: String) -> Result<String, String> {
    super::image_migration::check_not_migrating(&app)?;
    // `fs::copy` of a multi-megabyte file blocks; run it off the main thread so
    // the "Save to Downloads" action doesn't stall the UI on a HDD.
    tauri::async_runtime::spawn_blocking(move || {
        let src = asset_full_path(&app, &local_path)?;

        let file_name = src.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image.jpg")
            .to_string();

        let downloads_dir = app.path().download_dir()
            .map_err(|e| e.to_string())?;

        // Avoid overwriting an existing file with the same name
        let mut dest = downloads_dir.join(&file_name);
        if dest.exists() {
            let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
            let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("jpg");
            for i in 1..=999 {
                dest = downloads_dir.join(format!("{}_{}.{}", stem, i, ext));
                if !dest.exists() { break; }
            }
            if dest.exists() {
                return Err(format!("Downloads folder already contains 999+ copies of {}", file_name));
            }
        }

        let tmp = tempfile::NamedTempFile::new_in(&downloads_dir).map_err(|e| e.to_string())?;
        fs::copy(&src, tmp.path()).map_err(|e| format!("Failed to copy to Downloads: {}", e))?;
        tmp.persist_noclobber(&dest).map_err(|e| e.error.to_string())?;
        Ok(dest.to_string_lossy().to_string())
    })
    .await
    .map_err(|e| format!("save to downloads task failed: {}", e))?
}

#[tauri::command(async)]
pub async fn clear_creator_data(app: AppHandle, creator_id: String) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    // The cascading DELETEs (assets/post_tags, ~10k rows) and the remove_dir_all
    // over tens of thousands of image files would freeze the UI if run on the
    // main thread. Hold the migration guard throughout the blocking work.
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<super::image_migration::ImageMigrationLock>();
        let _guard = lock.exclusive()?;
        let creator_images_dir = creator_directory(&images_dir(&app)?, &creator_id)?;
        // Assets, comments and post_tags are removed by ON DELETE CASCADE.
        // Also clear the sync checkpoint so the UI resets to a clean "Sync" button
        // rather than showing a stale "继续 N/..." from the previous session.
        // The creators row is intentionally kept so the creator stays in the sidebar
        // and can be re-synced without re-adding.
        let conn = open_db(&app)?;
        // One transaction for both DELETEs: an interrupted run must not leave the
        // posts deleted but the checkpoint stale (the UI would then resume from a
        // cursor pointing into an empty post table).
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM posts WHERE creator_id = ?1",
            rusqlite::params![creator_id],
        ).map_err(|e| format!("DB error: {}", e))?;
        tx.execute(
            "DELETE FROM sync_checkpoints WHERE creator_id = ?1",
            rusqlite::params![creator_id],
        ).map_err(|e| format!("DB error clearing checkpoint: {}", e))?;
        tx.commit().map_err(|e| e.to_string())?;

        // Remove the images directory for this creator if it exists.
        // File-delete failure is non-fatal: DB is already clean, so the app won't
        // reference these files again. Orphaned files only waste disk space.
        if creator_images_dir.exists() {
            if let Err(e) = std::fs::remove_dir_all(&creator_images_dir) {
                eprintln!("WARN: Could not remove image dir for creator {}: {}", creator_id, e);
            }
        }

        Ok(())
    })
    .await
    .map_err(|e| format!("clear creator data task failed: {}", e))?
}

#[tauri::command(async)]
pub async fn delete_creator(app: AppHandle, creator_id: String) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    // Same reasoning as clear_creator_data: the cascading DELETEs plus the
    // remove_dir_all over the creator's images run off the main thread.
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<super::image_migration::ImageMigrationLock>();
        let _guard = lock.exclusive()?;
        let creator_images_dir = creator_directory(&images_dir(&app)?, &creator_id)?;
        let mut conn = open_db(&app)?;
        let tx = conn.transaction().map_err(|e| e.to_string())?;
        tx.execute(
            "DELETE FROM posts WHERE creator_id = ?1",
            rusqlite::params![creator_id],
        ).map_err(|e| format!("DB error deleting posts: {}", e))?;
        tx.execute(
            "DELETE FROM sync_checkpoints WHERE creator_id = ?1",
            rusqlite::params![creator_id],
        ).map_err(|e| format!("DB error deleting checkpoint: {}", e))?;
        tx.execute(
            "DELETE FROM creators WHERE id = ?1",
            rusqlite::params![creator_id],
        ).map_err(|e| format!("DB error deleting creator: {}", e))?;
        tx.commit().map_err(|e| e.to_string())?;

        if creator_images_dir.exists() {
            if let Err(e) = std::fs::remove_dir_all(&creator_images_dir) {
                eprintln!("WARN: Could not remove image dir for creator {}: {}", creator_id, e);
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("delete creator task failed: {}", e))?
}

/// Deliberately left on the main thread: `tauri_plugin_opener::open_path` is a
/// shell/UI-open call (it hands the file to the OS), so it keeps the plain
/// synchronous command form rather than moving to the threadpool.
#[tauri::command]
pub fn open_asset_in_system(app: AppHandle, local_path: String) -> Result<(), String> {
    super::image_migration::check_not_migrating(&app)?;
    let full_path = asset_full_path(&app, &local_path)?;
    tauri_plugin_opener::open_path(
        full_path.to_str().unwrap_or(""),
        None::<&str>,
    )
    .map_err(|e| format!("Failed to open file: {}", e))
}

#[derive(Default, Debug, serde::Serialize)]
pub struct DeleteOutcome {
    cleared: usize,
    file_failures: usize,
    db_failures: usize,
    thumbnail_failures: usize,
}

#[tauri::command]
pub async fn delete_downloaded_assets(app: AppHandle, asset_ids: Vec<String>, delete_mode: String) -> Result<DeleteOutcome, String> {
    let _permit = super::library::mutate(&app)?;
    if asset_ids.is_empty() { return Ok(DeleteOutcome::default()); }
    // Per-asset loop does a DB lookup, a file delete (or trash), a thumbnail
    // delete and an UPDATE — repeated for every selected asset, so a multi-select
    // delete can occupy the main thread for seconds on a HDD. Move the whole loop
    // to a blocking pool.
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<super::image_migration::ImageMigrationLock>();
        let _guard = lock.exclusive()?;
        // Never upgrade a stale Trash confirmation to a permanent delete.
        let to_trash = {
            let state = app.state::<super::settings::AppSettingsState>();
            let s = state.0.read().unwrap_or_else(|e| e.into_inner());
            if s.delete_mode != delete_mode { return Err("Delete mode changed".into()); }
            delete_mode != "direct"
        };

        let conn = open_db(&app)?;

        delete_assets(&conn, &images_dir(&app)?, &asset_ids, to_trash, |p| {
            trash::delete(p).map_err(|e| e.to_string())
        })
    })
    .await
    .map_err(|e| format!("delete downloaded assets task failed: {}", e))?
}

// Stored paths and IPC arguments are untrusted. Reject symlinks even when the
// last component does not exist yet (e.g. a download or thumbnail destination).
pub(super) fn checked_media_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let mut path = root.to_path_buf();
    for part in rel.split('/') {
        if matches!(part, "" | "." | "..") || part.contains(['\\', ':', '\0']) {
            return Err("Invalid media path".into());
        }
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_symlink() => return Err("Symbolic links are not supported in media paths".into()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(path)
}

fn delete_assets(
    conn: &rusqlite::Connection, root: &Path, asset_ids: &[String], to_trash: bool,
    trash_file: impl Fn(&Path) -> Result<(), String>,
) -> Result<DeleteOutcome, String> {
    let remove = |path: &Path| {
        if to_trash { trash_file(path) }
        else { fs::remove_file(path).map_err(|e| e.to_string()) }
    };
    let mut outcome = DeleteOutcome::default();
    let mut removed = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut query = conn.prepare(
        "SELECT local_path, downloaded_at FROM assets WHERE id=?1 AND downloaded_at IS NOT NULL"
    ).map_err(|e| e.to_string())?;

    // Never hold a database transaction while waiting on the OS Trash.
    for id in asset_ids {
        if !seen.insert(id) { continue; }
        let Ok((local, stamp)) = query.query_row([id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) else {
            outcome.db_failures += 1;
            continue;
        };
        let rel = local.strip_prefix("images/").unwrap_or(&local);
        let result = checked_media_path(root, rel).and_then(|path| {
            if !path.is_file() { return Err("Media file unavailable".into()); }
            remove(&path)
        });
        if result.is_err() {
            outcome.file_failures += 1;
            continue;
        }
        if let Some(thumb) = super::thumbnails::thumb_path(root, &local) {
            match thumb.try_exists() {
                Ok(false) => {}
                Ok(true) if thumb.is_file() && remove(&thumb).is_ok() => {}
                _ => outcome.thumbnail_failures += 1,
            }
        }
        removed.push((id, local, stamp));
    }
    drop(query);
    if removed.is_empty() { return Ok(outcome); }

    // Check that each row still describes the exact download we removed.
    // Report a failed commit separately: the file move cannot be undone by SQLite.
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    for (id, local, stamp) in removed {
        match tx.execute(
            "UPDATE assets SET downloaded_at=NULL, byte_size=NULL, download_error=NULL,
                    download_error_kind=NULL WHERE id=?1 AND local_path=?2 AND downloaded_at=?3",
            rusqlite::params![id, local, stamp],
        ) {
            Ok(1) => outcome.cleared += 1,
            _ => outcome.db_failures += 1,
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn fixture(root: &Path) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE assets (
            id TEXT PRIMARY KEY, local_path TEXT, downloaded_at TEXT, byte_size INTEGER,
            download_error TEXT, download_error_kind TEXT
        );").unwrap();
        fs::create_dir_all(root.join("c/high_res")).unwrap();
        fs::create_dir_all(root.join("c/thumb")).unwrap();
        for id in ["a", "b"] {
            let rel = format!("c/high_res/{id}.jpg");
            fs::write(root.join(&rel), b"image").unwrap();
            fs::write(root.join(format!("c/thumb/{id}.webp")), b"thumb").unwrap();
            conn.execute("INSERT INTO assets VALUES (?1,?2,'saved',5,NULL,NULL)",
                rusqlite::params![id, format!("images/{rel}")]).unwrap();
        }
        conn
    }

    #[test]
    fn reject_external_media_paths_before_file_operations() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for name in ["", ".", "..", "../outside", "/outside", "a/b", "a\\b", "D:/outside"] {
            assert!(creator_directory(root, name).is_err());
        }
        let db = fixture(root);
        db.execute("UPDATE assets SET local_path='images/../external.jpg' WHERE id='a'", []).unwrap();
        let result = delete_assets(&db, root, &["a".into()], true, |_| panic!("unexpected trash")).unwrap();
        assert_eq!((result.cleared, result.file_failures), (0, 1));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root, root.join("link")).unwrap();
            assert!(checked_media_path(root, "link/not-created-yet").is_err());
        }
    }

    #[test]
    fn trash_failure_preserves_original_thumbnail_and_download_state() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let db = fixture(root);
        let result = delete_assets(&db, root, &["a".into(), "b".into()], true, |p| {
            if p.ends_with("a.jpg") { return Err("Trash unavailable".into()); }
            fs::rename(p, root.join(p.file_name().unwrap())).map_err(|e| e.to_string())
        }).unwrap();
        assert!(root.join("c/high_res/a.jpg").is_file());
        assert!(root.join("c/thumb/a.webp").is_file());
        assert!(!root.join("c/high_res/b.jpg").exists());
        assert_eq!(result.cleared, 1);
        assert_eq!(result.file_failures, 1);
        let saved: String = db.query_row("SELECT id FROM assets WHERE downloaded_at IS NOT NULL",
            [], |r| r.get(0)).unwrap();
        assert_eq!(saved, "a");
    }

    #[test]
    fn direct_delete_counts_only_committed_rows_and_skips_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let db = fixture(root);
        db.execute_batch("CREATE TRIGGER reject_b BEFORE UPDATE ON assets WHEN old.id='b'
            BEGIN SELECT RAISE(ABORT,'write failed'); END;").unwrap();
        let result = delete_assets(&db, root, &["a".into(), "a".into(), "b".into()], false,
            |_| panic!("direct deletion must not call Trash")).unwrap();
        assert_eq!((result.cleared, result.db_failures, result.file_failures), (1, 1, 0));
        assert!(!root.join("c/high_res/a.jpg").exists());
        assert!(!root.join("c/thumb/a.webp").exists());
    }

    #[test]
    fn failed_thumbnail_trash_preserves_the_thumbnail_and_reports_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let db = fixture(root);
        let result = delete_assets(&db, root, &["a".into()], true, |p| {
            if p.ends_with("a.webp") { return Err("Trash unavailable".into()); }
            fs::rename(p, root.join("trashed")).map_err(|e| e.to_string())
        }).unwrap();
        assert_eq!((result.cleared, result.thumbnail_failures), (1, 1));
        assert!(root.join("c/thumb/a.webp").is_file());
    }
}

/// Copies the bundled DisplayMode/ stock photos onto disk under
/// images_dir()/__demo__/{creator_id}/high_res/{filename}, so Demo Mode's
/// fictional assets (see src/lib/demoData.ts) resolve through the exact
/// same image-URL-resolution path real assets use. Idempotent: skips any
/// file that's already present, safe to call every time Demo Mode is
/// switched on.
#[tauri::command(async)]
pub fn ensure_demo_assets_on_disk(app: AppHandle) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    let lock = app.state::<super::ImageMigrationLock>();
    let _guard = lock.shared()?;
    let resource_dir = app.path().resource_dir().map_err(|e| e.to_string())?;
    let images_root = images_dir(&app)?;

    // (bundled filename, demo creator id) — must match the same mapping
    // used for each asset's local_path in src/lib/demoData.ts.
    let files: [(&str, &str); 8] = [
        ("ltapsah-mountain-wolf-7229583.jpg", "__demo_creator_1__"),
        ("pexels-dropshado-30662151.jpg", "__demo_creator_1__"),
        ("pexels-robert-schwarz-1488822070-31839964.jpg", "__demo_creator_1__"),
        ("pexels-sonneblom-10528689.jpg", "__demo_creator_1__"),
        ("pexels-alex-ning-523843601-33650553.jpg", "__demo_creator_2__"),
        ("pexels-glen-mc-call-1137859051-30447248.jpg", "__demo_creator_2__"),
        ("pexels-sefa-demirtas-2152709769-32366529.jpg", "__demo_creator_2__"),
        ("pexels-zenith-3341173-14854864.jpg", "__demo_creator_2__"),
    ];

    for (filename, creator_id) in files {
        let src = resource_dir.join("DisplayMode").join(filename);
        let dest_dir = checked_media_path(&images_root, &format!("__demo__/{creator_id}/high_res"))?;
        std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
        let dest = dest_dir.join(filename);
        if !dest.exists() {
            // Copy to a temp file in the same directory, then rename atomically —
            // so an interrupted copy (disk full, killed mid-write) never leaves a
            // truncated file at `dest` that a later idempotent call would mistake
            // for "already copied" and permanently skip.
            let tmp_dest = tempfile::NamedTempFile::new_in(&dest_dir).map_err(|e| e.to_string())?;
            std::fs::copy(&src, &tmp_dest)
                .map_err(|e| format!("Failed to copy demo asset {}: {}", filename, e))?;
            tmp_dest.persist_noclobber(&dest)
                .map_err(|e| format!("Failed to finalize demo asset {}: {}", filename, e))?;
        }
    }

    Ok(())
}
