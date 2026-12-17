use tauri::{AppHandle, Manager};
use tokio::sync::{RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Directory switches and destructive operations are exclusive. A retry
/// holds a read guard from path resolution through registration.
#[derive(Default)]
pub struct ImageMigrationLock(RwLock<()>);

impl ImageMigrationLock {
    pub fn exclusive(&self) -> Result<RwLockWriteGuard<'_, ()>, String> {
        self.0.try_write().map_err(|_| "Media library is busy".to_string())
    }

    pub fn shared(&self) -> Result<RwLockReadGuard<'_, ()>, String> {
        self.0.try_read().map_err(|_| "Media library is busy".to_string())
    }
}

pub fn check_not_migrating(app: &AppHandle) -> Result<(), String> {
    app.state::<ImageMigrationLock>().shared().map(drop)
}

use std::path::{Path, PathBuf};
use std::fs;
use sha2::{Sha256, Digest};
use std::io::{Read, Write};
use tauri::Emitter;

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 { break; }
        hasher.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Streams `src` to `dst`, feeding every chunk into a SHA-256 hasher as it
/// goes. Returns the source file's digest. Exactly one read of `src`.
fn copy_and_hash(src: &Path, dst: &Path) -> Result<String, String> {
    let mut src_file = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut dst_file = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let count = src_file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 { break; }
        hasher.update(&buffer[..count]);
        dst_file.write_all(&buffer[..count]).map_err(|e| e.to_string())?;
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Recursively lists every regular file under `root` as paths relative to
/// `root`, accumulating the total byte size in the same walk. Replaces the
/// separate `dir_total_size` + `list_files_recursive` pair — two HDD
/// traversals merged into one (P1-5).
fn list_files_with_sizes(root: &Path) -> Result<(Vec<PathBuf>, u64), String> {
    fn walk(base: &Path, current: &Path, out: &mut Vec<PathBuf>, total: &mut u64) -> Result<(), String> {
        for entry in std::fs::read_dir(current).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                walk(base, &path, out, total)?;
            } else {
                if !kind.is_file() { return Err("Cannot migrate links or special files".into()); }
                let size = entry.metadata().map_err(|e| e.to_string())?.len();
                *total += size;
                out.push(path.strip_prefix(base).map_err(|e| e.to_string())?.to_path_buf());
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    let mut total = 0u64;
    if root.exists() {
        walk(root, root, &mut out, &mut total)?;
    }
    Ok((out, total))
}

/// Best-effort canonicalization for a path that may not exist yet: canonicalize
/// as much of the path as actually exists on disk, then re-append the
/// non-existent tail components unchanged. Used to detect nesting between
/// `source` (which always exists) and `target` (which may not, if the user
/// is about to have it created for them).
fn best_effort_canonicalize(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    match path.parent() {
        Some(parent) if parent != path => {
            best_effort_canonicalize(parent).join(path.file_name().unwrap_or_default())
        }
        _ => path.to_path_buf(),
    }
}

// Never recursively erase a user-selected directory. Remove only files we
// actually copied, followed by now-empty subdirectories.
fn remove_copies(root: &Path, files: &[PathBuf]) -> Result<(), String> {
    let mut dirs = std::collections::BTreeSet::new();
    let mut errors = Vec::new();
    for rel in files {
        if let Err(e) = fs::remove_file(root.join(rel)) {
            if e.kind() != std::io::ErrorKind::NotFound { errors.push(e.to_string()); }
        }
        dirs.extend(rel.ancestors().skip(1).filter(|d| !d.as_os_str().is_empty()));
    }
    for dir in dirs.into_iter().rev() {
        let _ = fs::remove_dir(root.join(dir));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join(", ")) }
}

fn copy_and_commit(
    source: &Path, target: &Path, files: &[PathBuf], hash: bool,
    mut progress: impl FnMut(usize, u64), commit: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let mut copied = 0;
    let mut bytes = 0;
    let result = (|| {
        for rel in files {
            let src = source.join(rel);
            let dst = target.join(rel);
            let parent = dst.parent().ok_or("Invalid destination")?;
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            if !fs::canonicalize(parent).map_err(|e| e.to_string())?.starts_with(target) {
                return Err("Destination outside the selected directory".into());
            }
            let meta = fs::symlink_metadata(&src).map_err(|e| e.to_string())?;
            if !meta.is_file() { return Err("Source is no longer a regular file".into()); }
            let tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
            if hash {
                if copy_and_hash(&src, tmp.path())? != hash_file(tmp.path())? {
                    return Err(format!("Hash mismatch after copying {}", rel.display()));
                }
            } else {
                fs::copy(&src, tmp.path()).map_err(|e| e.to_string())?;
            }
            if tmp.as_file().metadata().map_err(|e| e.to_string())?.len() != meta.len() {
                return Err(format!("Size mismatch after copying {}", rel.display()));
            }
            tmp.persist_noclobber(&dst).map_err(|e| e.error.to_string())?;
            copied += 1;
            bytes += meta.len();
            progress(copied, bytes);
        }
        commit()
    })();
    if let Err(message) = result {
        // Remove empty parents left by an interrupted copy, without removing
        // the user-selected target itself or any files we did not publish.
        if let Some(rel) = files.get(copied) {
            for parent in rel.ancestors().skip(1).filter(|p| !p.as_os_str().is_empty()) {
                let _ = fs::remove_dir(target.join(parent));
            }
        }
        if let Err(cleanup) = remove_copies(target, &files[..copied]) {
            return Err(format!("{message}. Cleanup failed: {cleanup}"));
        }
        return Err(message);
    }
    if let Err(e) = remove_copies(source, files) {
        eprintln!("WARN: Migration committed, old files remain: {e}");
    }
    // A source containing empty folders must still be usable as a target on
    // a future move back. Never remove files added after the scan.
    prune_empty_directories(source);
    Ok(())
}

fn prune_empty_directories(root: &Path) {
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                prune_empty_directories(&entry.path());
            }
        }
        let _ = fs::remove_dir(root);
    }
}

/// Copies every file from the current images directory to `target_dir`,
/// verifies each one (size or hash, per settings.migration_verify_mode),
/// then deletes the originals only once every file has been verified.
/// On any failure: deletes whatever was already copied into `target_dir`,
/// leaves the source completely untouched, and returns an error.
#[tauri::command]
pub async fn migrate_images_dir(app: AppHandle, target_dir: Option<String>) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    let lock_state = app.state::<ImageMigrationLock>();
    let _guard = lock_state.exclusive()?;
    super::download_manager::check_idle_for_migration(&app).await?;
    let is_restore_to_default = target_dir.is_none();
    let target_dir = match target_dir {
        Some(t) => t,
        None => {
            let app_data_dir = super::library::directory(&app);
            app_data_dir.join("images").to_string_lossy().to_string()
        }
    };
    let target = PathBuf::from(&target_dir);
    let source = super::file_ops::images_dir(&app)?;

    // --- Pre-checks: read-only, touch nothing on disk yet ---
    if !source.exists() {
        return Err("Cannot access the current images directory — if it's on an external drive, reconnect it and try again.".to_string());
    }

    if !target.is_absolute() || target.components().any(|c| c == std::path::Component::ParentDir) {
        return Err("Invalid target directory".into());
    }
    if target.exists() {
        let has_entries = std::fs::read_dir(&target)
            .map_err(|e| format!("Cannot read target directory: {}", e))?
            .next().is_some();
        if has_entries {
            return Err("Target folder must be empty".to_string());
        }
    }

    // Reject a target that is nested inside the source, or that the source is
    // nested inside — either way, deleting the source at the end of a
    // successful migration would also delete (part of) the just-copied
    // target, or vice versa. Canonicalize both first since `target` may not
    // exist yet (symlinks / relative components could otherwise defeat a
    // plain string prefix check).
    let source_canon = best_effort_canonicalize(&source);
    let target_canon = best_effort_canonicalize(&target);
    super::library::check_migration_target(&app, &target_canon)?;
    if target_canon.starts_with(&source_canon) || source_canon.starts_with(&target_canon) {
        return Err("Target folder cannot be inside, or contain, the current images folder".to_string());
    }

    // --- Now safe to create the target directory if it doesn't exist yet ---
    if !target.exists() {
        std::fs::create_dir_all(&target).map_err(|e| format!("Cannot create target directory: {}", e))?;
    }

    let target = fs::canonicalize(&target).map_err(|e| e.to_string())?;
    if target.starts_with(&source_canon) || source_canon.starts_with(&target) {
        return Err("Source and target must be separate directories".into());
    }
    let scan_root = source.clone();
    let (files, total_bytes) = tauri::async_runtime::spawn_blocking(move || list_files_with_sizes(&scan_root))
        .await.map_err(|e| e.to_string())??;

    let available = fs4::available_space(&target)
        .map_err(|e| format!("Cannot check free disk space: {}", e))?;
    if available < total_bytes {
        return Err(format!(
            "Not enough free space at destination: need {} bytes, have {} bytes",
            total_bytes, available
        ));
    }

    let verify_mode = {
        let settings_state = app.state::<super::settings::AppSettingsState>();
        let guard = settings_state.0.read().map_err(|e| e.to_string())?;
        guard.migration_verify_mode.clone()
    };

    let phase = if verify_mode == "hash" { "verifying" } else { "copying" };

    // Record this migration attempt in the history table (best-effort — a missing
    // record_id just means the history row couldn't be written, the migration
    // itself proceeds regardless). Done after the lock is acquired so pre-check
    // failures (target not empty, nested dirs, no disk space) don't litter the
    // history with attempts that never started copying.
    let record_id = super::migration_history::record_migration_start(
        &app,
        &source.to_string_lossy(),
        &target.to_string_lossy(),
        is_restore_to_default,
        &verify_mode,
    );

    // The copy loop is pure synchronous I/O (std::fs copy/hash). Running it
    // inline in this async fn blocks a tokio worker for the entire duration —
    // GB-scale copies can take minutes. spawn_blocking moves it to the
    // blocking-thread pool so the async runtime stays responsive (P1-5).
    let app2 = app.clone();
    let previous = source.clone();
    let next = PathBuf::from(&target_dir);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let mut copied_bytes: u64 = 0;
        let mut files_copied: usize = 0;
        let mut last_emit = std::time::Instant::now();
        let emit_interval = std::time::Duration::from_millis(100);
        let pct_step = (total_bytes / 100).max(1);
        let mut last_pct = 0u64;

        let result = copy_and_commit(&source, &target, &files, verify_mode == "hash", |count, bytes| {
            files_copied = count;
            copied_bytes = bytes;
            // Throttle progress emit to ≥100ms or ≥1% — previously emitted per
            // file (thousands of IPC events on a GB-scale copy, each waking the
            // frontend's event handler). DB progress is still persisted every 50
            // files for crash recovery.
            if files_copied % 50 == 0 {
                super::migration_history::record_migration_progress(&app2, &record_id, copied_bytes);
            }
            let now = std::time::Instant::now();
            let pct = copied_bytes / pct_step;
            if now.duration_since(last_emit) >= emit_interval || pct > last_pct {
                last_emit = now;
                last_pct = pct;
                let _ = app2.emit("image-migration-progress", serde_json::json!({
                    "current_bytes": copied_bytes,
                    "total_bytes": total_bytes,
                    "phase": phase
                }));
            }
        }, || {
            // Resolve the new media scope before publishing settings. Any error
            // before publication leaves the source files and live path intact.
            app2.asset_protocol_scope().allow_directory(&target, true).map_err(|e| e.to_string())?;
            let state = app2.state::<super::settings::AppSettingsState>();
            state.update_at(&super::settings::settings_path(&app2)?, |s| {
                s.custom_images_dir = if is_restore_to_default { None } else { Some(target_dir) };
            }).map_err(|e| format!("Failed to persist new images directory: {e}"))
        });
        if let Err(msg) = result {
            super::migration_history::record_migration_finish(
                &app2, &record_id, "failed",
                files_copied, total_bytes, copied_bytes, Some(&msg),
            );
            return Err(msg);
        }

        super::migration_history::record_migration_finish(
            &app2, &record_id, "success",
            files_copied, total_bytes, copied_bytes, None,
        );

        let _ = app2.emit("image-migration-progress", serde_json::json!({
            "current_bytes": total_bytes,
            "total_bytes": total_bytes,
            "phase": "done"
        }));

        Ok(())
    })
    .await
    .map_err(|e| format!("migration task panicked: {}", e))?;

    result?;
    let state = app.state::<super::DownloadManagerState>();
    state.0.lock().await.relocate(&previous, &next);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::settings::{AppSettings, AppSettingsState};

    #[test]
    fn migration_rolls_back_verified_copies_without_touching_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let source = base.join("old");
        let target = base.join("new");
        fs::create_dir_all(source.join("nested")).unwrap();
        fs::create_dir_all(source.join("empty/thumb")).unwrap();
        fs::create_dir(&target).unwrap();
        fs::write(source.join("nested/example.jpg"), b"example").unwrap();
        let (files, _) = list_files_with_sizes(&source).unwrap();
        let state = AppSettingsState(std::sync::RwLock::new(AppSettings::default()));
        let settings = base.join("settings.json");
        state.update_at(&settings, |s| s.custom_images_dir = Some(source.display().to_string())).unwrap();
        let before = fs::read(&settings).unwrap();
        for hash in [false, true] {
            let failure = copy_and_commit(&source, &target, &files, hash, |_, _| {}, || {
                assert_eq!(fs::read(target.join("nested/example.jpg")).unwrap(), b"example");
                fs::write(target.join("unrelated"), b"keep").unwrap();
                state.update_at(&base, |s| s.custom_images_dir = None)
            });
            assert!(failure.is_err());
            assert_eq!(fs::read(&settings).unwrap(), before);
            assert_eq!(fs::read(source.join("nested/example.jpg")).unwrap(), b"example");
            assert!(!target.join("nested").exists());
            assert_eq!(fs::read(target.join("unrelated")).unwrap(), b"keep");
        }
        copy_and_commit(&source, &target, &files, true, |_, _| {}, || {
            state.update_at(&settings, |s| s.custom_images_dir = Some(target.display().to_string()))
        }).unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read(target.join("nested/example.jpg")).unwrap(), b"example");
        let saved: AppSettings = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
        assert_eq!(saved.custom_images_dir, Some(target.display().to_string()));
    }
}
