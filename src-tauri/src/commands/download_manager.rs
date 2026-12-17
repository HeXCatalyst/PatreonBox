use std::collections::HashMap;
use tokio::io::AsyncWriteExt;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

use super::util::{build_http_client, open_db};

/// One row in the global Downloads page. Serialized to the frontend.
#[derive(Clone, serde::Serialize)]
pub struct DownloadJob {
    pub asset_id: String,
    pub creator_id: String,
    pub file_name: String,
    pub status: String, // "queued" | "downloading" | "paused" | "done" | "failed" | "cancelled"
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub error: Option<String>,
    /// Stable failure category (see `error_kind`), shipped alongside the
    /// free-form `error` text so the UI picks its copy from a value it can
    /// switch on instead of pattern-matching a diagnostic message.
    pub error_kind: Option<String>,
}

/// Full queue state for the frontend: the job list plus whether the queue is
/// paused (which the job rows alone can't convey — a paused queue still has
/// "queued" jobs). Drives the animated Downloads icon's three states.
#[derive(Clone, serde::Serialize)]
pub struct DownloadState {
    pub jobs: Vec<DownloadJob>,
    pub paused: bool,
}

/// The slice of a job the always-mounted app shell needs (P1-6): identity and
/// status, nothing else. `get_download_state` ships whole rows — file names, byte
/// counters, error strings — and the root pulled that entire list on every launch
/// only to count the outstanding jobs for the sidebar badge.
#[derive(Clone, serde::Serialize)]
pub struct DownloadJobLite {
    pub asset_id: String,
    pub status: String,
}

/// Summary-only queue state: the outstanding jobs plus the queue-wide pause flag
/// (a paused queue still has "queued" rows, so the rows alone can't convey it).
#[derive(Clone, serde::Serialize)]
pub struct DownloadSummaryState {
    pub active: Vec<DownloadJobLite>,
    pub paused: bool,
}

struct JobEntry {
    job: DownloadJob,
    source_url: String,
    dest: std::path::PathBuf,
    attempts: u32,
    /// Bytes already on disk in this job's `.part` file that the next attempt
    /// should resume from. Zero means start clean.
    ///
    /// Session-scoped on purpose. Patreon's CDN links are signed and expire, so
    /// a `.part` left over from a previous run may belong to a URL that no
    /// longer serves the same bytes — appending to it with a Range request
    /// would silently produce a corrupt file. Only a pause or retry *within
    /// this run*, where the URL is known to be the same one, sets this.
    resume_from: u64,
}

/// Cached HTTP client + the proxy settings it was built for, so we only rebuild
/// the expensive Client (native-tls stack init + `scutil` proxy resolution) when
/// the proxy mode/url or timeout actually changes — not once per download.
/// reqwest::Client is internally an Arc, so clone is cheap.
struct CachedClient {
    client: reqwest::Client,
    proxy_mode: String,
    proxy_url: Option<String>,
    timeout_secs: u32,
}

pub struct DownloadManager {
    order: Vec<String>,                  // asset_ids, insertion order
    entries: HashMap<String, JobEntry>,
    paused: bool,
    active: usize,
    supervisor_running: bool,
    /// Assets with a registration retry in flight, and when the claim was taken.
    ///
    /// Claimed and released while holding the queue lock, and *only* for those
    /// two moments: the file and database work happens outside the lock (§81).
    /// Without it, two overlapping retries for one asset (a double click, or a
    /// single retry racing "retry all") would both register it, and whichever
    /// verdict landed last would overwrite the other — a `FILE_MISSING` failure
    /// could undo a registration that had just succeeded.
    ///
    /// The timestamp bounds the claim's life (`REGISTRATION_CLAIM_LEASE`), so a
    /// claim leaked by a panic inside the work can't disable that asset's retries
    /// until the app restarts.
    registering: HashMap<String, Instant>,
    cached_client: Option<CachedClient>,
    /// Patreon session-cookie header plus when it was read (P2-2). `patreon_cookie_header`
    /// hops to the webview thread for a full cookie-store read; a 500-file queue
    /// used to pay that round trip once per file. The `None` case is cached too —
    /// a signed-out webview shouldn't be re-interrogated per download either.
    cached_cookie: Option<(Option<String>, Instant)>,
}

impl DownloadManager {
    fn new() -> Self {
        DownloadManager {
            order: Vec::new(),
            entries: HashMap::new(),
            paused: false,
            active: 0,
            supervisor_running: false,
            registering: HashMap::new(),
            cached_client: None,
            cached_cookie: None,
        }
    }
    // Completed and failed jobs retain absolute paths even when no workers
    // are running. Registration retries must use the newly committed root.
    pub(super) fn relocate(&mut self, previous: &std::path::Path, next: &std::path::Path) {
        for entry in self.entries.values_mut() {
            if let Ok(rel) = entry.dest.strip_prefix(previous) {
                entry.dest = next.join(rel);
            }
        }
    }

    fn snapshot(&self) -> Vec<DownloadJob> {
        self.order.iter().filter_map(|id| self.entries.get(id)).map(|e| e.job.clone()).collect()
    }
    /// Take the registration claim for one asset. `false` means a retry is
    /// already running for it, so the caller must not start a second one. An
    /// expired claim (see `REGISTRATION_CLAIM_LEASE`) is taken over rather than
    /// honoured.
    fn claim_registration(&mut self, asset_id: &str) -> bool {
        match self.registering.get(asset_id) {
            Some(at) if at.elapsed() < REGISTRATION_CLAIM_LEASE => false,
            _ => {
                self.registering.insert(asset_id.to_string(), Instant::now());
                true
            }
        }
    }
    fn release_registration(&mut self, asset_id: &str) {
        self.registering.remove(asset_id);
    }
    fn has_queued(&self) -> bool {
        self.order.iter().any(|id| self.entries.get(id).map(|e| e.job.status == "queued").unwrap_or(false))
    }
}

/// How long a registration claim is honoured before another retry may take it
/// over.
///
/// A registration retry is a file stat plus one UPDATE — milliseconds — and it
/// releases its claim explicitly. The lease only exists so that a claim leaked
/// by a panic inside the work (which skips the single release point) can't keep
/// that asset un-retryable until the app restarts.
const REGISTRATION_CLAIM_LEASE: Duration = Duration::from_secs(60);

pub struct DownloadManagerState(pub Arc<Mutex<DownloadManager>>);
impl DownloadManagerState {
    pub fn new() -> Self { DownloadManagerState(Arc::new(Mutex::new(DownloadManager::new()))) }
}

// Migration holds the exclusive guard before this check. Enqueue checks the
// guard under the queue mutex, so no worker can start against an obsolete root.
pub(super) async fn check_idle_for_migration(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<DownloadManagerState>();
    let m = state.0.lock().await;
    if m.active > 0 || !m.registering.is_empty() || m.entries.values().any(|entry| {
        matches!(entry.job.status.as_str(), "queued" | "downloading" | "paused")
    }) {
        return Err("downloads_pending".into());
    }
    Ok(())
}

/// Where a download's in-progress bytes live.
///
/// Appends `.part` rather than using `with_extension`, which *replaces* the
/// extension — "a.zip" and "a.jpg" would both map to "a.part" and clobber each
/// other mid-download.
fn part_path(dest: &std::path::Path) -> std::path::PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

/// Delete a job's partial bytes. Called when a job is cancelled or abandoned, so
/// half-finished files don't accumulate in the images directory.
fn remove_partial(dest: &std::path::Path) {
    let _ = std::fs::remove_file(part_path(dest));
}

fn emit_batch(app: &AppHandle, jobs: &[DownloadJob]) {
    for batch in jobs.chunks(512) {
        let _ = app.emit("download-jobs-update", batch);
    }
}

fn emit_job(app: &AppHandle, job: &DownloadJob) {
    let _ = app.emit("download-job-update", job);
}

/// Drop a job from the queue and tell the frontend it's gone.
///
/// The removal event matters: `download-job-update` is an upsert on the
/// frontend, so a deleted job has no way to express itself through that channel
/// and the row would linger until something happened to call `refresh()`. That
/// left a cancelled in-flight download visibly "downloading" — with a ticking
/// progress bar — well after the user cancelled it, and kept it counted in the
/// sidebar badge.
fn remove_job(app: &AppHandle, m: &mut DownloadManager, asset_id: &str) {
    m.entries.remove(asset_id);
    m.order.retain(|id| id != asset_id);
    let _ = app.emit("download-job-removed", asset_id);
}

/// Bulk form of `remove_job`: one pass over `order` regardless of how many jobs
/// are being dropped.
fn remove_jobs(app: &AppHandle, m: &mut DownloadManager, asset_ids: &[String]) {
    drop_jobs(m, asset_ids, &AppEffects(app));
}

/// How many finished jobs the in-memory queue keeps (P2-10).
///
/// Completed rows are history for the Downloads page, and nothing pruned them:
/// a 10k-file batch left 10k jobs resident for the rest of the session, so every
/// snapshot — including the launch seed — paid for all of them. The newest 200
/// are more than anyone scrolls back through, and `clear_completed_downloads`
/// still clears them on demand.
const MAX_DONE_JOBS: usize = 200;

/// Ids of the done jobs to drop so at most `max` remain, oldest first. Pure, so
/// the eviction order is unit-testable without a manager or an app handle.
/// Only `done` rows are candidates: a failed job is still actionable, and a
/// cancelled one is removed by its own worker.
fn excess_done_jobs(
    order: &[String],
    entries: &HashMap<String, JobEntry>,
    max: usize,
) -> Vec<String> {
    let done: Vec<&String> = order.iter()
        .filter(|id| entries.get(*id).map(|e| e.job.status == "done").unwrap_or(false))
        .collect();
    if done.len() <= max { return Vec::new(); }
    done[..done.len() - max].iter().map(|id| (*id).clone()).collect()
}

/// Read the live concurrency / retry / delay settings each time (so changes apply mid-run).
fn read_download_settings(app: &AppHandle) -> (usize, u32, bool, u32, bool, u32) {
    let state = app.state::<super::settings::AppSettingsState>();
    let s = state.0.read().unwrap_or_else(|e| e.into_inner());
    (
        (s.download_concurrency.clamp(1, 10)) as usize,
        s.download_retries,
        s.image_download_delay_enabled,
        s.image_download_delay_ms,
        s.image_download_jitter_enabled,
        s.image_download_jitter_ms,
    )
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Enqueue a creator's pending assets (or a specific set) and make sure the worker
/// pool is draining the queue. "pending" = downloaded_at IS NULL AND download_error
/// IS NULL, restricted to the enabled asset types.
#[tauri::command]
pub async fn start_downloads(
    app: AppHandle,
    creator_id: Option<String>,
    asset_ids: Option<Vec<String>>,
    enabled_types: Option<Vec<String>>,
    max_posts: Option<u32>,
) -> Result<usize, String> {
    let _permit = super::library::mutate(&app)?;
    // The public shape stays a count (the frontend reads it in several places);
    // the ids are what a caller that cleared failure records first needs, to see
    // exactly which assets it must put back.
    Ok(start_downloads_inner(app, creator_id, asset_ids, enabled_types, max_posts).await?.len())
}

/// Enqueue and report *which* assets were enqueued.
///
/// `start_downloads` is the counting wrapper. `requeue_failed_downloads` uses the
/// ids: it clears `download_error` before enqueueing (the SELECT below requires
/// a NULL error), so it must know precisely which assets were left behind in
/// order to restore their records.
async fn start_downloads_inner(
    app: AppHandle,
    creator_id: Option<String>,
    asset_ids: Option<Vec<String>>,
    enabled_types: Option<Vec<String>>,
    // When downloading a whole creator, optionally scope to just its newest N
    // posts (matches the toolbar's post-count field). Ignored for asset-id
    // downloads. None = every post.
    max_posts: Option<u32>,
) -> Result<Vec<String>, String> {
    super::image_migration::check_not_migrating(&app)?;
    // Query and validate paths off the async worker before taking the queue lock.
    struct Row { id: String, creator_id: String, source_url: String, local_path: String, file_name: String }
    let handle = app.clone();
    let (root, planned) = tauri::async_runtime::spawn_blocking(move || {
        let app = handle;
        let rows: Vec<Row> = {
            let conn = open_db(&app)?;
            // An explicit whole-creator download is a deliberate user action, so also
            // re-attempt assets that previously errored (e.g. attachments/videos that
            // 403'd before auth cookies were wired up). Clear their error flag so the
            // SELECT below re-enqueues them instead of skipping on `download_error IS NULL`.
            //
            // Permanent failures are deliberately left alone. download_streaming
            // already decides which HTTP codes can't recover (401/403/404/410 — an
            // expired signed CDN link, a deleted file) and records that verdict as
            // download_error_kind; clearing it too would throw that work away and
            // re-queue hundreds of guaranteed-to-fail requests on every click, each
            // one paying the full request + pacing delay while pushing genuinely new
            // assets to the back of the queue. Re-syncing the creator's posts mints
            // fresh signed URLs; `retry_download` / `retry_all_failed` are the
            // escape hatch once that's happened, since those target failed rows
            // explicitly and clear the kind regardless of its value. NULL kind =
            // recorded before this column existed, so those keep the old
            // retry-everything behaviour.
            if let Some(cid) = &creator_id {
                let _ = conn.execute(
                    "UPDATE assets SET download_error = NULL, download_error_kind = NULL
                     WHERE downloaded_at IS NULL AND download_error IS NOT NULL AND source_url IS NOT NULL
                       AND (download_error_kind IS NULL OR download_error_kind <> 'permanent')
                       AND post_id IN (SELECT id FROM posts WHERE creator_id = ?1)",
                    rusqlite::params![cid],
                );
            }
            let type_filter = match &enabled_types {
                Some(types) if !types.is_empty() => {
                    let ph: Vec<String> = types.iter().enumerate().map(|(i, _)| format!("?{}", i + 2)).collect();
                    format!("AND (a.media_type IN ({}) OR a.media_type IS NULL)", ph.join(", "))
                }
                _ => String::new(),
            };
            let (scope, first_param): (&str, rusqlite::types::Value) = if let Some(cid) = &creator_id {
                ("p.creator_id = ?1", rusqlite::types::Value::Text(cid.clone()))
            } else if let Some(ids) = &asset_ids {
                // handled below via IN clause; use a dummy first param slot
                let _ = ids;
                ("1 = ?1", rusqlite::types::Value::Integer(1))
            } else {
                ("1 = ?1", rusqlite::types::Value::Integer(1))
            };
            let id_filter = match &asset_ids {
                Some(ids) if !ids.is_empty() => {
                    let base = 2 + enabled_types.as_ref().map(|t| t.len()).unwrap_or(0);
                    let ph: Vec<String> = ids.iter().enumerate().map(|(i, _)| format!("?{}", base + i)).collect();
                    format!("AND a.id IN ({})", ph.join(", "))
                }
                _ => String::new(),
            };
            // Scope a whole-creator download to its newest N posts (published_at is
            // an ISO 8601 string, so lexical DESC == chronological). N is a validated
            // u32, safe to inline; the subquery reuses ?1 (the creator id).
            let post_limit_filter = match (&creator_id, max_posts) {
                (Some(_), Some(n)) if n > 0 => format!(
                    "AND p.id IN (SELECT id FROM posts WHERE creator_id = ?1 ORDER BY published_at DESC LIMIT {n})"
                ),
                _ => String::new(),
            };
            let sql = format!(
                "SELECT a.id, p.creator_id, a.source_url, a.local_path, a.file_name
                 FROM assets a JOIN posts p ON a.post_id = p.id
                 WHERE {scope}
                   AND a.downloaded_at IS NULL AND a.download_error IS NULL
                   AND a.source_url IS NOT NULL
                   {type_filter} {id_filter} {post_limit_filter}
                 ORDER BY a.created_at ASC"
            );
            let mut params: Vec<rusqlite::types::Value> = vec![first_param];
            if let Some(types) = &enabled_types {
                params.extend(types.iter().map(|t| rusqlite::types::Value::Text(t.clone())));
            }
            if let Some(ids) = &asset_ids {
                params.extend(ids.iter().map(|i| rusqlite::types::Value::Text(i.clone())));
            }
            let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
            let mapped = stmt.query_map(rusqlite::params_from_iter(params), |r| {
                Ok(Row { id: r.get(0)?, creator_id: r.get(1)?, source_url: r.get(2)?, local_path: r.get(3)?, file_name: r.get(4)? })
            }).map_err(|e| e.to_string())?;
            mapped.filter_map(|r| r.ok()).collect()
        };

        let root = super::file_ops::images_dir(&app)?;
        let planned = rows.into_iter().map(|row| {
            let rel = row.local_path.strip_prefix("images/").unwrap_or(&row.local_path);
            let dest = super::file_ops::checked_media_path(&root, rel)?;
            Ok::<_, String>((row, dest))
        }).collect::<Result<Vec<_>, _>>()?;
        Ok::<_, String>((root, planned))
    }).await.map_err(|e| e.to_string())??;
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let mut added: Vec<String> = Vec::new();
    {
        let mut m = mgr_arc.lock().await;
        super::image_migration::check_not_migrating(&app)?;
        if root != super::file_ops::images_dir(&app)? { return Err("Images directory changed".into()); }
        let mut batch = Vec::new();
        for (row, dest) in planned {
            // Skip assets already tracked as queued/downloading.
            if let Some(e) = m.entries.get(&row.id) {
                if matches!(e.job.status.as_str(), "queued" | "downloading" | "paused" | "cancelled") { continue; }
            }
            let job = DownloadJob {
                asset_id: row.id.clone(),
                creator_id: row.creator_id,
                file_name: row.file_name,
                status: "queued".into(),
                bytes_done: 0,
                bytes_total: None,
                error: None,
                error_kind: None,
            };
            if !m.entries.contains_key(&row.id) { m.order.push(row.id.clone()); }
            // A fresh job always opens its partial file with truncate. No
            // per-file filesystem calls while holding the queue mutex.
            m.entries.insert(row.id.clone(), JobEntry {
                job: job.clone(), source_url: row.source_url, dest, attempts: 0, resume_from: 0,
            });
            batch.push(job);
            added.push(row.id.clone());
        }
        emit_batch(&app, &batch);
        ensure_supervisor(&app, &mgr_arc, &mut m);
    }
    Ok(added)
}

#[tauri::command]
pub async fn get_download_state(app: AppHandle) -> DownloadState {
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let m = mgr_arc.lock().await;
    DownloadState { jobs: m.snapshot(), paused: m.paused }
}

/// The app shell's seed: only the jobs that can affect the badge or the animated
/// icon (P1-6). Done/failed/cancelled rows are excluded by construction, so this
/// stays small no matter how long the session has been running — unlike the full
/// state, whose size is bounded only by `MAX_DONE_JOBS`.
#[tauri::command]
pub async fn get_download_summary(app: AppHandle) -> DownloadSummaryState {
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let m = mgr_arc.lock().await;
    let active = m.order.iter()
        .filter_map(|id| m.entries.get(id))
        .filter(|e| matches!(e.job.status.as_str(), "downloading" | "queued" | "paused"))
        .map(|e| DownloadJobLite { asset_id: e.job.asset_id.clone(), status: e.job.status.clone() })
        .collect();
    DownloadSummaryState { active, paused: m.paused }
}

#[tauri::command]
pub async fn pause_downloads(app: AppHandle) {
    let Ok(_permit) = super::library::mutate(&app) else { return };
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let mut m = mgr_arc.lock().await;
    m.paused = true;
    // Pause/resume don't touch job rows, so emit a dedicated event to keep the
    // frontend's paused state (and the animated icon) in sync across views.
    let _ = app.emit("download-paused", true);
}

#[tauri::command]
pub async fn resume_downloads(app: AppHandle) {
    let Ok(_permit) = super::library::mutate(&app) else { return };
    resume_after_library(app).await;
}

pub(super) async fn pause_for_library(app: &AppHandle) -> bool {
    let state = app.state::<DownloadManagerState>();
    let mut m = state.0.lock().await;
    if m.paused { return false; }
    m.paused = true;
    let _ = app.emit("download-paused", true);
    true
}

pub(super) async fn drained(app: &AppHandle) -> bool {
    let state = app.state::<DownloadManagerState>();
    let m = state.0.lock().await;
    m.active == 0 && m.registering.is_empty()
}

pub(super) async fn resume_after_library(app: AppHandle) {
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let mut m = mgr_arc.lock().await;
    m.paused = false;
    // Workers that stopped mid-stream parked themselves as "paused". Put them
    // back in the queue so the supervisor picks them up; each keeps its
    // resume_from, so it continues rather than restarting.
    let mut batch = Vec::new();
    for id in m.order.clone() {
        if let Some(e) = m.entries.get_mut(&id) {
            if e.job.status == "paused" {
                e.job.status = "queued".into();
                batch.push(e.job.clone());
            }
        }
    }
    emit_batch(&app, &batch);
    let _ = app.emit("download-paused", false);
    ensure_supervisor(&app, &mgr_arc, &mut m);
}

/// Remove a job from the queue / list. An in-flight download is left to finish
/// (its file is fine); it simply won't be retried. Queued/failed/done are dropped.
#[tauri::command]
pub async fn cancel_download(app: AppHandle, asset_id: String) {
    let Ok(_permit) = super::library::mutate(&app) else { return };
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let mut m = mgr_arc.lock().await;
    let downloading = m.entries.get(&asset_id).map(|e| e.job.status == "downloading").unwrap_or(false);
    if !downloading {
        // Includes paused jobs, which own a half-written .part file. An in-flight
        // one is left to its worker, which deletes the partial on the way out.
        if let Some(e) = m.entries.get(&asset_id) { remove_partial(&e.dest); }
        remove_job(&app, &mut m, &asset_id);
    } else if let Some(e) = m.entries.get_mut(&asset_id) {
        // Mark so the worker discards the result instead of requeuing.
        e.job.status = "cancelled".into();
    }
}

/// What a retry of one asset should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RetryRoute {
    /// The bytes are on disk; only the library registration is missing.
    Registration,
    /// Everything else: clear the recorded failure and re-queue the download.
    Download,
}

/// Route a retry from the recorded failure kind. `None` (a legacy row, or a job
/// that never failed) and `FILE_MISSING` both go back through the normal
/// download path — the only route that can recover a file that is gone.
fn retry_route(kind: Option<&str>) -> RetryRoute {
    match kind {
        Some(k) if error_kind::needs_registration_retry(k) => RetryRoute::Registration,
        _ => RetryRoute::Download,
    }
}

/// Where a per-asset retry should send its work, and where its saved file is.
#[derive(Debug, PartialEq, Eq)]
struct RetryPlan {
    route: RetryRoute,
    dest: Option<std::path::PathBuf>,
}

/// Resolve an `assets.local_path` to a full path (production:
/// `file_ops::asset_full_path`). Injected so the planner needs no AppHandle.
type PathResolver<'a> = &'a dyn Fn(&str) -> Option<std::path::PathBuf>;

/// Route a single-asset retry: the resident queue row first, the asset row
/// second.
///
/// The row first because it knows the exact path this session's download used
/// *and* the in-memory failure kind — which may never have reached the database,
/// since the failure write is best-effort. The asset row second because a
/// failure from a previous run left no queue row, and its recorded kind plus
/// `local_path` is enough to route the retry without re-syncing the posts.
///
/// `asset_row` is that lookup: `Ok((local_path, kind))`, or `Err` when there is
/// no such row (or it couldn't be read). `None` means the queue row already
/// answered, so the database was deliberately not consulted.
fn plan_retry_one(
    m: &DownloadManager,
    asset_id: &str,
    asset_row: Option<Result<(String, Option<String>), String>>,
    resolve: PathResolver<'_>,
) -> RetryPlan {
    if let Some(e) = m.entries.get(asset_id) {
        return RetryPlan { route: retry_route(e.job.error_kind.as_deref()), dest: Some(e.dest.clone()) };
    }
    match asset_row {
        Some(Ok((local_path, kind))) => RetryPlan {
            route: retry_route(kind.as_deref()),
            dest: resolve(&local_path),
        },
        // Nothing recorded: let the download path report what is wrong (a
        // database problem, or a record that no longer exists) rather than
        // silently doing nothing.
        _ => RetryPlan { route: RetryRoute::Download, dest: None },
    }
}

/// One failed asset the database knows about, with what a retry needs — and the
/// record itself, so a retry that cannot start can put it back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FailedAsset {
    id: String,
    local_path: String,
    kind: Option<String>,
    /// The recorded `download_error` message. Kept so `requeue_failed_downloads`
    /// can restore the record when the enqueue does not start.
    msg: String,
}

/// One registration retry: which asset, and where its bytes should be.
#[derive(Debug, PartialEq, Eq)]
struct RetryTarget {
    asset_id: String,
    dest: Option<std::path::PathBuf>,
}

/// The work a "retry all failed" run should do.
#[derive(Debug, Default, PartialEq, Eq)]
struct RetryAllPlan {
    /// Re-register these on-disk files. No network.
    registrations: Vec<RetryTarget>,
    /// Clear the recorded failure and re-queue these downloads. The records ride
    /// along so they can be restored if the enqueue does not start.
    downloads: Vec<FailedAsset>,
    /// The database read itself failed. Carried so the caller can say so
    /// instead of reporting "no failed tasks" for an unreadable database.
    db_error: Option<String>,
}

/// Decide what "retry all failed" covers: the database's failed assets plus the
/// queue's registration failures that never got a failure record written.
///
/// The second group is the reason this isn't just a query: when the database is
/// what broke, the failure exists only in memory, and a database-only retry
/// would silently skip exactly the assets the user is looking at.
///
/// Scope: the SQL that produced `db_failed` already applies the creator filter,
/// so resident rows are filtered here to match.
fn plan_retry_all(
    db_failed: Result<Vec<FailedAsset>, String>,
    m: &DownloadManager,
    creator_id: Option<&str>,
    resolve: PathResolver<'_>,
) -> Result<RetryAllPlan, String> {
    let mut plan = RetryAllPlan::default();
    let mut planned: std::collections::HashSet<String> = std::collections::HashSet::new();

    // Resident registration failures first: they hold the live path, and they
    // are the ones a database-only query cannot see.
    for id in &m.order {
        let Some(e) = m.entries.get(id) else { continue };
        if e.job.status != "failed" { continue; }
        if let Some(cid) = creator_id {
            if e.job.creator_id != cid { continue; }
        }
        if !e.job.error_kind.as_deref().map(error_kind::needs_registration_retry).unwrap_or(false) {
            continue;
        }
        planned.insert(id.clone());
        plan.registrations.push(RetryTarget { asset_id: id.clone(), dest: Some(e.dest.clone()) });
    }

    match db_failed {
        Err(e) => plan.db_error = Some(e),
        Ok(rows) => {
            for row in rows {
                if !planned.insert(row.id.clone()) { continue; } // dedupe vs the queue
                if error_kind::needs_registration_retry(row.kind.as_deref().unwrap_or("")) {
                    let dest = resolve(&row.local_path);
                    plan.registrations.push(RetryTarget { asset_id: row.id, dest });
                } else {
                    plan.downloads.push(row);
                }
            }
        }
    }

    if plan.registrations.is_empty() && plan.downloads.is_empty() {
        // An unreadable database is not the same answer as "nothing failed".
        if let Some(e) = plan.db_error.clone() {
            return Err(e);
        }
    }
    Ok(plan)
}

/// The database's recorded failures, with the file path and kind a retry needs.
fn read_failed_assets(app: &AppHandle, creator_id: Option<&str>) -> Result<Vec<FailedAsset>, String> {
    let conn = open_db(app)?;
    let (sql, param): (&str, Option<String>) = match creator_id {
        Some(_) => (
            "SELECT a.id, a.local_path, a.download_error_kind, a.download_error
             FROM assets a JOIN posts p ON a.post_id = p.id
             WHERE a.download_error IS NOT NULL AND p.creator_id = ?1",
            creator_id.map(|s| s.to_string()),
        ),
        None => (
            "SELECT id, local_path, download_error_kind, download_error
             FROM assets WHERE download_error IS NOT NULL",
            None,
        ),
    };
    let mut stmt = conn.prepare(sql).map_err(|e| e.to_string())?;
    let map = |r: &rusqlite::Row| Ok(FailedAsset {
        id: r.get(0)?,
        local_path: r.get(1)?,
        kind: r.get(2)?,
        msg: r.get(3)?,
    });
    let rows = if let Some(p) = &param {
        stmt.query_map(rusqlite::params![p], map)
    } else {
        stmt.query_map([], map)
    }
    .map_err(|e| e.to_string())?;
    Ok(rows.filter_map(|r| r.ok()).collect())
}

/// Clear the recorded failure on the assets about to be re-queued, in chunked
/// UPDATEs (one statement per 500 ids, safe under SQLite's 999-variable cap)
/// inside a single transaction, so a 200-failure retry is one fsync rather than
/// 200.
///
/// The result is *propagated*: `start_downloads` only enqueues rows with
/// `download_error IS NULL`, so a clear that failed silently would make the
/// retry enqueue nothing while reporting success.
fn clear_download_errors(conn: &rusqlite::Connection, ids: &[String]) -> Result<usize, String> {
    if ids.is_empty() { return Ok(0); }
    let tx = conn.unchecked_transaction().map_err(|e| format!("begin: {}", e))?;
    let mut cleared = 0usize;
    for chunk in ids.chunks(500) {
        let placeholders: String = (1..=chunk.len())
            .map(|i| format!("?{}", i))
            .collect::<Vec<_>>()
            .join(", ");
        cleared += tx
            .execute(
                &format!(
                    "UPDATE assets SET download_error = NULL, download_error_kind = NULL \
                     WHERE id IN ({})",
                    placeholders,
                ),
                rusqlite::params_from_iter(chunk.iter()),
            )
            .map_err(|e| format!("clear download_error: {}", e))?;
    }
    tx.commit().map_err(|e| format!("commit: {}", e))?;
    Ok(cleared)
}

/// Write the failure records back after a retry could not start.
///
/// `start_downloads` only enqueues rows with `download_error IS NULL`, so the
/// clear has to happen first — which opens a window where an enqueue that
/// returns nothing would leave the asset with no failure history at all, even
/// though the user only asked for a retry. This closes it.
fn restore_download_failures<F>(open: &F, failures: &[FailedAsset]) -> Result<(), String>
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    if failures.is_empty() { return Ok(()); }
    let conn = open()?;
    for f in failures {
        conn.execute(
            "UPDATE assets SET download_error = ?1, download_error_kind = ?2 WHERE id = ?3",
            rusqlite::params![f.msg, f.kind, f.id],
        )
        .map_err(|e| format!("restore download_error for {}: {}", f.id, e))?;
    }
    Ok(())
}

/// A re-queue attempt's result.
#[derive(Debug, Default, PartialEq, Eq)]
struct RequeueResult {
    /// Ids the enqueue actually started.
    started: Vec<String>,
    /// Failures the enqueue left behind. Their records have been written back, so
    /// their reasons are intact — this is what the caller reports.
    not_started: Vec<RetryFailure>,
    /// Set when writing those records back failed. The caller must not claim the
    /// reasons were preserved in that case.
    restore_error: Option<String>,
}

/// Why a re-queue did not start everything, plus the failures that were put back.
#[derive(Debug, PartialEq, Eq)]
struct RequeueFailure {
    message: String,
    /// Failures left behind; their recorded reasons are back in the database.
    not_started: Vec<RetryFailure>,
}

/// Turn a batch of left-behind failures into the report the caller returns, after
/// writing their records back.
///
/// The restore is best effort (the database may be what broke in the first
/// place); when it fails, the note says so instead of pretending the records
/// survived.
fn restore_not_started<F>(open: &F, pending: &[FailedAsset]) -> (Vec<RetryFailure>, Option<String>)
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    let described = pending
        .iter()
        .map(|f| RetryFailure { asset_id: f.id.clone(), reason: f.msg.clone() })
        .collect();
    (described, restore_download_failures(open, pending).err())
}

/// Clear the recorded failures and start the re-queue, restoring the record of
/// *every* failure the enqueue did not start.
///
/// Order is forced by `start_downloads_inner`: it selects `download_error IS
/// NULL`, so the clear must come first. The restore is what keeps a partial (or
/// failed) enqueue from silently erasing the user's failure history: a batch of
/// three where only one starts must leave the other two with exactly the
/// `download_error`/`download_error_kind` they had.
async fn requeue_failed_downloads<F, Fut>(
    open: &F,
    failures: &[FailedAsset],
    start: impl FnOnce() -> Fut,
) -> Result<RequeueResult, RequeueFailure>
where
    F: Fn() -> Result<rusqlite::Connection, String>,
    Fut: std::future::Future<Output = Result<Vec<String>, String>>,
{
    if failures.is_empty() { return Ok(RequeueResult::default()); }
    let all_ids: Vec<String> = failures.iter().map(|f| f.id.clone()).collect();
    let none_back = |message: String| RequeueFailure { message, not_started: Vec::new() };

    let conn = open().map_err(|e| none_back(format!("database unavailable: {}", e)))?;
    let cleared = clear_download_errors(&conn, &all_ids)
        .map_err(|e| none_back(e))?;
    if cleared == 0 {
        // Every record is gone: nothing to enqueue, nothing to put back.
        return Err(none_back("asset record no longer exists".to_string()));
    }

    let started = match start().await {
        Ok(started) => started,
        // The enqueue itself broke: every failure stays failed, with its record.
        Err(e) => {
            let (not_started, restore_note) = restore_not_started(open, failures);
            return Err(RequeueFailure { message: with_restore_note(e, failures.len(), restore_note), not_started });
        }
    };

    let started_set: std::collections::HashSet<&str> = started.iter().map(|s| s.as_str()).collect();
    let pending: Vec<FailedAsset> = failures
        .iter()
        .filter(|f| !started_set.contains(f.id.as_str()))
        .cloned()
        .collect();
    let (not_started, restore_note) = restore_not_started(open, &pending);

    if started.is_empty() {
        return Err(RequeueFailure {
            message: with_restore_note(
                "nothing to re-download: no downloadable source is recorded for these assets".to_string(),
                pending.len(),
                restore_note,
            ),
            not_started,
        });
    }
    // Partial: some started, the rest keep their failure records and ride back in
    // the result so the caller can report both halves.
    Ok(RequeueResult { started, not_started, restore_error: restore_note })
}

/// Append the "records could not be restored" note when the restore failed.
fn with_restore_note(message: String, count: usize, restore_note: Option<String>) -> String {
    match restore_note {
        Some(note) => format!("{} (and {} recorded failure(s) could not be restored: {})", message, count, note),
        None => message,
    }
}

/// Clear a previous failure and re-queue the asset. This targets one row the
/// user explicitly picked, so it clears permanent failures too — it's the escape
/// hatch for a link that went stale and has since been re-synced.
///
/// A job whose file was already saved but never registered is routed to the
/// registration retry instead: re-requesting its signed URL would be pointless
/// work for bytes we already have.
#[tauri::command]
pub async fn retry_download(app: AppHandle, asset_id: String) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    let lock = app.state::<super::ImageMigrationLock>();
    let _guard = lock.shared()?;
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();

    let plan = {
        let resident = {
            let m = mgr_arc.lock().await;
            m.entries.contains_key(&asset_id)
        };
        // The database read happens *outside* the queue lock, and only when the
        // resident row has nothing to say (§81).
        let asset_row = if resident { None } else { Some(read_asset_row(&app, &asset_id)) };
        let resolve = |lp: &str| super::file_ops::asset_full_path(&app, lp).ok();
        let m = mgr_arc.lock().await;
        plan_retry_one(&m, &asset_id, asset_row, &resolve)
    };

    if plan.route == RetryRoute::Registration {
        let dest = plan.dest.ok_or_else(|| "no saved file path recorded".to_string())?;
        return retry_saved_asset_registration(&mgr_arc, &|| open_db(&app), &AppEffects(&app), &asset_id, &dest).await;
    }

    // Normal retry: clear the recorded failure, then re-queue the download. Both
    // steps are checked, and `requeue_failed_downloads` puts the recorded failure
    // back if the enqueue does not start: a retry that never began must not erase
    // the reason it was retrying.
    //
    // Already on its way (queued or downloading): nothing to start, and reporting
    // "no downloadable source" would be wrong.
    let in_flight = {
        let m = mgr_arc.lock().await;
        m.entries
            .get(&asset_id)
            .map(|e| matches!(e.job.status.as_str(), "queued" | "downloading"))
            .unwrap_or(false)
    };
    if in_flight { return Ok(()); }

    let (recorded_kind, recorded_msg) = read_asset_failure(&app, &asset_id);
    let failure = FailedAsset {
        id: asset_id.clone(),
        local_path: String::new(),
        kind: recorded_kind,
        msg: recorded_msg.unwrap_or_else(|| "previous failure".to_string()),
    };
    let ids = vec![asset_id];
    let app_start = app.clone();
    requeue_failed_downloads(
        &|| open_db(&app),
        &[failure],
        || start_downloads_inner(app_start, None, Some(ids), None, None),
    )
    .await
    .map(|_| ())
    .map_err(|e| e.message)
}

/// One registration retry that did not succeed, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RetryFailure {
    pub asset_id: String,
    /// Free-form diagnostic detail. Not UI copy: the page shows its own
    /// localized heading and this as the secondary line.
    pub reason: String,
}

/// What a "retry all failed" run achieved.
///
/// The failures are part of the *success* payload on purpose: a partial run is
/// not a failed command, but the user must still be able to tell it apart from a
/// clean one. That matters most for a failure recorded only in the database —
/// there is no queue row to emit an event for, so this is the only feedback it
/// ever gets.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RetryAllOutcome {
    /// Assets now registered, plus downloads that were re-queued.
    pub recovered: usize,
    /// Registration retries that are still failing.
    pub failed: Vec<RetryFailure>,
}

/// Run every registration retry in a plan, tallying successes and failures.
///
/// Nothing is dropped on the floor here: a target with no usable path counts as
/// a failure with its reason, and a refused or failed attempt keeps the error
/// the retry produced. That tally is what makes "everything failed" reportable
/// instead of silently returning zero.
async fn run_registration_retries<F>(
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    open: &F,
    effects: &dyn CompletionEffects,
    targets: &[RetryTarget],
) -> RetryAllOutcome
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    let mut outcome = RetryAllOutcome::default();
    for target in targets {
        let Some(dest) = &target.dest else {
            outcome.failed.push(RetryFailure {
                asset_id: target.asset_id.clone(),
                reason: "no usable saved file path is recorded for this asset".to_string(),
            });
            continue;
        };
        match retry_saved_asset_registration(mgr_arc, open, effects, &target.asset_id, dest).await {
            Ok(()) => outcome.recovered += 1,
            Err(reason) => outcome.failed.push(RetryFailure { asset_id: target.asset_id.clone(), reason }),
        }
    }
    outcome
}

/// Fold the download leg's result into the run's outcome.
///
/// The download leg failing (or only partly starting) must not erase what the
/// registration leg already recovered, nor the failures still pending: both
/// counts ride back on the error, and the pending failures are added to the
/// outcome rather than dropped.
fn merge_requeue_result(
    outcome: &mut RetryAllOutcome,
    result: Result<RequeueResult, RequeueFailure>,
) -> Result<(), String> {
    match result {
        Ok(r) => {
            outcome.recovered += r.started.len();
            outcome.failed.extend(r.not_started);
            match r.restore_error {
                Some(note) => Err(format!(
                    "{} ({} recovered before the failure, {} still failing)",
                    note, outcome.recovered, outcome.failed.len(),
                )),
                None => Ok(()),
            }
        }
        Err(e) => {
            outcome.failed.extend(e.not_started);
            Err(format!(
                "{} ({} recovered before the failure, {} still failing)",
                e.message, outcome.recovered, outcome.failed.len(),
            ))
        }
    }
}

/// Run one "retry all" pass: registration retries first, then the download leg,
/// folding every outcome into a single answer.
///
/// Split from the command so the mixed cases are testable with a real manager and
/// a real database: the enqueue is injected, and nothing here needs an
/// AppHandle.
async fn run_retry_all<F, Fut>(
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    open: &F,
    effects: &dyn CompletionEffects,
    plan: &RetryAllPlan,
    start: impl FnOnce() -> Fut,
) -> Result<RetryAllOutcome, String>
where
    F: Fn() -> Result<rusqlite::Connection, String>,
    Fut: std::future::Future<Output = Result<Vec<String>, String>>,
{
    let mut outcome = run_registration_retries(mgr_arc, open, effects, &plan.registrations).await;
    if !plan.downloads.is_empty() {
        let result = requeue_failed_downloads(open, &plan.downloads, start).await;
        merge_requeue_result(&mut outcome, result)?;
    }
    retry_all_answer(outcome, plan.db_error.clone())
}

/// The command's answer for a finished "retry all" run.
///
/// `Ok` means the run recovered something, or there was genuinely nothing to do.
/// A run that attempted work and recovered none of it is an error: the user
/// asked for a retry and got nothing back, and a failure that exists only in the
/// database has no queue row to carry the news.
fn retry_all_answer(
    outcome: RetryAllOutcome,
    db_error: Option<String>,
) -> Result<RetryAllOutcome, String> {
    if let Some(e) = db_error {
        // The candidate list itself was incomplete, so the run cannot claim to
        // have covered the failures — say so, even when some attempts worked.
        return Err(if outcome.recovered > 0 {
            format!("{} ({} recovered before the failure)", e, outcome.recovered)
        } else {
            e
        });
    }
    if outcome.recovered == 0 && !outcome.failed.is_empty() {
        return Err(format!(
            "no failed asset was recovered: {} attempt(s) failed, first reason: {}",
            outcome.failed.len(),
            outcome.failed[0].reason,
        ));
    }
    Ok(outcome)
}

/// How many assets carry a recorded failure.
///
/// The Downloads page needs this because the resident queue starts empty: a
/// failure recorded by a previous run has no row in memory, so a UI that gated
/// its "retry all failed" entry on the in-memory list alone would never show the
/// entry — and the structured feedback this fix added would be unreachable for
/// exactly those assets.
#[tauri::command]
pub async fn count_recorded_failures(app: AppHandle, creator_id: Option<String>) -> Result<usize, String> {
    let conn = open_db(&app)?;
    count_recorded_failures_in(&conn, creator_id.as_deref())
}

/// The count itself, split from the command so it is testable against a real
/// database without an AppHandle.
fn count_recorded_failures_in(conn: &rusqlite::Connection, creator_id: Option<&str>) -> Result<usize, String> {
    let (sql, param): (&str, Option<String>) = match creator_id {
        Some(_) => (
            "SELECT count(*) FROM assets a JOIN posts p ON a.post_id = p.id
             WHERE a.download_error IS NOT NULL AND p.creator_id = ?1",
            creator_id.map(|s| s.to_string()),
        ),
        None => ("SELECT count(*) FROM assets WHERE download_error IS NOT NULL", None),
    };
    let count: i64 = if let Some(p) = &param {
        conn.query_row(sql, rusqlite::params![p], |r| r.get(0))
    } else {
        conn.query_row(sql, [], |r| r.get(0))
    }
    .map_err(|e| e.to_string())?;
    Ok(count.max(0) as usize)
}

/// Read one asset's `local_path` and recorded failure kind.
fn read_asset_row(app: &AppHandle, asset_id: &str) -> Result<(String, Option<String>), String> {
    let conn = open_db(app)?;
    conn.query_row(
        "SELECT local_path, download_error_kind FROM assets WHERE id = ?1",
        rusqlite::params![asset_id],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .map_err(|e| e.to_string())
}

/// The recorded failure kind and message for one asset, so a retry that cannot
/// start can write the record back exactly as it was.
fn read_asset_failure(app: &AppHandle, asset_id: &str) -> (Option<String>, Option<String>) {
    let Ok(conn) = open_db(app) else { return (None, None) };
    conn.query_row(
        "SELECT download_error_kind, download_error FROM assets WHERE id = ?1",
        rusqlite::params![asset_id],
        |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .unwrap_or((None, None))
}

/// Clear all recorded failures (optionally for one creator) and re-queue them.
/// Like `retry_download`, this is an explicit user action, so it also revives
/// rows marked permanently failed.
///
/// Covers two sets: the database's failed assets, and registration failures that
/// only exist in the resident queue (their failure record never got written).
/// An unreadable database is reported as such, never as "nothing failed", and a
/// run that recovered nothing is an error rather than an `Ok(0)`.
///
/// Returns `RetryAllOutcome` instead of the bare count it used to return, so a
/// partial run can be told apart from a clean one. The only caller
/// (DownloadsView) treats the payload as data it renders; it never depended on
/// the number.
#[tauri::command]
pub async fn retry_all_failed(app: AppHandle, creator_id: Option<String>) -> Result<RetryAllOutcome, String> {
    let _permit = super::library::mutate(&app)?;
    let lock = app.state::<super::ImageMigrationLock>();
    let _guard = lock.shared()?;
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let db_failed = read_failed_assets(&app, creator_id.as_deref());
    let plan = {
        let m = mgr_arc.lock().await;
        let resolve = |lp: &str| super::file_ops::asset_full_path(&app, lp).ok();
        plan_retry_all(db_failed, &m, creator_id.as_deref(), &resolve)?
    };

    let app_start = app.clone();
    let ids: Vec<String> = plan.downloads.iter().map(|f| f.id.clone()).collect();
    run_retry_all(
        &mgr_arc,
        &|| open_db(&app),
        &AppEffects(&app),
        &plan,
        move || start_downloads_inner(app_start, None, Some(ids), None, None),
    )
    .await
}

/// Cancel every job that isn't finished (the header's "Cancel all"): queued and
/// failed rows are dropped; an in-flight download is flagged so its worker
/// discards the result instead of requeuing. Completed rows are left for history.
#[tauri::command]
pub async fn cancel_all_downloads(app: AppHandle) {
    let Ok(_permit) = super::library::mutate(&app) else { return };
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let mut m = mgr_arc.lock().await;
    // Flag the in-flight ones first; they can only be dropped by their own
    // worker, once it notices the flag and discards its result.
    for id in m.order.clone() {
        if let Some(e) = m.entries.get_mut(&id) {
            if e.job.status == "downloading" { e.job.status = "cancelled".into(); }
        }
    }
    // Everything else that isn't finished goes now. Collect first, then remove
    // in one pass — the old shape called `order.retain()` once per removal,
    // rescanning the whole queue each time while holding the manager lock.
    let doomed: Vec<String> = m.order.iter()
        .filter(|id| !matches!(
            m.entries.get(*id).map(|e| e.job.status.as_str()),
            Some("done") | Some("cancelled"),
        ))
        .cloned()
        .collect();
    // Discard half-written files rather than leaving them in the images folder.
    for id in &doomed {
        if let Some(e) = m.entries.get(id) { remove_partial(&e.dest); }
    }
    remove_jobs(&app, &mut m, &doomed);
}

/// Drop the finished-job rows from the in-memory list (files are untouched).
#[tauri::command]
pub async fn clear_completed_downloads(app: AppHandle) {
    let Ok(_permit) = super::library::mutate(&app) else { return };
    let mgr_arc = app.state::<DownloadManagerState>().0.clone();
    let mut m = mgr_arc.lock().await;
    let done: Vec<String> = m.order.iter()
        .filter(|id| m.entries.get(*id).map(|e| e.job.status == "done").unwrap_or(false))
        .cloned().collect();
    remove_jobs(&app, &mut m, &done);
}

// ---------------------------------------------------------------------------
// Worker pool
// ---------------------------------------------------------------------------

/// Start the supervisor loop if it isn't already running. Called while holding the lock.
fn ensure_supervisor(app: &AppHandle, mgr_arc: &Arc<Mutex<DownloadManager>>, m: &mut DownloadManager) {
    if m.supervisor_running || m.paused || !m.has_queued() {
        return;
    }
    m.supervisor_running = true;
    let app = app.clone();
    let mgr_arc = mgr_arc.clone();
    tauri::async_runtime::spawn(async move { supervisor(app, mgr_arc).await; });
}

/// Keeps up to `concurrency` downloads in flight, draining the queue. Exits when the
/// queue is empty (and nothing active) or the manager is paused.
async fn supervisor(app: AppHandle, mgr_arc: Arc<Mutex<DownloadManager>>) {
    loop {
        let mut launch: Vec<String> = Vec::new();
        {
            let mut m = mgr_arc.lock().await;
            let (concurrency, ..) = read_download_settings(&app);
            if !m.paused {
                let slots = concurrency.saturating_sub(m.active);
                let queued: Vec<String> = m.order.iter()
                    .filter(|id| m.entries.get(*id).map(|e| e.job.status == "queued").unwrap_or(false))
                    .take(slots)
                    .cloned()
                    .collect();
                for id in &queued {
                    if let Some(e) = m.entries.get_mut(id) {
                        e.job.status = "downloading".into();
                        // Don't reset bytes_done: a resumed job already has
                        // e.resume_from bytes on disk, and zeroing here would
                        // make the bar jump back to empty before the first
                        // progress event corrected it.
                        e.job.bytes_done = e.resume_from;
                        emit_job(&app, &e.job);
                    }
                    m.active += 1;
                }
                launch = queued;
            }
            // Nothing to do and nothing running → stop the supervisor.
            if launch.is_empty() && m.active == 0 {
                m.supervisor_running = false;
                return;
            }
        }
        for asset_id in launch {
            let app = app.clone();
            let mgr_arc = mgr_arc.clone();
            tauri::async_runtime::spawn(async move { run_download(app, mgr_arc, asset_id).await; });
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// How a single download attempt ended.
///
/// The distinction that matters is `LocalError` vs `Gone`: both stop the retry
/// loop for this run, but only `Gone` means the *URL* is dead, and only that
/// gets persisted as a permanent failure. A disk-full or rename error says
/// nothing about the link, so it stays retryable on the next explicit download.
enum DlOutcome {
    Ok(u64),
    /// Worth another attempt right away (network blip, 5xx, stream cut short).
    Transient(String),
    /// Something on our side failed (temp file, write, rename). Don't spin on it
    /// now, but the source URL is presumably still good.
    LocalError(String),
    /// The server says this URL will never serve again — 401/403/404/410, i.e.
    /// an expired signed CDN link or a deleted file.
    Gone(String),
    /// The user paused the queue mid-stream. The `.part` file is kept with this
    /// many bytes in it so resuming continues rather than restarting.
    Paused(u64),
}

/// Best-effort Patreon session cookies from the app's webview cookie store (shared
/// with the authenticated login/scraper webviews). Auth-gated attachment/video
/// URLs 403 without the session; signed image CDN links don't need it.
pub(crate) fn patreon_cookie_header(app: &AppHandle) -> Option<String> {
    use tauri::Manager;
    let url = tauri::Url::parse("https://www.patreon.com/").ok()?;
    let wv = app.webview_windows().into_values().next()?;
    let cookies = wv.cookies_for_url(url).ok()?;
    let header = cookies.iter()
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ");
    (!header.is_empty()).then_some(header)
}

/// How long a cookie-store read is trusted (P2-2).
const COOKIE_TTL: Duration = Duration::from_secs(60);

/// `patreon_cookie_header` memoised on the manager, so one queue run costs one
/// webview round trip instead of one per file.
///
/// Staleness: a re-login inside the TTL can serve the previous session's cookies.
/// The affected request 403s, which the downloader already treats as Transient
/// and retries — by then the entry has usually expired, so the failure is a short
/// delay rather than a wrong result.
///
/// The read happens *outside* the lock: `patreon_cookie_header` blocks on the
/// webview thread, and holding the manager mutex across it would stall the
/// supervisor and every worker. Two concurrent misses may both read and the
/// second write wins — same harmless race as `get_or_build_client`.
async fn cached_patreon_cookie(app: &AppHandle, mgr_arc: &Arc<Mutex<DownloadManager>>) -> Option<String> {
    {
        let m = mgr_arc.lock().await;
        if let Some((ref cached, at)) = m.cached_cookie {
            if at.elapsed() < COOKIE_TTL {
                return cached.clone();
            }
        }
    }
    let fresh = patreon_cookie_header(app);
    {
        let mut m = mgr_arc.lock().await;
        m.cached_cookie = Some((fresh.clone(), Instant::now()));
    }
    fresh
}

fn is_patreon_url(u: &str) -> bool {
    tauri::Url::parse(u).ok()
        .and_then(|p| p.host_str().map(|h| {
            h == "patreon.com" || h.ends_with(".patreon.com")
                || h == "patreonusercontent.com" || h.ends_with(".patreonusercontent.com")
        }))
        .unwrap_or(false)
}

/// Get a cached reqwest::Client, rebuilding only when proxy settings or
/// timeout change. Avoids the per-download cost of native-tls stack
/// initialization + `scutil` system-proxy resolution (a forked subprocess on
/// macOS). Two concurrent cache misses can both build — harmless, the second
/// just overwrites the cache.
async fn get_or_build_client(app: &AppHandle, mgr_arc: &Arc<Mutex<DownloadManager>>) -> reqwest::Client {
    // Read current proxy + timeout settings (cheap: just a RwLock read, no IO).
    let (proxy_mode, proxy_url, timeout_secs) = {
        let state = app.state::<super::settings::AppSettingsState>();
        let s = state.0.read().unwrap_or_else(|e| e.into_inner());
        (s.proxy_mode.clone(), s.proxy_url.clone(), s.download_timeout_secs)
    };
    // Fast path: cache hit.
    {
        let m = mgr_arc.lock().await;
        if let Some(ref c) = m.cached_client {
            if c.proxy_mode == proxy_mode && c.proxy_url == proxy_url && c.timeout_secs == timeout_secs {
                return c.client.clone();
            }
        }
    }
    // Cache miss: build (expensive — scutil + TLS init), then cache.
    let new_client = build_http_client(app);
    {
        let mut m = mgr_arc.lock().await;
        m.cached_client = Some(CachedClient {
            client: new_client.clone(),
            proxy_mode,
            proxy_url,
            timeout_secs,
        });
    }
    new_client
}

async fn run_download(app: AppHandle, mgr_arc: Arc<Mutex<DownloadManager>>, asset_id: String) {
    let (source_url, dest, resume_from) = {
        let m = mgr_arc.lock().await;
        match m.entries.get(&asset_id) {
            Some(e) => (e.source_url.clone(), e.dest.clone(), e.resume_from),
            None => { return; }
        }
    };

    let client = get_or_build_client(&app, &mgr_arc).await;
    // Attach the session cookie only for patreon.com hosts (auth-gated attachments
    // /videos). reqwest drops it on the cross-host redirect to the signed CDN.
    let cookie = if is_patreon_url(&source_url) { cached_patreon_cookie(&app, &mgr_arc).await } else { None };
    let outcome = download_streaming(&app, &mgr_arc, &asset_id, &client, &source_url, &dest, cookie.as_deref(), resume_from).await;

    // Per-request pacing to avoid CDN rate-limiting (kept per worker).
    let (_, retries, delay_enabled, delay_ms, jitter_enabled, jitter_ms) = read_download_settings(&app);
    if delay_enabled {
        let jitter = if jitter_enabled { fastrand::u32(0..jitter_ms.max(1)) } else { 0 };
        tokio::time::sleep(Duration::from_millis((delay_ms + jitter) as u64)).await;
    }

    // A saved file goes through its own completion path: register the asset,
    // then decide the row from the registration result. Skipping that write
    // would leave a file on disk that reads as never-downloaded, making it
    // invisible in the media wall and favourites.
    if let DlOutcome::Ok(size) = &outcome {
        finish_saved_asset(&mgr_arc, &|| open_db(&app), &AppEffects(&app), &asset_id, &dest, *size).await;
        return;
    }

    settle_failed_attempt(&app, &mgr_arc, &asset_id, &dest, outcome, retries).await;
}

/// Tail shared by every attempt that did not save a file: release the worker
/// slot, honour a cancel that landed mid-flight, then park, re-queue or fail the
/// row.
async fn settle_failed_attempt(
    app: &AppHandle,
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    asset_id: &str,
    dest: &std::path::Path,
    outcome: DlOutcome,
    retries: u32,
) {
    // Keep the worker counted as active until the write returns, but do
    // not serialize queue actions behind a busy SQLite connection.
    let terminal = match &outcome {
        DlOutcome::Gone(message) => Some((message.clone(), error_kind::PERMANENT)),
        DlOutcome::LocalError(message) => Some((message.clone(), error_kind::TRANSIENT)),
        DlOutcome::Transient(message) => {
            let m = mgr_arc.lock().await;
            m.entries.get(asset_id).filter(|e| e.attempts >= retries)
                .map(|_| (message.clone(), error_kind::TRANSIENT))
        }
        _ => None,
    };
    if let Some((message, kind)) = terminal {
        let handle = app.clone();
        let id = asset_id.to_owned();
        let file = dest.to_owned();
        let cancelled = mgr_arc.lock().await.entries.get(asset_id)
            .is_none_or(|e| e.job.status == "cancelled");
        let _ = tauri::async_runtime::spawn_blocking(move || {
            remove_partial(&file);
            if !cancelled {
                if let Ok(conn) = open_db(&handle) {
                    let _ = conn.execute(
                        "UPDATE assets SET download_error=?1, download_error_kind=?2 WHERE id=?3 AND downloaded_at IS NULL",
                        rusqlite::params![message, kind, id],
                    );
                }
            }
        }).await;
    }
    let mut m = mgr_arc.lock().await;
    m.active = m.active.saturating_sub(1);
    // If the user cancelled this job mid-flight, drop it and its partial bytes.
    if m.entries.get(asset_id).map(|e| e.job.status == "cancelled").unwrap_or(true) {
        remove_partial(dest);
        remove_job(app, &mut m, asset_id);
        return;
    }
    match outcome {
        // Settled by `finish_saved_asset`, which returns before this point. If a
        // future refactor ever routes a saved file here, parking the row as a
        // visible failure beats both a panic inside a worker task and a row
        // stuck as "downloading" forever. In-memory only: the queue lock is held.
        DlOutcome::Ok(size) => {
            // No assertion here on purpose: debug builds (cargo test, tauri dev)
            // enable debug-assertions, so `debug_assert!(false, …)` would panic
            // inside a worker task — exactly what this branch exists to avoid.
            eprintln!("WARN: completed download ({} bytes) reached the failure tail for {}", size, asset_id);
            if let Some(job) = mark_job_failed(
                &mut m, asset_id, "internal: completion path not applied", error_kind::TRANSIENT,
            ) {
                emit_job(app, &job);
            }
        }
        // Paused mid-stream. Hold the job and the bytes it already has so
        // resuming picks up where it stopped.
        DlOutcome::Paused(bytes) => {
            let status = if m.paused { "paused" } else { "queued" };
            if let Some(e) = m.entries.get_mut(asset_id) {
                e.resume_from = bytes;
                e.job.status = status.into();
                e.job.bytes_done = bytes;
                e.job.error = None;
                e.job.error_kind = None;
                emit_job(app, &e.job);
            }
        }
        DlOutcome::Transient(msg) => {
            let mut requeued = false;
            if let Some(e) = m.entries.get_mut(asset_id) {
                if e.attempts < retries {
                    e.attempts += 1;
                    // The bytes already written are valid, so the retry resumes
                    // rather than re-fetching from zero.
                    e.resume_from = std::fs::metadata(part_path(dest)).map(|md| md.len()).unwrap_or(0);
                    e.job.status = "queued".into();
                    e.job.error = None;
                    e.job.error_kind = None;
                    emit_job(app, &e.job);
                    requeued = true;
                }
            }
            if !requeued {
                fail_job(app, &mut m, asset_id, msg, error_kind::TRANSIENT);
            }
        }
        // Our side broke, not the link — record it but keep it retryable. The
        // partial file goes, since a write/flush failure means we can't vouch
        // for what actually landed.
        DlOutcome::LocalError(msg) => {
            fail_job(app, &mut m, asset_id, msg, error_kind::TRANSIENT);
        }
        // The URL itself is dead; don't auto-retry it ever again. Its partial
        // bytes are useless too — a re-synced URL is a different signed link and
        // resuming onto it could splice two different responses together.
        DlOutcome::Gone(msg) => {
            fail_job(app, &mut m, asset_id, msg, error_kind::PERMANENT);
        }
    }
}

/// Record a terminal failure. `kind` is "permanent" when retrying can't help
/// (expired/forbidden/deleted URL) and "transient" otherwise — start_downloads
/// uses it to decide which failures are worth re-queueing.
fn fail_job(app: &AppHandle, m: &mut DownloadManager, asset_id: &str, msg: String, kind: &str) {
    if let Some(job) = mark_job_failed(m, asset_id, &msg, kind) {
        emit_job(app, &job);
    }
}

// ---------------------------------------------------------------------------
// Completion registration
// ---------------------------------------------------------------------------

/// Stable failure categories, persisted in `assets.download_error_kind` and
/// shipped to the frontend as `DownloadJob.error_kind`. The UI picks its copy
/// from these values, never from the message text — messages are diagnostics
/// and are free to change.
pub mod error_kind {
    /// A network/stream failure that may well succeed on the next attempt.
    pub const TRANSIENT: &str = "transient";
    /// The URL itself is dead (expired signed CDN link, deleted file): the same
    /// request will fail identically, so only a re-sync can mint a fresh URL.
    pub const PERMANENT: &str = "permanent";
    /// The bytes were saved, but the library registration write did not land —
    /// the database could not be opened, or the UPDATE was rejected.
    pub const REGISTRATION_FAILED: &str = "registration_failed";
    /// The bytes were saved, but there is no asset row left to register them
    /// against (deleted, or not re-created yet by a sync).
    pub const REGISTRATION_MISSING: &str = "registration_missing";
    /// A registration retry found the saved file gone or unreadable. Only a
    /// fresh download can recover this one.
    pub const FILE_MISSING: &str = "file_missing";

    /// True for kinds whose bytes were already saved: those retries re-register
    /// the file on disk instead of requesting a new signed URL. `FILE_MISSING`
    /// is deliberately excluded — a missing file needs the download path back.
    pub fn needs_registration_retry(kind: &str) -> bool {
        matches!(kind, REGISTRATION_FAILED | REGISTRATION_MISSING)
    }
}

/// Why registering a saved file as downloaded failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegisterError {
    /// The database could not be opened, or the UPDATE was rejected.
    Write(String),
    /// The UPDATE ran but matched no asset row.
    MissingRecord,
}

impl RegisterError {
    /// The stable kind the frontend switches on.
    fn kind(&self) -> &'static str {
        match self {
            RegisterError::Write(_) => error_kind::REGISTRATION_FAILED,
            RegisterError::MissingRecord => error_kind::REGISTRATION_MISSING,
        }
    }

    /// Free-form detail stored on the row and shown as secondary text. Not UI
    /// copy: the primary wording is chosen by `kind` on the frontend.
    fn detail(&self) -> String {
        match self {
            RegisterError::Write(e) => format!("registration failed: {}", e),
            RegisterError::MissingRecord => "asset record no longer exists".to_string(),
        }
    }
}

/// Mark one asset as downloaded: completion time, actual size, and clearing any
/// recorded failure.
///
/// Returns an explicit result because "the bytes are on disk" and "the library
/// knows about them" are two different facts. A caller that conflates them
/// publishes a `done` row for an asset the media wall cannot see — every
/// downloaded-media query in src/lib/db.ts filters on `downloaded_at IS NOT
/// NULL`.
///
/// `open` is the connection provider: production passes `open_db`, tests pass a
/// real migrated database or a scripted failure, so the "database unavailable"
/// and "the write was rejected" paths run this same production code instead of a
/// stand-in.
///
/// The UPDATE must affect exactly one row. Zero rows is a failure, never a
/// success: it means the asset record is gone, and inventing one would put a
/// phantom entry in the library.
fn register_saved_asset<F>(open: &F, asset_id: &str, size: u64, now: &str) -> Result<(), RegisterError>
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    let conn = open().map_err(RegisterError::Write)?;
    let affected = conn
        .execute(
            "UPDATE assets SET downloaded_at = ?1, byte_size = ?2,
                               download_error = NULL, download_error_kind = NULL
             WHERE id = ?3",
            rusqlite::params![now, size as i64, asset_id],
        )
        .map_err(|e| RegisterError::Write(e.to_string()))?;
    if affected == 1 {
        Ok(())
    } else {
        Err(RegisterError::MissingRecord)
    }
}

/// Persist a failure reason on the asset row, best effort.
///
/// The user-visible failure is the queue row plus its emitted event; this only
/// keeps the reason across restarts, so it must never be a precondition for
/// showing the failure (a database that can't take the completion write usually
/// can't take this one either). A missing asset row makes it a no-op.
fn record_download_failure<F>(open: &F, asset_id: &str, kind: &str, detail: &str)
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    if let Ok(conn) = open() {
        let _ = conn.execute(
            "UPDATE assets SET download_error = ?1, download_error_kind = ?2 WHERE id = ?3",
            rusqlite::params![detail, kind, asset_id],
        );
    }
}

/// The side effects the completion and registration-retry paths perform that
/// need an `AppHandle`: queue events out to the webview, and thumbnails onto the
/// blocking pool.
///
/// A trait rather than an `AppHandle` argument so a unit test can drive the real
/// completion path — real database, real queue, real decision — and assert on
/// the events the user would see, without a Tauri app. `Send + Sync` because the
/// worker and command futures that hold it must be.
trait CompletionEffects: Send + Sync {
    fn emit_job(&self, job: &DownloadJob);
    fn emit_removed(&self, asset_id: &str);
    fn emit_removed_batch(&self, ids: &[String]) {
        for id in ids { self.emit_removed(id); }
    }
    fn schedule_thumbnail(&self, dest: &std::path::Path);
}

/// Production effects: the only implementation that talks to a webview.
struct AppEffects<'a>(&'a AppHandle);

impl CompletionEffects for AppEffects<'_> {
    fn emit_job(&self, job: &DownloadJob) { emit_job(self.0, job); }
    fn emit_removed(&self, asset_id: &str) { let _ = self.0.emit("download-job-removed", asset_id); }
    fn emit_removed_batch(&self, ids: &[String]) {
        for batch in ids.chunks(512) { let _ = self.0.emit("download-jobs-removed", batch); }
    }
    fn schedule_thumbnail(&self, dest: &std::path::Path) { schedule_thumbnail(self.0, dest); }
}

/// What a saved file's completion path recorded in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinishOutcome {
    /// Registered: the bytes are on disk and the library knows about them.
    Done,
    /// The bytes are on disk, but the registration failed. The row carries the
    /// failure `error_kind` instead of a completion mark.
    RegistrationFailed,
    /// The user cancelled or removed the job while it was finishing. The row is
    /// gone; the saved file is kept.
    Cancelled,
}

/// Reflect a successful registration in the queue row. Returns the updated job
/// for the caller to emit; `None` if the job is no longer resident.
fn mark_job_done(m: &mut DownloadManager, asset_id: &str, size: u64) -> Option<DownloadJob> {
    let e = m.entries.get_mut(asset_id)?;
    e.resume_from = 0;
    e.job.status = "done".into();
    e.job.bytes_done = size;
    e.job.bytes_total = Some(size);
    e.job.error = None;
    e.job.error_kind = None;
    Some(e.job.clone())
}

/// Reflect a failed attempt in the queue row. Returns the updated job for the
/// caller to emit; `None` if the job is no longer resident.
fn mark_job_failed(m: &mut DownloadManager, asset_id: &str, msg: &str, kind: &str) -> Option<DownloadJob> {
    let e = m.entries.get_mut(asset_id)?;
    e.job.status = "failed".into();
    e.job.error = Some(msg.to_string());
    e.job.error_kind = Some(kind.to_string());
    Some(e.job.clone())
}

/// Apply a *retry* verdict to a row, but only while the row is still the failed
/// one the verdict belongs to.
///
/// The per-asset claim serializes retries, but a row can still move on
/// underneath one: an explicit whole-creator download clears a non-permanent
/// failure and re-queues the asset, and that download's worker can land the
/// registration while the retry is finishing. A stale "still failing" verdict
/// must not drag an already-finished row back to failed — the row state is what
/// the user sees, and it must reflect the newest attempt, not the oldest.
fn mark_job_failed_if_still_failing(
    m: &mut DownloadManager,
    asset_id: &str,
    msg: &str,
    kind: &str,
) -> Option<DownloadJob> {
    match m.entries.get(asset_id).map(|e| e.job.status.as_str()) {
        Some("failed") => mark_job_failed(m, asset_id, msg, kind),
        // queued/downloading/done: a newer attempt owns this row now. No row at
        // all is also nothing to update.
        _ => None,
    }
}

/// Bulk-drop ids from the queue, emitting one removal event each. The effects
/// form of `remove_jobs`, for the completion path (which has no AppHandle).
fn drop_jobs(m: &mut DownloadManager, ids: &[String], effects: &dyn CompletionEffects) {
    if ids.is_empty() { return; }
    let doomed: std::collections::HashSet<&str> = ids.iter().map(|s| s.as_str()).collect();
    m.order.retain(|id| !doomed.contains(id.as_str()));
    for id in ids {
        m.entries.remove(id);
    }
    effects.emit_removed_batch(ids);
}

/// Complete a saved file: register the asset in the library, then decide what
/// the queue row says.
///
/// This is the single production completion path — the worker calls it, and the
/// registration retries share `register_saved_asset` — so the rule "no `done`
/// without a registration" is enforced in one place.
///
/// Ordering is deliberate: the registration runs *before* the queue lock is
/// taken, because a WAL fsync or a busy-timeout wait must not stall the
/// supervisor and every other worker; and it runs before the cancelled/removed
/// check, because a cancel that lands during the last chunk must not cost an
/// already-saved file its library row.
async fn finish_saved_asset<F>(
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    open: &F,
    effects: &dyn CompletionEffects,
    asset_id: &str,
    dest: &std::path::Path,
    size: u64,
) -> FinishOutcome
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    let now = chrono::Utc::now().to_rfc3339();
    // The database work runs *before* the queue lock is taken: a WAL fsync or a
    // busy_timeout wait must not stall the supervisor and every other worker.
    let registered = register_saved_asset(open, asset_id, size, &now);
    if let Err(err) = &registered {
        // Best effort: the visible failure is the row and its event below, never
        // this write.
        record_download_failure(open, asset_id, err.kind(), &err.detail());
    }

    let mut m = mgr_arc.lock().await;
    // Release the worker slot on every path, or a run of registration failures
    // would leave the supervisor with no free slots and stall the queue.
    m.active = m.active.saturating_sub(1);

    // Registration ran before this check on purpose: the bytes are already on
    // disk under their final name, so a cancel that lands during the last chunk
    // must not cost the file its library row — skipping the write would leave a
    // file that reads as never-downloaded, invisible in the media wall and
    // favourites. The row itself still goes, as it always has.
    if m.entries.get(asset_id).map(|e| e.job.status == "cancelled").unwrap_or(true) {
        remove_partial(dest);
        drop_jobs(&mut m, &[asset_id.to_string()], effects);
        return FinishOutcome::Cancelled;
    }

    match registered {
        Ok(()) => {
            if let Some(job) = mark_job_done(&mut m, asset_id, size) {
                effects.emit_job(&job);
            }
            // 主动生成缩略图：文件已落盘且登记成功，现在生成缩略图。
            // 失败非致命——懒加载 ensure_thumbnail 会在下次 MediaView 加载时重试。
            // 只在登记成功后安排：否则会出现“有缩略图但媒体墙查不到”的资产。
            effects.schedule_thumbnail(dest);
            // Bound the resident history. The frontend's Completed list only ever
            // shows this window, and an unbounded done set grew every snapshot
            // (and every launch seed) with the size of the session's batches.
            // Evicted ids go out as `download-job-removed`, so an open Downloads
            // page drops the rows instead of keeping ghosts.
            let excess = excess_done_jobs(&m.order, &m.entries, MAX_DONE_JOBS);
            drop_jobs(&mut m, &excess, effects);
            FinishOutcome::Done
        }
        Err(err) => {
            // The file stays: the bytes are good, only the library record is
            // missing. No thumbnail — a picture for an asset the media wall
            // cannot list is a worse lie than no picture.
            if let Some(job) = mark_job_failed(&mut m, asset_id, &err.detail(), err.kind()) {
                effects.emit_job(&job);
            }
            FinishOutcome::RegistrationFailed
        }
    }
}

/// Generate a thumbnail for a freshly registered image, on the blocking pool.
///
/// Failure is not fatal: the lazy `ensure_thumbnail` path retries the next time
/// the media view loads the asset. Only ever called *after* a successful
/// registration — a thumbnail for an asset the media wall cannot list would show
/// a picture the library doesn't know it has.
fn schedule_thumbnail(app: &AppHandle, dest: &std::path::Path) {
    let Ok(root) = super::file_ops::images_dir(app) else { return };
    let Ok(rel) = dest.strip_prefix(root) else { return };
    let local_path = format!("images/{}", rel.to_string_lossy());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Share the same deduplication and four decode permits as lazy loads.
        let _ = super::thumbnails::ensure_thumbnail(app, local_path).await;
    });
}

/// Retry the library registration for a job whose bytes are already on disk,
/// with the per-asset claim held for the whole attempt.
///
/// The claim is the concurrency guard: claim (under the queue lock) → file and
/// database work (outside it) → apply the verdict → release. A second retry for
/// the same asset is refused rather than run, so the two can't race and leave
/// whichever verdict landed last as the row's state.
async fn retry_saved_asset_registration<F>(
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    open: &F,
    effects: &dyn CompletionEffects,
    asset_id: &str,
    dest: &std::path::Path,
) -> Result<(), String>
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    let claimed = {
        let mut m = mgr_arc.lock().await;
        m.claim_registration(asset_id)
    };
    if !claimed {
        return Err(format!(
            "a registration retry for this asset is already running: {}",
            asset_id,
        ));
    }
    // One release point after the work, not one per early return: the file and
    // database work all happens in `retry_saved_asset_registration_work`.
    let result = retry_saved_asset_registration_work(mgr_arc, open, effects, asset_id, dest).await;
    {
        let mut m = mgr_arc.lock().await;
        m.release_registration(asset_id);
    }
    result
}

/// The body of a registration retry: re-check the saved file, then re-run the
/// same registration the worker's completion path uses.
///
/// This is the recovery the contract promises for a registration failure: the
/// file is *not* re-requested — `source_url` isn't even in scope here, so no
/// signed CDN link is fetched and no byte is written. It shares
/// `register_saved_asset` with the worker's completion path, so both follow the
/// same "exactly one row" rule.
async fn retry_saved_asset_registration_work<F>(
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    open: &F,
    effects: &dyn CompletionEffects,
    asset_id: &str,
    dest: &std::path::Path,
) -> Result<(), String>
where
    F: Fn() -> Result<rusqlite::Connection, String>,
{
    // Re-read the size from disk: whatever the row recorded is not evidence the
    // bytes are still there, and the completion mark must describe what is
    // actually on disk. `File::open` also catches the unreadable case, not just
    // the absent one.
    let size = match std::fs::File::open(dest).and_then(|f| f.metadata()) {
        Ok(md) if md.is_file() => md.len(),
        Ok(_) => {
            let detail = "saved path is not a file".to_string();
            record_download_failure(open, asset_id, error_kind::FILE_MISSING, &detail);
            let failed = { let mut m = mgr_arc.lock().await; mark_job_failed_if_still_failing(&mut m, asset_id, &detail, error_kind::FILE_MISSING) };
            if let Some(job) = failed { effects.emit_job(&job); }
            return Err(detail);
        }
        Err(e) => {
            // Don't register it, and don't drop the row: the failure stays
            // visible with its reason so the user can re-download instead.
            let detail = format!("saved file is missing or unreadable: {}", e);
            record_download_failure(open, asset_id, error_kind::FILE_MISSING, &detail);
            let failed = { let mut m = mgr_arc.lock().await; mark_job_failed_if_still_failing(&mut m, asset_id, &detail, error_kind::FILE_MISSING) };
            if let Some(job) = failed { effects.emit_job(&job); }
            return Err(detail);
        }
    };

    let now = chrono::Utc::now().to_rfc3339();
    match register_saved_asset(open, asset_id, size, &now) {
        Ok(()) => {
            let done = { let mut m = mgr_arc.lock().await; mark_job_done(&mut m, asset_id, size) };
            if let Some(job) = done { effects.emit_job(&job); }
            effects.schedule_thumbnail(dest);
            Ok(())
        }
        Err(err) => {
            record_download_failure(open, asset_id, err.kind(), &err.detail());
            let failed = { let mut m = mgr_arc.lock().await; mark_job_failed_if_still_failing(&mut m, asset_id, &err.detail(), err.kind()) };
            if let Some(job) = failed { effects.emit_job(&job); }
            Err(err.detail())
        }
    }
}

/// Streams the response body to a `.part` file (bounded memory), emitting
/// throttled byte progress, then atomically renames into place.
///
/// `resume_from` > 0 asks the server to continue an interrupted transfer with a
/// Range request. The caller only sets it when the partial bytes are known to
/// belong to this same URL within this run.
async fn download_streaming(
    app: &AppHandle,
    mgr_arc: &Arc<Mutex<DownloadManager>>,
    asset_id: &str,
    client: &reqwest::Client,
    source_url: &str,
    dest: &std::path::Path,
    cookie: Option<&str>,
    resume_from: u64,
) -> DlOutcome {
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    // Already on disk (e.g. pre-migration): count it as done.
    if dest.exists() {
        let size = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
        return DlOutcome::Ok(size);
    }

    let tmp = part_path(dest);
    if tmp.is_symlink() {
        return DlOutcome::LocalError("Invalid partial download path".into());
    }
    // Never trust `resume_from` past what's actually on disk: the file may have
    // been truncated or removed since it was recorded.
    let on_disk = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
    let mut offset = resume_from.min(on_disk);

    let mut req = client.get(source_url);
    if let Some(ck) = cookie {
        req = req.header(reqwest::header::COOKIE, ck);
    }
    if offset > 0 {
        req = req.header(reqwest::header::RANGE, format!("bytes={}-", offset));
    }
    let mut resp = match req.send().await {
        Ok(r) => r,
        Err(e) => return DlOutcome::Transient(format!("request failed: {}", e)),
    };
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        let msg = format!("HTTP {}", code);
        // A rejected Range (416) just means our offset is stale — the next
        // attempt starts clean rather than treating it as a dead link.
        if code == 416 {
            let _ = std::fs::remove_file(&tmp);
            return DlOutcome::Transient("stale resume offset".into());
        }
        // Expired/forbidden/gone links won't recover on retry.
        return if matches!(code, 401 | 403 | 404 | 410) { DlOutcome::Gone(msg) } else { DlOutcome::Transient(msg) };
    }

    // 206 means the server honoured the Range and is sending the remainder.
    // Anything else (a plain 200) means it ignored it and is resending the whole
    // body, so the existing bytes have to go or the file would end up with a
    // duplicated prefix.
    let resuming = offset > 0 && status.as_u16() == 206;
    if offset > 0 && !resuming {
        offset = 0;
    }

    // With 206, Content-Length covers only what's still to come.
    let total = resp.content_length().map(|len| len + offset);
    if let Some(e) = mgr_arc.lock().await.entries.get_mut(asset_id) {
        e.job.bytes_total = total;
    }

    let file_result = if resuming {
        tokio::fs::OpenOptions::new().append(true).open(&tmp).await
    } else {
        tokio::fs::File::create(&tmp).await
    };
    let mut file = match file_result {
        Ok(f) => f,
        Err(e) => return DlOutcome::LocalError(format!("create temp: {}", e)),
    };
    let mut downloaded: u64 = offset;
    let mut last_emit = Instant::now();

    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if let Err(e) = file.write_all(&chunk).await {
                    let _ = std::fs::remove_file(&tmp);
                    return DlOutcome::LocalError(format!("write: {}", e));
                }
                downloaded += chunk.len() as u64;
                if last_emit.elapsed() >= Duration::from_millis(150) {
                    last_emit = Instant::now();
                    let mut m = mgr_arc.lock().await;
                    // Cancelled mid-stream → stop and bin the partial bytes.
                    if m.entries.get(asset_id).map(|e| e.job.status == "cancelled").unwrap_or(true) {
                        drop(file);
                        let _ = std::fs::remove_file(&tmp);
                        return DlOutcome::LocalError("cancelled".into());
                    }
                    // Paused → stop but KEEP the partial bytes, so resuming
                    // continues from here instead of re-fetching from zero.
                    // Without this check the flag only stopped the supervisor
                    // from starting new jobs, and whatever was already in flight
                    // ran to completion.
                    if m.paused {

                        if let Some(e) = m.entries.get_mut(asset_id) {
                            e.job.bytes_done = downloaded;
                        }
                        drop(m);
                        if let Err(e) = file.flush().await { return DlOutcome::LocalError(format!("flush: {e}")); }
                        return DlOutcome::Paused(downloaded);
                    }
                    if let Some(e) = m.entries.get_mut(asset_id) {
                        e.job.bytes_done = downloaded;
                        emit_job(app, &e.job);
                    }
                }
            }
            Ok(None) => break,
            // Keep the partial bytes: everything written so far is intact, so a
            // retry can resume rather than start over.
            Err(e) => {
                if let Err(err) = file.flush().await { return DlOutcome::LocalError(format!("flush: {err}")); }
                return DlOutcome::Transient(format!("stream: {}", e));
            }
        }
    }

    if let Err(e) = file.flush().await {
        let _ = std::fs::remove_file(&tmp);
        return DlOutcome::LocalError(format!("flush: {}", e));
    }
    drop(file);
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return DlOutcome::LocalError(format!("rename: {}", e));
    }
    DlOutcome::Ok(downloaded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn entry(status: &str) -> JobEntry {
        JobEntry {
            job: DownloadJob {
                asset_id: String::new(),
                creator_id: String::new(),
                file_name: String::new(),
                status: status.into(),
                bytes_done: 0,
                bytes_total: None,
                error: None,
                error_kind: None,
            },
            source_url: String::new(),
            dest: std::path::PathBuf::new(),
            attempts: 0,
            resume_from: 0,
        }
    }

    /// Builds an interleaved queue: only the `done` rows are eviction candidates,
    /// and they must be dropped oldest-first.
    fn mixed_queue() -> (Vec<String>, HashMap<String, JobEntry>) {
        let mut order = Vec::new();
        let mut entries = HashMap::new();
        for (i, status) in ["done", "failed", "done", "queued", "done", "cancelled", "done", "done"]
            .iter()
            .enumerate()
        {
            let id = format!("asset-{}", i);
            entries.insert(id.clone(), entry(status));
            order.push(id);
        }
        (order, entries)
    }

    #[test]
    fn excess_done_jobs_evicts_oldest_past_the_cap_only() {
        let (order, entries) = mixed_queue();
        // Five done rows; keeping two means the three oldest go.
        assert_eq!(
            excess_done_jobs(&order, &entries, 2),
            vec!["asset-0".to_string(), "asset-2".to_string(), "asset-4".to_string()],
        );
        // Non-done rows are never evicted, even when they sit before a done row
        // in `order` (a failed job is still actionable).
        let evicted = excess_done_jobs(&order, &entries, 2);
        assert!(!evicted.contains(&"asset-1".to_string()), "failed 作业不可淘汰");
        assert!(!evicted.contains(&"asset-3".to_string()), "queued 作业不可淘汰");
        assert!(!evicted.contains(&"asset-5".to_string()), "cancelled 作业由 worker 自行清掉");
    }

    #[test]
    fn excess_done_jobs_is_empty_under_the_cap() {
        let (order, entries) = mixed_queue();
        assert!(excess_done_jobs(&order, &entries, 5).is_empty(), "恰好等于上限时不淘汰");
        assert!(excess_done_jobs(&order, &entries, MAX_DONE_JOBS).is_empty());
        // A queue with no done rows at all: nothing to do.
        let (order, entries) = (vec!["a".to_string()], HashMap::from([("a".to_string(), entry("downloading"))]));
        assert!(excess_done_jobs(&order, &entries, 0).is_empty());
    }

    // -----------------------------------------------------------------------
    // Completion path: real SQLite, real temp files, fictional data only.
    // -----------------------------------------------------------------------

    const EXAMPLE_ASSET: &str = "asset-example";
    const EXAMPLE_CREATOR: &str = "creator-example";
    const EXAMPLE_BYTES: &[u8] = b"example-image-bytes";

    static UNIQUE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A throwaway directory under the OS temp dir, removed on drop. Tests never
    /// touch the app's data directory or a real media library.
    struct TempDir { path: PathBuf }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = format!(
                "patreonbox-dl-test-{}-{}-{}",
                tag,
                std::process::id(),
                UNIQUE.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&path).unwrap();
            TempDir { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.path); }
    }

    /// The production schema a download completion touches: the initial tables
    /// plus the columns the later migrations add to `assets` (mirrors `run()`'s
    /// list — downloaded_at v2, download_error v7, favorited_at v9,
    /// download_error_kind v10).
    fn migrate(conn: &rusqlite::Connection) {
        conn.execute_batch(include_str!("../../migrations/00001_init.sql")).unwrap();
        conn.execute_batch(
            "ALTER TABLE assets ADD COLUMN downloaded_at TEXT;
             ALTER TABLE assets ADD COLUMN download_error TEXT;
             ALTER TABLE assets ADD COLUMN favorited_at TEXT;
             ALTER TABLE assets ADD COLUMN download_error_kind TEXT;",
        )
        .unwrap();
    }

    /// A real on-disk database plus the "saved" file, wired the way the
    /// production paths see them: a fresh connection per open, exactly like
    /// `open_db`.
    struct Env { _dir: TempDir, db_path: PathBuf, dest: PathBuf }

    impl Env {
        fn new(tag: &str) -> Self {
            let dir = TempDir::new(tag);
            let db_path = dir.path.join("library.db");
            let dest = dir.path.join("example-image.jpg");
            let env = Env { _dir: dir, db_path, dest };
            migrate(&env.conn());
            env
        }

        fn conn(&self) -> rusqlite::Connection {
            rusqlite::Connection::open(&self.db_path).unwrap()
        }

        /// The connection provider the production seam takes (production passes
        /// `open_db`).
        fn open(&self) -> Result<rusqlite::Connection, String> {
            rusqlite::Connection::open(&self.db_path).map_err(|e| e.to_string())
        }

        fn dir_path(&self) -> &std::path::Path { &self._dir.path }

        fn write_saved_file(&self, bytes: &[u8]) { std::fs::write(&self.dest, bytes).unwrap(); }
        fn saved_file_bytes(&self) -> Vec<u8> { std::fs::read(&self.dest).unwrap() }

        /// A fictional creator + post + asset. `Example Creator` / `Example post`
        /// follow the demo-data convention; nothing here comes from a real
        /// library.
        fn seed_asset(&self, asset_id: &str, creator_id: &str, source_url: &str) {
            let conn = self.conn();
            let now = "2026-01-01T00:00:00Z";
            conn.execute(
                "INSERT OR IGNORE INTO creators (id, source_key, name, created_at, updated_at)
                 VALUES (?1, 'patreon', ?2, ?3, ?3)",
                rusqlite::params![creator_id, format!("Example Creator {}", creator_id), now],
            ).unwrap();
            conn.execute(
                "INSERT OR IGNORE INTO posts (id, creator_id, source_key, title, created_at, updated_at)
                 VALUES (?1, ?2, 'patreon', 'Example post', ?3, ?3)",
                rusqlite::params![format!("post-{}", asset_id), creator_id, now],
            ).unwrap();
            conn.execute(
                "INSERT INTO assets (id, post_id, source_url, local_path, file_name, media_type, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'example-image.jpg', 'image', ?5, ?5)",
                rusqlite::params![
                    asset_id,
                    format!("post-{}", asset_id),
                    source_url,
                    format!("images/{}/high_res/example-image.jpg", creator_id),
                    now,
                ],
            ).unwrap();
        }

        fn downloaded_at(&self, asset_id: &str) -> Option<String> {
            self.conn()
                .query_row("SELECT downloaded_at FROM assets WHERE id = ?1", rusqlite::params![asset_id], |r| r.get(0))
                .unwrap()
        }

        fn byte_size(&self, asset_id: &str) -> Option<i64> {
            self.conn()
                .query_row("SELECT byte_size FROM assets WHERE id = ?1", rusqlite::params![asset_id], |r| r.get(0))
                .unwrap()
        }

        /// `(download_error, download_error_kind)` as recorded on the asset row.
        fn recorded_failure(&self, asset_id: &str) -> (Option<String>, Option<String>) {
            self.conn()
                .query_row(
                    "SELECT download_error, download_error_kind FROM assets WHERE id = ?1",
                    rusqlite::params![asset_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap()
        }

        fn count(&self, table: &str) -> i64 {
            self.conn().query_row(&format!("SELECT count(*) FROM {}", table), [], |r| r.get(0)).unwrap()
        }

        /// The acceptance predicate the media wall and filmstrip use
        /// (src/lib/db.ts `getCreatorMedia` / `getFirstImagePerPost`): an asset
        /// is selectable only once `downloaded_at` is set.
        fn media_visible(&self, creator_id: &str) -> Vec<String> {
            let conn = self.conn();
            let mut stmt = conn
                .prepare(
                    "SELECT a.id FROM assets a JOIN posts p ON a.post_id = p.id
                     WHERE p.creator_id = ?1 AND a.downloaded_at IS NOT NULL
                     ORDER BY a.created_at ASC, a.id ASC",
                )
                .unwrap();
            let rows = stmt.query_map(rusqlite::params![creator_id], |r| r.get::<_, String>(0)).unwrap();
            rows.filter_map(|r| r.ok()).collect()
        }

        /// A deterministic write failure on the completion UPDATE, the same
        /// technique comments.rs uses: a trigger that rejects the write.
        fn reject_completion_writes(&self) {
            self.conn()
                .execute_batch(
                    "CREATE TRIGGER reject_completion BEFORE UPDATE OF downloaded_at ON assets
                     BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
                )
                .unwrap();
        }

        fn allow_completion_writes(&self) {
            self.conn().execute_batch("DROP TRIGGER reject_completion").unwrap();
        }

        /// Reject the completion UPDATE for one asset only, so a single run can
        /// have both a recovering and a still-broken target.
        fn reject_completion_writes_for(&self, asset_id: &str) {
            self.conn()
                .execute_batch(&format!(
                    "CREATE TRIGGER reject_completion_one BEFORE UPDATE OF downloaded_at ON assets
                     WHEN NEW.id = '{}'
                     BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
                    asset_id,
                ))
                .unwrap();
        }

        /// Log every registration that actually landed, so a test can prove a
        /// refused or duplicate retry did not write.
        fn log_registrations(&self) {
            self.conn()
                .execute_batch(
                    "CREATE TABLE IF NOT EXISTS registration_log (asset_id TEXT);
                     CREATE TRIGGER IF NOT EXISTS log_registration AFTER UPDATE OF downloaded_at ON assets
                     BEGIN INSERT INTO registration_log (asset_id) VALUES (NEW.id); END;",
                )
                .unwrap();
        }

        fn registration_count(&self, asset_id: &str) -> i64 {
            self.conn()
                .query_row(
                    "SELECT count(*) FROM registration_log WHERE asset_id = ?1",
                    rusqlite::params![asset_id],
                    |r| r.get(0),
                )
                .unwrap()
        }
    }

    /// Records the side effects the completion path emits, so a test asserts on
    /// the user-visible event stream instead of private state. `Mutex` (not
    /// `RefCell`) because `CompletionEffects` is `Send + Sync`.
    #[derive(Default)]
    struct Recorded {
        jobs: std::sync::Mutex<Vec<DownloadJob>>,
        removed: std::sync::Mutex<Vec<String>>,
        thumbnails: std::sync::Mutex<Vec<PathBuf>>,
    }

    impl Recorded {
        fn last_job(&self) -> Option<DownloadJob> { self.jobs.lock().unwrap().last().cloned() }
        fn removals(&self) -> Vec<String> { self.removed.lock().unwrap().clone() }
        fn thumbnails(&self) -> Vec<PathBuf> { self.thumbnails.lock().unwrap().clone() }
    }

    impl CompletionEffects for Recorded {
        fn emit_job(&self, job: &DownloadJob) { self.jobs.lock().unwrap().push(job.clone()); }
        fn emit_removed(&self, asset_id: &str) { self.removed.lock().unwrap().push(asset_id.to_string()); }
        fn schedule_thumbnail(&self, dest: &std::path::Path) { self.thumbnails.lock().unwrap().push(dest.to_path_buf()); }
    }

    /// A queue holding one job in the state the supervisor leaves a running
    /// worker in (`active` counted). The source URL points at a reserved port
    /// that nothing can serve from: any accidental request fails loudly.
    fn manager_with_job(
        asset_id: &str,
        creator_id: &str,
        dest: &std::path::Path,
        status: &str,
        kind: Option<&str>,
    ) -> Arc<Mutex<DownloadManager>> {
        let mut m = DownloadManager::new();
        m.order.push(asset_id.to_string());
        m.entries.insert(asset_id.to_string(), job_entry(asset_id, creator_id, dest, status, kind));
        m.active = 1;
        Arc::new(Mutex::new(m))
    }

    /// A recorded failure row as `read_failed_assets` returns it.
    fn failed_asset(asset_id: &str, kind: Option<&str>, msg: &str) -> FailedAsset {
        FailedAsset {
            id: asset_id.to_string(),
            local_path: format!("images/{}/high_res/example-image.jpg", EXAMPLE_CREATOR),
            kind: kind.map(|k| k.to_string()),
            msg: msg.to_string(),
        }
    }

    fn job_entry(
        asset_id: &str,
        creator_id: &str,
        dest: &std::path::Path,
        status: &str,
        kind: Option<&str>,
    ) -> JobEntry {
        JobEntry {
            job: DownloadJob {
                asset_id: asset_id.to_string(),
                creator_id: creator_id.to_string(),
                file_name: "example-image.jpg".to_string(),
                status: status.to_string(),
                bytes_done: 0,
                bytes_total: None,
                error: kind.map(|_| "previous failure".to_string()),
                error_kind: kind.map(|k| k.to_string()),
            },
            source_url: "http://127.0.0.1:1/example-image.jpg".to_string(),
            dest: dest.to_path_buf(),
            attempts: 0,
            resume_from: 0,
        }
    }

    /// Append one more resident job, for the multi-row retry-all cases.
    fn push_job(
        m: &mut DownloadManager,
        asset_id: &str,
        creator_id: &str,
        dest: &std::path::Path,
        status: &str,
        kind: Option<&str>,
    ) {
        m.order.push(asset_id.to_string());
        m.entries.insert(asset_id.to_string(), job_entry(asset_id, creator_id, dest, status, kind));
    }

    async fn job_status(mgr: &Arc<Mutex<DownloadManager>>, asset_id: &str) -> Option<String> {
        mgr.lock().await.entries.get(asset_id).map(|e| e.job.status.clone())
    }

    async fn job_error_kind(mgr: &Arc<Mutex<DownloadManager>>, asset_id: &str) -> Option<String> {
        mgr.lock().await.entries.get(asset_id).and_then(|e| e.job.error_kind.clone())
    }

    async fn active_count(mgr: &Arc<Mutex<DownloadManager>>) -> usize {
        mgr.lock().await.active
    }

    /// T1 — a saved file that registers is `done`, the row carries the real
    /// size, and the media wall's predicate can select it.
    #[tokio::test]
    async fn completion_registers_the_asset_and_only_then_is_done() {
        let env = Env::new("t1");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "downloading", None);
        let recorded = Recorded::default();

        let outcome = finish_saved_asset(
            &mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;

        assert_eq!(outcome, FinishOutcome::Done);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("done"));
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_some(), "完成时间已登记");
        assert_eq!(env.byte_size(EXAMPLE_ASSET), Some(EXAMPLE_BYTES.len() as i64), "实际大小已登记");
        assert_eq!(env.media_visible(EXAMPLE_CREATOR), vec![EXAMPLE_ASSET.to_string()], "媒体查询可见");
        assert_eq!(env.recorded_failure(EXAMPLE_ASSET), (None, None), "旧错误已清除");
        assert_eq!(job_error_kind(&mgr, EXAMPLE_ASSET).await, None);
        assert_eq!(active_count(&mgr).await, 0, "工作名额已释放");
        assert_eq!(recorded.thumbnails(), vec![env.dest.clone()], "登记成功后才安排缩略图");
    }

    /// T2 — the registration UPDATE is rejected. The saved bytes must survive,
    /// the row must not read as done, and the failure must be visible with its
    /// reason.
    #[tokio::test]
    async fn completion_keeps_the_file_and_reports_failure_when_the_write_is_rejected() {
        let env = Env::new("t2");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes();
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "downloading", None);
        let recorded = Recorded::default();

        let outcome = finish_saved_asset(
            &mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;

        assert_eq!(outcome, FinishOutcome::RegistrationFailed, "登记失败不能当作完成");
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("failed"), "不得进入 done");
        assert_eq!(job_error_kind(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("registration_failed"));
        assert!(recorded.last_job().unwrap().error.is_some(), "失败原因可见");
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_none(), "没有登记就不该有完成标记");
        assert!(env.media_visible(EXAMPLE_CREATOR).is_empty());
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES, "已保存文件必须保留且字节不变");
        let (msg, kind) = env.recorded_failure(EXAMPLE_ASSET);
        assert!(msg.is_some(), "失败原因写入可尝试");
        assert_eq!(kind.as_deref(), Some("registration_failed"));
        assert_eq!(active_count(&mgr).await, 0, "工作名额已释放");
        assert!(recorded.thumbnails().is_empty(), "未登记的资产不生成缩略图");
    }

    /// T3 — the database cannot be opened at all. The failure record can't be
    /// written either; the queue row must still carry the failure.
    #[tokio::test]
    async fn completion_reports_failure_when_the_database_is_unavailable() {
        let env = Env::new("t3");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "downloading", None);
        let recorded = Recorded::default();
        let offline = || Err::<rusqlite::Connection, String>("database is unavailable".to_string());

        let outcome = finish_saved_asset(
            &mgr, &offline, &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;

        assert_eq!(outcome, FinishOutcome::RegistrationFailed);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("failed"));
        assert_eq!(job_error_kind(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("registration_failed"));
        let job = recorded.last_job().unwrap();
        assert!(job.error.unwrap_or_default().contains("unavailable"), "即使写不了失败记录，界面仍有原因");
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_none());
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES);
        assert_eq!(active_count(&mgr).await, 0);
        assert!(recorded.thumbnails().is_empty());
    }

    /// T4 — the UPDATE matches no row. Zero rows is a failure, and it must not
    /// invent an asset (or post, or creator) row to make the write succeed.
    #[tokio::test]
    async fn completion_reports_a_missing_asset_record_without_creating_one() {
        let env = Env::new("t4");
        env.write_saved_file(EXAMPLE_BYTES);
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "downloading", None);
        let recorded = Recorded::default();

        let outcome = finish_saved_asset(
            &mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;

        assert_eq!(outcome, FinishOutcome::RegistrationFailed, "影响 0 行不是完成");
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("failed"));
        assert_eq!(job_error_kind(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("registration_missing"));
        assert_eq!(env.count("assets"), 0, "不得补建资产记录");
        assert_eq!(env.count("posts"), 0, "不得补建帖子记录");
        assert_eq!(env.count("creators"), 0, "不得补建创作者记录");
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES, "已保存文件保留");
    }

    /// T8 (cancel race) — a cancel that lands after the bytes were saved must
    /// not cost the file its library registration: only the queue row goes, the
    /// final file is never removed.
    #[tokio::test]
    async fn completion_registers_a_cancelled_job_and_drops_only_the_row() {
        let env = Env::new("t8-cancel");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "cancelled", None);
        let recorded = Recorded::default();

        let outcome = finish_saved_asset(
            &mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;

        assert_eq!(outcome, FinishOutcome::Cancelled);
        assert!(job_status(&mgr, EXAMPLE_ASSET).await.is_none(), "取消的行被移除");
        assert_eq!(recorded.removals(), vec![EXAMPLE_ASSET.to_string()], "移除事件已发出");
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_some(), "取消不阻止应有的登记");
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES, "取消不删除最终文件");
        assert_eq!(active_count(&mgr).await, 0, "工作名额已释放");
    }

    /// A local listener that counts connections. It stands in for "the CDN the
    /// saved file came from": if any retry path re-requested the URL, this would
    /// see it.
    struct RequestCounter { listener: std::net::TcpListener }

    impl RequestCounter {
        fn bind() -> Self {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.set_nonblocking(true).unwrap();
            RequestCounter { listener }
        }
        fn url(&self) -> String { format!("http://{}/example-image.jpg", self.listener.local_addr().unwrap()) }
        fn connections(&self) -> usize {
            let mut seen = 0;
            while let Ok((stream, _)) = self.listener.accept() {
                drop(stream);
                seen += 1;
            }
            seen
        }
    }

    /// T5 — once the database recovers, retrying the registration reuses the
    /// saved file: the row becomes `done`, the bytes on disk are untouched, and
    /// no new transfer is requested.
    #[tokio::test]
    async fn retry_registration_recovers_the_asset_without_transferring_bytes() {
        let env = Env::new("t5");
        let counter = RequestCounter::bind();
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, &counter.url());
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes();
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "downloading", None);
        let recorded = Recorded::default();

        // The attempt that failed to register, as the user first sees it.
        let outcome = finish_saved_asset(
            &mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;
        assert_eq!(outcome, FinishOutcome::RegistrationFailed);
        let modified_before = std::fs::metadata(&env.dest).unwrap().modified().unwrap();

        // The database recovers; the user clicks retry.
        env.allow_completion_writes();
        let retried = retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest).await;

        assert!(retried.is_ok(), "恢复后重试登记应成功: {:?}", retried);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("done"));
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_some());
        assert_eq!(env.byte_size(EXAMPLE_ASSET), Some(EXAMPLE_BYTES.len() as i64), "按磁盘上的实际大小登记");
        assert_eq!(env.media_visible(EXAMPLE_CREATOR), vec![EXAMPLE_ASSET.to_string()], "登记后媒体查询可见");
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES, "文件内容未被改写");
        assert_eq!(
            std::fs::metadata(&env.dest).unwrap().modified().unwrap(),
            modified_before,
            "文件未被重新写入",
        );
        assert_eq!(counter.connections(), 0, "重试登记不产生新的文件传输请求");
        assert_eq!(recorded.thumbnails(), vec![env.dest.clone()], "登记成功后安排缩略图");
    }

    /// T7 — the fault persists: the retry reports failure, keeps the reason, and
    /// stops (one attempt, no loop).
    #[tokio::test]
    async fn retry_registration_keeps_the_failure_and_reason_when_still_broken() {
        let env = Env::new("t7-broken");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes();
        let mgr = manager_with_job(
            EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let recorded = Recorded::default();

        let err = retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .unwrap_err();

        assert!(err.contains("registration failed"), "重试失败原因可见: {}", err);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("failed"), "持续故障保持可见失败");
        assert_eq!(job_error_kind(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("registration_failed"));
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_none());
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES, "失败重试不删除文件");
    }

    /// T7 — the saved file is gone: never register it as downloaded, say why,
    /// and leave the normal download path as the way back.
    #[tokio::test]
    async fn retry_registration_reports_a_missing_file_without_registering_it() {
        let env = Env::new("t7-missing");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        // The file the failed attempt saved is gone (deleted by the user, or the
        // images directory was moved).
        let mgr = manager_with_job(
            EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let recorded = Recorded::default();

        let err = retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .unwrap_err();

        assert!(err.contains("missing or unreadable"), "文件问题可见: {}", err);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("failed"));
        assert_eq!(job_error_kind(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("file_missing"));
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_none(), "不得把不存在的文件登记为已下载");
        assert_eq!(env.media_visible(EXAMPLE_CREATOR), Vec::<String>::new());
        assert_eq!(env.recorded_failure(EXAMPLE_ASSET).1.as_deref(), Some("file_missing"));
        assert!(recorded.thumbnails().is_empty());
        // 文件缺失必须走普通下载路径恢复，而不是再次登记。
        assert_eq!(retry_route(Some(error_kind::FILE_MISSING)), RetryRoute::Download);
        assert_eq!(retry_route(Some(error_kind::REGISTRATION_FAILED)), RetryRoute::Registration);
    }

    /// T8 (worker release) — a registration failure must not leak the worker
    /// slot, or a queue of them would stall everything behind it.
    #[tokio::test]
    async fn a_registration_failure_releases_the_worker_slot_and_leaves_the_queue_dispatchable() {
        let env = Env::new("t8-slot");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes();
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "downloading", None);
        {
            let mut m = mgr.lock().await;
            push_job(&mut m, "asset-next", EXAMPLE_CREATOR, &env.dest, "queued", None);
        }
        let recorded = Recorded::default();

        let outcome = finish_saved_asset(
            &mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest, EXAMPLE_BYTES.len() as u64,
        ).await;

        assert_eq!(outcome, FinishOutcome::RegistrationFailed);
        let m = mgr.lock().await;
        assert_eq!(m.active, 0, "登记失败也要释放工作名额");
        assert!(m.has_queued(), "后面的任务仍满足 supervisor 的调度条件");
        assert_eq!(m.entries.get("asset-next").unwrap().job.status, "queued", "后续任务未被卡住");
    }

    /// CE-B — clearing the recorded failure must not be the last thing that
    /// happens to it: if the enqueue does not start, the record goes back.
    #[tokio::test]
    async fn a_requeue_that_does_not_start_puts_the_failure_records_back() {
        let env = Env::new("requeue-restore");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.seed_asset("asset-example-2", EXAMPLE_CREATOR, "https://example.invalid/example-image-2.jpg");
        let conn = env.conn();
        conn.execute(
            "UPDATE assets SET download_error = 'HTTP 500', download_error_kind = 'transient'",
            [],
        ).unwrap();
        let failures = vec![
            failed_asset(EXAMPLE_ASSET, Some(error_kind::TRANSIENT), "HTTP 500"),
            failed_asset("asset-example-2", Some(error_kind::TRANSIENT), "HTTP 500"),
        ];

        let both = vec![EXAMPLE_ASSET.to_string(), "asset-example-2".to_string()];

        // The enqueue starts nothing: both records must come back.
        let err = requeue_failed_downloads(&|| env.open(), &failures, || async { Ok(Vec::new()) })
            .await
            .unwrap_err();
        assert!(err.message.contains("nothing to re-download"), "{}", err.message);
        assert_eq!(err.not_started.len(), 2, "失败清单要带上");
        assert_eq!(env.recorded_failure(EXAMPLE_ASSET), (Some("HTTP 500".into()), Some("transient".into())));
        assert_eq!(env.recorded_failure("asset-example-2").0.as_deref(), Some("HTTP 500"));

        // The enqueue itself fails: same.
        let err = requeue_failed_downloads(&|| env.open(), &failures, || async { Err("queue unavailable".to_string()) })
            .await
            .unwrap_err();
        assert!(err.message.contains("queue unavailable"), "{}", err.message);
        assert_eq!(err.not_started.len(), 2);
        assert_eq!(env.recorded_failure(EXAMPLE_ASSET).1.as_deref(), Some("transient"), "失败记录已写回");

        // A successful enqueue clears them and reports which ids started.
        let result = requeue_failed_downloads(&|| env.open(), &failures, || async { Ok(both.clone()) })
            .await
            .unwrap();
        assert_eq!(result.started, both);
        assert!(result.not_started.is_empty());
        assert_eq!(result.restore_error, None);
        assert_eq!(env.recorded_failure(EXAMPLE_ASSET), (None, None), "入队成功后记录才清除");
        assert_eq!(env.recorded_failure("asset-example-2"), (None, None));
    }

    /// r3-① — a partial enqueue must restore *exactly* the records of the assets
    /// that did not start, unchanged, and report them.
    #[tokio::test]
    async fn a_partially_started_requeue_restores_only_the_left_behind_records() {
        let env = Env::new("requeue-partial");
        env.seed_asset("asset-1", EXAMPLE_CREATOR, "https://example.invalid/1.jpg");
        env.seed_asset("asset-2", EXAMPLE_CREATOR, "https://example.invalid/2.jpg");
        env.seed_asset("asset-3", EXAMPLE_CREATOR, "https://example.invalid/3.jpg");
        // Distinct reasons per asset, so "restored unchanged" is a real claim.
        for (id, msg, kind) in [
            ("asset-1", "HTTP 500", "transient"),
            ("asset-2", "HTTP 404", "permanent"),
            ("asset-3", "HTTP 503", "transient"),
        ] {
            env.conn()
                .execute(
                    "UPDATE assets SET download_error = ?1, download_error_kind = ?2 WHERE id = ?3",
                    rusqlite::params![msg, kind, id],
                )
                .unwrap();
        }
        let failures = vec![
            failed_asset("asset-1", Some(error_kind::TRANSIENT), "HTTP 500"),
            failed_asset("asset-2", Some(error_kind::PERMANENT), "HTTP 404"),
            failed_asset("asset-3", Some(error_kind::TRANSIENT), "HTTP 503"),
        ];

        // Only asset-1 has a source URL, so the enqueue starts one of three.
        let result = requeue_failed_downloads(&|| env.open(), &failures, || async {
            Ok(vec!["asset-1".to_string()])
        })
        .await
        .expect("部分成功仍是成功");

        assert_eq!(result.started, vec!["asset-1".to_string()]);
        assert_eq!(
            result.not_started.iter().map(|f| f.asset_id.as_str()).collect::<Vec<_>>(),
            vec!["asset-2", "asset-3"],
            "未启动的那些要被精确识别",
        );
        assert_eq!(env.recorded_failure("asset-1"), (None, None), "启动成功的记录才清除");
        assert_eq!(
            env.recorded_failure("asset-2"),
            (Some("HTTP 404".into()), Some("permanent".into())),
            "未启动的记录连 kind 一起原样写回",
        );
        assert_eq!(env.recorded_failure("asset-3"), (Some("HTTP 503".into()), Some("transient".into())));
        assert_eq!(result.restore_error, None);
    }

    /// r3-② — a failing download leg must not erase what the registration leg
    /// already recovered, nor the failures still pending.
    #[tokio::test]
    async fn a_failed_download_leg_reports_what_the_registration_leg_recovered() {
        let env = Env::new("retryall-mixed");
        env.seed_asset("asset-reg", EXAMPLE_CREATOR, "https://example.invalid/reg.jpg");
        env.seed_asset("asset-dl", EXAMPLE_CREATOR, "https://example.invalid/dl.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        let mgr = manager_with_job(
            "asset-reg", EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let recorded = Recorded::default();
        let plan = RetryAllPlan {
            registrations: vec![RetryTarget { asset_id: "asset-reg".to_string(), dest: Some(env.dest.clone()) }],
            downloads: vec![failed_asset("asset-dl", Some(error_kind::TRANSIENT), "HTTP 500")],
            db_error: None,
        };

        let err = run_retry_all(&mgr, &|| env.open(), &recorded, &plan, || async {
            Err("queue unavailable".to_string())
        })
        .await
        .unwrap_err();

        assert!(err.contains("queue unavailable"), "{}", err);
        assert!(err.contains("1 recovered"), "错误里要能看出已恢复条数: {}", err);
        assert!(err.contains("1 still failing"), "错误里也要能看出仍失败的条数: {}", err);
        assert_eq!(job_status(&mgr, "asset-reg").await.as_deref(), Some("done"), "登记腿的恢复未被抹掉");
        assert_eq!(
            env.recorded_failure("asset-dl").0.as_deref(),
            Some("HTTP 500"),
            "下载腿未启动的记录仍在",
        );
    }

    /// r3-①/② — a partial download leg surfaces both halves through the run's
    /// normal result instead of an error.
    #[tokio::test]
    async fn a_partial_download_leg_reports_started_and_left_behind() {
        let env = Env::new("retryall-partial-leg");
        env.write_saved_file(EXAMPLE_BYTES);
        for (id, msg) in [("asset-a", "HTTP 500"), ("asset-b", "HTTP 503")] {
            env.seed_asset(id, EXAMPLE_CREATOR, "https://example.invalid/x.jpg");
            env.conn()
                .execute(
                    "UPDATE assets SET download_error = ?1, download_error_kind = 'transient' WHERE id = ?2",
                    rusqlite::params![msg, id],
                )
                .unwrap();
        }
        let mgr = Arc::new(Mutex::new(DownloadManager::new()));
        let recorded = Recorded::default();
        let plan = RetryAllPlan {
            registrations: vec![],
            downloads: vec![
                failed_asset("asset-a", Some(error_kind::TRANSIENT), "HTTP 500"),
                failed_asset("asset-b", Some(error_kind::TRANSIENT), "HTTP 503"),
            ],
            db_error: None,
        };

        let outcome = run_retry_all(&mgr, &|| env.open(), &recorded, &plan, || async {
            Ok(vec!["asset-a".to_string()])
        })
        .await
        .expect("部分启动是成功而非失败");

        assert_eq!(outcome.recovered, 1, "已启动 1 条");
        assert_eq!(outcome.failed.len(), 1, "仍有 1 条未启动且原因已保留");
        assert_eq!(outcome.failed[0].asset_id, "asset-b");
        assert_eq!(outcome.failed[0].reason, "HTTP 503");
        assert_eq!(env.recorded_failure("asset-a"), (None, None));
        assert_eq!(env.recorded_failure("asset-b").0.as_deref(), Some("HTTP 503"));
    }

    /// CE-B — records that no longer exist are reported, not silently enqueued.
    #[tokio::test]
    async fn a_requeue_of_a_vanished_record_reports_it() {
        let env = Env::new("requeue-gone");
        let failures = vec![failed_asset("asset-gone", Some(error_kind::TRANSIENT), "HTTP 500")];

        let err = requeue_failed_downloads(&|| env.open(), &failures, || async { Ok(Vec::new()) })
            .await
            .unwrap_err();
        assert_eq!(err.message, "asset record no longer exists");
        assert!(err.not_started.is_empty(), "记录都没了，没有可写回的东西");
    }

    /// CE-A — the recorded-failure count the Downloads page gates its retry entry
    /// on. Database-only failures must be countable without any resident row.
    #[test]
    fn recorded_failures_are_counted_per_creator() {
        let env = Env::new("count-failures");
        env.seed_asset("asset-a", EXAMPLE_CREATOR, "https://example.invalid/a.jpg");
        env.seed_asset("asset-b", EXAMPLE_CREATOR, "https://example.invalid/b.jpg");
        env.seed_asset("asset-c", "creator-other", "https://example.invalid/c.jpg");
        let conn = env.conn();
        conn.execute(
            "UPDATE assets SET download_error = 'HTTP 500', download_error_kind = 'transient'
             WHERE id IN ('asset-a', 'asset-b', 'asset-c')",
            [],
        ).unwrap();
        // A downloaded asset with no recorded failure is not a failure.
        conn.execute("UPDATE assets SET download_error = NULL WHERE id = 'asset-c'", []).unwrap();

        assert_eq!(count_recorded_failures_in(&conn, None).unwrap(), 2, "无常驻队列行也能数出来");
        assert_eq!(count_recorded_failures_in(&conn, Some(EXAMPLE_CREATOR)).unwrap(), 2);
        assert_eq!(count_recorded_failures_in(&conn, Some("creator-other")).unwrap(), 0);
        conn.execute("UPDATE assets SET download_error = NULL", []).unwrap();
        assert_eq!(count_recorded_failures_in(&conn, None).unwrap(), 0);
    }

    /// Reviewer fix 1 — every registration attempt that fails is reported, and a
    /// run that recovers nothing does not come back as `Ok(0)`.
    #[tokio::test]
    async fn a_retry_all_run_that_recovers_nothing_is_reported_as_a_failure() {
        let env = Env::new("retryall-nothing");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes();
        let mgr = manager_with_job(
            EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let recorded = Recorded::default();
        let targets = vec![RetryTarget { asset_id: EXAMPLE_ASSET.to_string(), dest: Some(env.dest.clone()) }];

        let outcome = run_registration_retries(&mgr, &|| env.open(), &recorded, &targets).await;

        assert_eq!(outcome.recovered, 0);
        assert_eq!(outcome.failed.len(), 1, "失败的登记重试必须计入，不得静默丢弃");
        assert_eq!(outcome.failed[0].asset_id, EXAMPLE_ASSET);
        assert!(outcome.failed[0].reason.contains("registration failed"), "{:?}", outcome.failed);
        assert!(retry_all_answer(outcome, None).is_err(), "全部失败不得返回 Ok");
    }

    /// Reviewer fix 1 — a failure that exists only in the database has no queue
    /// row to emit an event for, so the run's failure list is its only feedback.
    #[tokio::test]
    async fn a_database_only_failure_is_reported_without_a_queue_row() {
        let env = Env::new("retryall-no-row");
        // The asset was registered as failed by an earlier run; nothing is
        // resident in the queue, so `mark_job_failed` has no row to update.
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes();
        let mgr = Arc::new(Mutex::new(DownloadManager::new()));
        let recorded = Recorded::default();
        let targets = vec![RetryTarget { asset_id: EXAMPLE_ASSET.to_string(), dest: Some(env.dest.clone()) }];

        let outcome = run_registration_retries(&mgr, &|| env.open(), &recorded, &targets).await;

        assert_eq!(outcome.recovered, 0);
        assert_eq!(outcome.failed.len(), 1, "没有队列行时，返回值是唯一反馈");
        assert!(recorded.jobs.lock().unwrap().is_empty(), "确实没有行可以发事件");
        let err = retry_all_answer(outcome, None).unwrap_err();
        assert!(err.contains(EXAMPLE_ASSET) || err.contains("registration failed"), "{}", err);
    }

    /// Reviewer fix 1 — a partial run stays `Ok` but carries what still failed,
    /// so the page can say so instead of reporting a clean success.
    #[tokio::test]
    async fn a_partial_retry_all_run_carries_what_is_still_failing() {
        let env = Env::new("retryall-partial");
        env.seed_asset("asset-ok", EXAMPLE_CREATOR, "https://example.invalid/a.jpg");
        env.seed_asset("asset-broken", EXAMPLE_CREATOR, "https://example.invalid/b.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.reject_completion_writes_for("asset-broken");
        let mut m = DownloadManager::new();
        push_job(&mut m, "asset-ok", EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED));
        push_job(&mut m, "asset-broken", EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED));
        let mgr = Arc::new(Mutex::new(m));
        let recorded = Recorded::default();
        let targets = vec![
            RetryTarget { asset_id: "asset-ok".to_string(), dest: Some(env.dest.clone()) },
            RetryTarget { asset_id: "asset-broken".to_string(), dest: Some(env.dest.clone()) },
        ];

        let outcome = run_registration_retries(&mgr, &|| env.open(), &recorded, &targets).await;

        assert_eq!(outcome.recovered, 1);
        assert_eq!(outcome.failed.len(), 1);
        assert_eq!(outcome.failed[0].asset_id, "asset-broken");
        assert_eq!(job_status(&mgr, "asset-ok").await.as_deref(), Some("done"));
        assert_eq!(job_status(&mgr, "asset-broken").await.as_deref(), Some("failed"));
        let answer = retry_all_answer(outcome, None).expect("部分成功仍算成功");
        assert_eq!(answer.recovered, 1);
        assert_eq!(answer.failed.len(), 1, "页面要能看到仍失败的那一项");
    }

    /// Reviewer fix 1 — a target with no usable path is a reported failure, not
    /// a silent `continue`.
    #[tokio::test]
    async fn a_registration_target_without_a_usable_path_is_reported_not_skipped() {
        let env = Env::new("retryall-nopath");
        let mgr = Arc::new(Mutex::new(DownloadManager::new()));
        let recorded = Recorded::default();
        let targets = vec![RetryTarget { asset_id: "asset-nowhere".to_string(), dest: None }];

        let outcome = run_registration_retries(&mgr, &|| env.open(), &recorded, &targets).await;

        assert_eq!(outcome.recovered, 0);
        assert_eq!(outcome.failed.len(), 1, "解析不出路径也要计入失败");
        assert!(outcome.failed[0].reason.contains("no usable saved file path"), "{:?}", outcome.failed);
        assert!(retry_all_answer(outcome, None).is_err());
    }

    /// Reviewer fix 1 — the answer rules: "nothing to do" and "nothing
    /// recovered" must not look the same, and an unreadable database is always
    /// reported.
    #[test]
    fn retry_all_answer_distinguishes_nothing_to_do_from_nothing_recovered() {
        // A readable database with no failed assets: genuinely nothing to do.
        assert_eq!(retry_all_answer(RetryAllOutcome::default(), None).unwrap(), RetryAllOutcome::default());
        // Everything failed: an error, carrying the first reason.
        let failed = vec![RetryFailure { asset_id: "asset-a".into(), reason: "boom".into() }];
        let err = retry_all_answer(RetryAllOutcome { recovered: 0, failed: failed.clone() }, None).unwrap_err();
        assert!(err.contains("boom"), "错误要带首个原因: {}", err);
        // Partial: Ok, with the remaining failure intact.
        let partial = retry_all_answer(RetryAllOutcome { recovered: 2, failed }, None).unwrap();
        assert_eq!((partial.recovered, partial.failed.len()), (2, 1));
        // Unreadable database: always an error, and it reports what did work.
        let err = retry_all_answer(
            RetryAllOutcome { recovered: 3, failed: vec![] }, Some("database is unavailable".into()),
        ).unwrap_err();
        assert!(err.contains("database is unavailable") && err.contains('3'), "{}", err);
        assert_eq!(
            retry_all_answer(RetryAllOutcome::default(), Some("database is unavailable".into())).unwrap_err(),
            "database is unavailable",
        );
    }

    /// Reviewer fix 2 — a retry already in flight for the same asset blocks the
    /// second one instead of racing it, and the refused call changes nothing.
    #[tokio::test]
    async fn a_registration_retry_is_refused_while_the_asset_is_already_claimed() {
        let env = Env::new("claim-refused");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.log_registrations();
        let mgr = manager_with_job(
            EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let recorded = Recorded::default();
        // Something else — a double click — already holds this asset's claim.
        assert!(mgr.lock().await.claim_registration(EXAMPLE_ASSET));

        let err = retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .unwrap_err();

        assert!(err.contains("already running"), "{}", err);
        assert!(env.downloaded_at(EXAMPLE_ASSET).is_none(), "被拒绝的调用不得写数据库");
        assert_eq!(env.registration_count(EXAMPLE_ASSET), 0, "被拒绝的调用不得登记");
        assert_eq!(env.saved_file_bytes(), EXAMPLE_BYTES);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("failed"), "不得改动行状态");
        assert!(mgr.lock().await.registering.contains_key(EXAMPLE_ASSET), "不得释放别人的占位");

        // The in-flight retry finishes and releases; now this one goes through.
        mgr.lock().await.release_registration(EXAMPLE_ASSET);
        retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .unwrap();
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("done"));
        assert_eq!(env.registration_count(EXAMPLE_ASSET), 1, "只登记一次");
    }

    /// Reviewer fix 2 (residual race) — a retry verdict computed against an older
    /// state must not overwrite a row that moved on while it was working.
    #[tokio::test]
    async fn a_stale_retry_verdict_does_not_overwrite_a_row_that_moved_on() {
        let env = Env::new("stale-verdict");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        // The retry's verdict will be FILE_MISSING (no saved file), the harshest
        // case: it must not be applied to a row that has since finished.
        let mgr = manager_with_job(EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED));
        {
            let mut m = mgr.lock().await;
            m.entries.get_mut(EXAMPLE_ASSET).unwrap().job.status = "done".into();
        }
        let recorded = Recorded::default();

        let err = retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .unwrap_err();

        assert!(err.contains("missing or unreadable"), "{}", err);
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("done"), "陈旧失败结论不得覆盖已完成的行");
        assert!(recorded.jobs.lock().unwrap().is_empty(), "也不得发出倒退的事件");
        assert!(mgr.lock().await.registering.is_empty(), "占位仍要释放");
    }

    /// A claim leaked by a panic inside the work (which skips the single release
    /// point) must not disable retries for that asset until the app restarts: an
    /// expired claim is taken over.
    #[tokio::test]
    async fn an_expired_registration_claim_is_taken_over() {
        let env = Env::new("claim-lease");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        let mgr = manager_with_job(
            EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let stale = Instant::now()
            .checked_sub(REGISTRATION_CLAIM_LEASE + Duration::from_secs(1))
            .expect("机器运行时间需超过 60 秒（测试本身的构建时间远超此值）");
        mgr.lock().await.registering.insert(EXAMPLE_ASSET.to_string(), stale);
        let recorded = Recorded::default();

        retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .expect("过期占位不得永久阻塞重试");

        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("done"));
        assert!(mgr.lock().await.registering.is_empty(), "接管后正常释放");
    }

    /// Reviewer fix 2 — the claim is always released: overlapping retries both
    /// finish (no deadlock, no infinite wait), a later retry still works, and no
    /// stale verdict overwrites the row.
    #[tokio::test]
    async fn overlapping_registration_retries_finish_and_release_the_claim() {
        let env = Env::new("claim-overlap");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.write_saved_file(EXAMPLE_BYTES);
        env.log_registrations();
        let mgr = manager_with_job(
            EXAMPLE_ASSET, EXAMPLE_CREATOR, &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED),
        );
        let recorded = Recorded::default();

        // Both calls must return; a leaked claim or a lock held across the file
        // work would hang this test.
        let open = || env.open();
        let (a, b) = tokio::join!(
            retry_saved_asset_registration(&mgr, &open, &recorded, EXAMPLE_ASSET, &env.dest),
            retry_saved_asset_registration(&mgr, &open, &recorded, EXAMPLE_ASSET, &env.dest),
        );

        assert!(a.is_ok() || b.is_ok(), "至少一次重试要成功: {:?} / {:?}", a, b);
        for err in [a.err(), b.err()].into_iter().flatten() {
            assert!(err.contains("already running"), "唯一的拒绝原因是已有重试在跑: {}", err);
        }
        assert_eq!(job_status(&mgr, EXAMPLE_ASSET).await.as_deref(), Some("done"), "没有陈旧结论把行改回 failed");
        assert!(env.registration_count(EXAMPLE_ASSET) >= 1);
        assert!(mgr.lock().await.registering.is_empty(), "结束后不得留下占位");

        // A later retry is not blocked by a leftover claim (re-registering is
        // idempotent, exactly as the worker's completion path is).
        retry_saved_asset_registration(&mgr, &|| env.open(), &recorded, EXAMPLE_ASSET, &env.dest)
            .await
            .unwrap();
        assert!(mgr.lock().await.registering.is_empty());
    }

    /// T6 — "retry all failed" covers both places a failure can live: the
    /// database's rows and the resident queue's registration failures that never
    /// got a record written. It dedupes the two, and keeps the creator scope.
    #[test]
    fn registration_retries_follow_the_committed_library_location() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old");
        let new = dir.path().join("new");
        let mut m = DownloadManager::new();
        let entry = job_entry("a", "c", &old.join("c/example.jpg"), "failed",
            Some(error_kind::REGISTRATION_FAILED));
        m.order.push("a".into());
        m.entries.insert("a".into(), entry);
        m.relocate(&old, &new);
        let plan = plan_retry_one(&m, "a", None, &|_| None);
        assert_eq!(plan.route, RetryRoute::Registration);
        assert_eq!(plan.dest, Some(new.join("c/example.jpg")));
    }

    #[test]
    fn plan_retry_all_merges_the_queue_and_the_database_without_double_counting() {
        let env = Env::new("t6");
        let other_dest = env.dir_path().join("other-creator-image.jpg");
        let mut m = DownloadManager::new();
        push_job(&mut m, "asset-a", "creator-example", &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED));
        push_job(&mut m, "asset-b", "creator-example", &env.dest, "failed", Some(error_kind::REGISTRATION_MISSING));
        // A network failure: the database records it, so the queue is not what
        // routes it.
        push_job(&mut m, "asset-c", "creator-example", &env.dest, "failed", Some(error_kind::TRANSIENT));
        // 另一个创作者的失败项：creator 范围必须把它排除。
        push_job(&mut m, "asset-d", "creator-other", &other_dest, "failed", Some(error_kind::REGISTRATION_FAILED));
        // A done row is not a failure.
        push_job(&mut m, "asset-done", "creator-example", &env.dest, "done", None);

        let db_rows = Ok(vec![
            // Same asset as the resident row: must not be planned twice.
            failed_asset("asset-a", Some(error_kind::REGISTRATION_FAILED), "HTTP 500"),
            failed_asset("asset-e", Some(error_kind::TRANSIENT), "HTTP 500"),
            // Only in the database: still a registration retry, resolved from
            // its local_path.
            failed_asset("asset-f", Some(error_kind::REGISTRATION_MISSING), "asset record no longer exists"),
        ]);
        let resolve = |lp: &str| Some(env.dir_path().join(lp));

        let scoped = plan_retry_all(db_rows.clone(), &m, Some("creator-example"), &resolve).unwrap();
        let mut reg: Vec<&str> = scoped.registrations.iter().map(|t| t.asset_id.as_str()).collect();
        reg.sort();
        assert_eq!(reg, vec!["asset-a", "asset-b", "asset-f"], "内存 + 数据库的登记失败项都在，且去重");
        assert_eq!(
            scoped.downloads.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
            vec!["asset-e"],
            "普通失败走下载重试",
        );
        assert_eq!(scoped.downloads[0].msg, "HTTP 500", "记录随计划带出，供入队失败时写回");
        assert!(scoped.db_error.is_none());
        assert_eq!(
            scoped.registrations.iter().filter(|t| t.asset_id == "asset-a").count(), 1,
            "同一条失败只重试一次",
        );

        // 不限定 creator 时，另一个创作者的内存失败项也要覆盖。
        let unscoped = plan_retry_all(db_rows, &m, None, &resolve).unwrap();
        let mut all: Vec<&str> = unscoped.registrations.iter().map(|t| t.asset_id.as_str()).collect();
        all.sort();
        assert_eq!(all, vec!["asset-a", "asset-b", "asset-d", "asset-f"]);
    }

    /// T6/R5 — an unreadable database is not "nothing failed": the resident
    /// registration failures still get retried, and if there are none the error
    /// surfaces instead of an `Ok(0)`.
    #[test]
    fn plan_retry_all_distinguishes_an_unreadable_database_from_no_failures() {
        let env = Env::new("t6-offline");
        let mut m = DownloadManager::new();
        push_job(&mut m, "asset-a", "creator-example", &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED));
        let db_error = Err("database is unavailable".to_string());

        let planned = plan_retry_all(db_error.clone(), &m, None, &|_| None).unwrap();
        assert_eq!(planned.registrations.len(), 1, "数据库不可读时，内存里的登记失败项仍要重试");
        assert_eq!(planned.downloads, Vec::<FailedAsset>::new());
        assert_eq!(planned.db_error.as_deref(), Some("database is unavailable"));

        // No resident failure at all: report the database problem, never 0.
        let empty = DownloadManager::new();
        assert_eq!(
            plan_retry_all(db_error, &empty, None, &|_| None).unwrap_err(),
            "database is unavailable",
        );
        // A readable database with nothing failed is genuinely "nothing to do".
        let nothing = plan_retry_all(Ok(vec![]), &empty, None, &|_| None).unwrap();
        assert_eq!(nothing, RetryAllPlan::default());
    }

    /// R4 — routing a retry must not silently do nothing: a resident
    /// registration failure re-registers, a resident network failure goes back
    /// to the download path, and a non-resident asset is routed by the kind the
    /// database recorded.
    #[test]
    fn plan_retry_one_routes_by_recorded_kind() {
        let env = Env::new("retry-route");
        let m = {
            let mut m = DownloadManager::new();
            push_job(&mut m, "asset-a", "creator-example", &env.dest, "failed", Some(error_kind::REGISTRATION_FAILED));
            push_job(&mut m, "asset-b", "creator-example", &env.dest, "failed", Some(error_kind::TRANSIENT));
            push_job(&mut m, "asset-c", "creator-example", &env.dest, "failed", Some(error_kind::FILE_MISSING));
            m
        };
        let resolve = |lp: &str| Some(env.dir_path().join(lp));
        let local = "images/creator-example/high_res/example-image.jpg";

        // 常驻行：用内存里的 kind 与路径。
        let resident = plan_retry_one(&m, "asset-a", None, &resolve);
        assert_eq!(resident.route, RetryRoute::Registration);
        assert_eq!(resident.dest.as_deref(), Some(env.dest.as_path()));
        assert_eq!(plan_retry_one(&m, "asset-b", None, &resolve).route, RetryRoute::Download);
        assert_eq!(plan_retry_one(&m, "asset-c", None, &resolve).route, RetryRoute::Download, "文件丢失走下载路径");

        // 非驻留行：用数据库记录的 kind 和 local_path。
        let from_db = plan_retry_one(
            &m, "asset-z", Some(Ok((local.to_string(), Some(error_kind::REGISTRATION_FAILED.to_string())))), &resolve,
        );
        assert_eq!(from_db.route, RetryRoute::Registration);
        assert_eq!(from_db.dest, Some(env.dir_path().join(local)));
        let unroutable = plan_retry_one(&m, "asset-z", Some(Err("no such row".into())), &resolve);
        assert_eq!(unroutable, RetryPlan { route: RetryRoute::Download, dest: None }, "没有记录时交给下载路径报错");
    }

    /// R5 — clearing the recorded failure before re-queueing must not fail
    /// silently: `start_downloads` skips rows that still carry a
    /// `download_error`, so a swallowed error here would enqueue nothing while
    /// reporting success.
    #[test]
    fn clear_download_errors_reports_a_rejected_write_instead_of_pretending() {
        let env = Env::new("clear-errors");
        env.seed_asset(EXAMPLE_ASSET, EXAMPLE_CREATOR, "https://example.invalid/example-image.jpg");
        env.seed_asset("asset-example-2", EXAMPLE_CREATOR, "https://example.invalid/example-image-2.jpg");
        let conn = env.conn();
        conn.execute(
            "UPDATE assets SET download_error = 'HTTP 500', download_error_kind = 'transient'",
            [],
        ).unwrap();
        let ids = vec![EXAMPLE_ASSET.to_string(), "asset-example-2".to_string()];

        conn.execute_batch(
            "CREATE TRIGGER reject_clear BEFORE UPDATE OF download_error ON assets
             BEGIN SELECT RAISE(ABORT, 'test failure'); END;",
        ).unwrap();
        assert!(clear_download_errors(&conn, &ids).is_err(), "清错误失败必须报错");
        assert_ne!(env.recorded_failure(EXAMPLE_ASSET), (None, None), "失败时不得假装已清除");

        conn.execute_batch("DROP TRIGGER reject_clear").unwrap();
        clear_download_errors(&conn, &ids).unwrap();
        assert_eq!(env.recorded_failure(EXAMPLE_ASSET), (None, None));
        assert_eq!(env.recorded_failure("asset-example-2"), (None, None));
    }
}
