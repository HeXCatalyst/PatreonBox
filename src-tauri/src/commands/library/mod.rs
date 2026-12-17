mod bridge;
mod data;
mod state;
mod transfer;
use super::settings::AppSettings;
use anyhow::{anyhow, bail, ensure, Context, Result};
pub use bridge::*;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use state::Layout;
use state::{slot, Output, Pending, Phase};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager};
use transfer::{verify_media, Manifest};

const DB: &str = "patreonbox.db";
fn checked(root: &Path, rel: &str) -> Result<PathBuf> {
    ensure!(
        !fs::symlink_metadata(root)?.is_symlink(),
        "Symbolic link at {}",
        root.display()
    );
    super::file_ops::checked_media_path(root, rel).map_err(anyhow::Error::msg)
}
fn valid_relative(rel: &str) -> Result<()> {
    ensure!(
        rel.split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':', '\0'])),
        "Invalid media path"
    );
    Ok(())
}
fn read_db(path: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}
pub(crate) fn check_migration_target(app: &AppHandle, path: &Path) -> Result<(), String> {
    let layout = app.state::<Layout>();
    if path == layout.dir.join("images") {
        return Ok(());
    }
    transfer::protect(&layout, path).map_err(|e| e.to_string())
}
pub(crate) fn directory(app: &AppHandle) -> PathBuf {
    app.state::<Layout>().dir.clone()
}

#[derive(Serialize, Deserialize, Copy, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Backup,
    Restore,
    Rollback,
}

#[derive(Deserialize)]
pub struct Request {
    mode: Mode,
    source: Option<PathBuf>,
    destination: Option<PathBuf>,
    previous: Option<String>,
    preferences: bool,
    // Reuse the preview's unique, native-generated output suffix.
    token: Option<String>,
    view_preferences: Option<[Option<u16>; 4]>,
}

#[derive(Default)]
struct Job {
    app: Option<AppHandle>,
    cancel: Arc<AtomicBool>,
    last: std::sync::Mutex<Option<Instant>>,
}
impl Job {
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire), "CANCELLED");
        Ok(())
    }
    fn progress(&self, stage: &str, done: u64, total: u64) {
        if let Some(app) = &self.app {
            let mut last = self.last.lock().unwrap();
            if done > 0 && done < total && last.is_some_and(|t| t.elapsed().as_millis() < 120) {
                return;
            }
            *last = Some(Instant::now());
            let _ = app.emit_to(
                "main",
                "library-progress",
                serde_json::json!({"stage":stage,"done":done,"total":total}),
            );
        }
    }
}

#[derive(Default)]
pub struct Gate {
    busy: AtomicBool,
    cancel: Arc<AtomicBool>,
    writers: Arc<tokio::sync::RwLock<()>>,
}
type Permit = tokio::sync::OwnedRwLockReadGuard<()>;
pub(crate) fn busy(app: &AppHandle) -> bool {
    app.state::<Gate>().busy.load(Ordering::Acquire)
}
pub(crate) fn mutate(app: &AppHandle) -> Result<Permit, String> {
    let gate = app.state::<Gate>();
    let guard = gate
        .writers
        .clone()
        .try_read_owned()
        .map_err(|_| "Library is read-only".to_string())?;
    if busy(app) {
        return Err("Library is read-only".into());
    }
    Ok(guard)
}
pub(crate) async fn checkpoint(app: &AppHandle) -> Permit {
    loop {
        if let Ok(permit) = mutate(app) {
            return permit;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tauri::command]
pub fn cancel_library_transfer(app: AppHandle) {
    app.state::<Gate>().cancel.store(true, Ordering::Release);
}

#[tauri::command]
pub async fn preview_library_transfer(
    app: AppHandle,
    request: Request,
) -> Result<transfer::Plan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = mutate(&app)?;
        let layout = app.state::<Layout>();
        transfer::plan(&layout, &request, &Job::default()).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn run_library_transfer(
    app: AppHandle,
    request: Request,
) -> Result<transfer::Plan, String> {
    let gate = app.state::<Gate>();
    gate.busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "Library is busy")?;
    gate.cancel.store(false, Ordering::Release);
    let job = Job {
        app: Some(app.clone()),
        cancel: gate.cancel.clone(),
        ..Job::default()
    };
    job.progress("prepare", 0, 0);
    let mut resume = false;
    let mode = request.mode;
    let result = async {
        let prep = async {
            // Block new mutations, let already admitted writers leave, and
            // only then pause the queue. Workers can still register files.
            let guard = gate.writers.clone().write_owned().await;
            resume = super::download_manager::pause_for_library(&app).await;
            while !super::download_manager::drained(&app).await {
                job.check().map_err(|e| e.to_string())?;
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            Ok::<_, String>(guard)
        };
        let cancelled = async {
            while !gate.cancel.load(Ordering::Acquire) {
                tokio::time::sleep(std::time::Duration::from_millis(75)).await;
            }
        };
        let _guard = tokio::select! {
            result=prep=>result?,
            _=cancelled=>return Err("CANCELLED".into()),
            _=tokio::time::sleep(std::time::Duration::from_secs(30))=>
                return Err("Timed out waiting for sync, media or download writes (30s)".into()),
        };
        let lock = app.state::<super::ImageMigrationLock>();
        let _exclusive = lock.exclusive()?;
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let layout = handle.state::<Layout>();
            let mut prefs = handle
                .state::<super::AppSettingsState>()
                .0
                .read()
                .map_err(|e| e.to_string())?
                .clone();
            prefs.view_preferences = request.view_preferences;
            transfer::run(&layout, &prefs, &request, &job).map_err(|e| format!("{e:#}"))
        })
        .await
        .map_err(|e| e.to_string())?
    }
    .await;
    if result.is_err() || mode == Mode::Backup {
        if resume {
            super::download_manager::resume_after_library(app.clone()).await;
        }
        gate.busy.store(false, Ordering::Release);
    }
    result
}

#[tauri::command]
pub fn restart_library(app: AppHandle) -> Result<(), String> {
    app.state::<Layout>()
        .arm_restart()
        .map_err(|e| e.to_string())?;
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub fn library_status(app: AppHandle) -> Result<serde_json::Value, String> {
    let layout = app.state::<Layout>();
    let state = layout.snapshot().map_err(|e| e.to_string())?;
    let switching = state
        .pending
        .as_ref()
        .is_some_and(|p| p.phase == Phase::Testing);
    let views = if state
        .pending
        .as_ref()
        .is_some_and(|p| p.mode == Mode::Restore && switching)
    {
        app.state::<super::AppSettingsState>()
            .0
            .read()
            .map_err(|e| e.to_string())?
            .view_preferences
    } else {
        None
    };
    Ok(
        serde_json::json!({"views":views,"history":state.history,"notice":layout.notice,"switching":switching,
        "restored":layout.base!=layout.dir,"ready":state.pending.is_some_and(|p|p.phase==Phase::Prepared),
        "busy":busy(&app),"slot":layout.url}),
    )
}

#[tauri::command]
pub fn confirm_library(app: AppHandle) -> Result<(), String> {
    let layout = app.state::<Layout>();
    let testing = layout.testing();
    layout.confirm().map_err(|e| format!("{e:#}"))?;
    if testing {
        let state = app.state::<super::AppSettingsState>();
        if state.0.read().is_ok_and(|s| !s.thumbs_backfilled)
            && super::thumbnails::backfill_thumbnails(app.clone()).is_ok()
        {
            let _ = state.update_at(&layout.dir.join("settings.json"), |s| {
                s.thumbs_backfilled = true
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
