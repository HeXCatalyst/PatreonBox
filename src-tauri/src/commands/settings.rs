use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use super::util::open_db;

fn default_true() -> bool { true }
fn default_delay_ms() -> u32 { 300 }
fn default_jitter_ms() -> u32 { 150 }
fn default_sidebar_width() -> u32 { 256 }
fn default_post_list_width() -> u32 { 320 }
fn default_asset_types() -> DownloadAssetTypes { DownloadAssetTypes::default() }
fn default_language() -> String { "en".to_string() }
fn default_debug_output_mode() -> String { "none".to_string() }
fn default_migration_verify_mode() -> String { "size".to_string() }
fn default_download_concurrency() -> u32 { 3 }
fn default_download_retries() -> u32 { 2 }
fn default_comment_fetch_concurrency() -> u32 { 1 }
fn default_delete_mode() -> String { "trash".to_string() }
fn default_layout_mode() -> String { "workbench".to_string() }
fn default_color_theme() -> String { "nightwolf".to_string() }

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DownloadAssetTypes {
    #[serde(default = "default_true")]
    pub images: bool,
    #[serde(default = "default_true")]
    pub audio: bool,
    #[serde(default = "default_true")]
    pub attachments: bool,
}

impl Default for DownloadAssetTypes {
    fn default() -> Self {
        DownloadAssetTypes { images: true, audio: true, attachments: true }
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AppSettings {
    // Media grid, favourites, gallery and download monitor. Populated by the
    // main window at backup time and seeded once on a restored slot.
    #[serde(default)]
    pub view_preferences: Option<[Option<u16>;4]>,
    #[serde(default)]
    pub reading: super::reading::ReadingSettings,
    pub default_max_posts: u32,
    pub default_sync_mode: String,   // "normal" | "full"
    pub download_timeout_secs: u32,
    pub proxy_mode: String,          // "auto" | "manual" | "off"
    pub proxy_url: Option<String>,
    pub theme: String,               // "dark" | "light" | "system"
    #[serde(default = "default_language")]
    pub language: String,            // "zh" | "en"
    #[serde(default = "default_true")]
    pub image_download_delay_enabled: bool,
    #[serde(default = "default_delay_ms")]
    pub image_download_delay_ms: u32,
    #[serde(default)]
    pub image_download_jitter_enabled: bool,
    #[serde(default = "default_jitter_ms")]
    pub image_download_jitter_ms: u32,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u32,
    #[serde(default = "default_post_list_width")]
    pub post_list_width: u32,
    #[serde(default = "default_asset_types", rename = "downloadAssetTypes")]
    pub download_asset_types: DownloadAssetTypes,
    #[serde(default)]
    pub developer_mode_enabled: bool,
    #[serde(default)]
    pub perf_hud_enabled: bool,
    #[serde(default = "default_debug_output_mode")]
    pub debug_output_mode: String,   // "terminal" | "inherit" | "none"
    #[serde(default)]
    pub custom_images_dir: Option<String>,
    #[serde(default = "default_migration_verify_mode")]
    pub migration_verify_mode: String,  // "size" | "hash"
    #[serde(default)]
    pub demo_mode: bool,
    // Parallel downloads. Clamped to 1..=10 both in the settings UI and again in
    // the download manager, which re-reads it every scheduling pass — so a change
    // takes effect on the running queue without a restart.
    #[serde(default = "default_download_concurrency")]
    pub download_concurrency: u32,
    // Auto-retries for *transient* failures only (network blips, 5xx). Failures
    // recorded as permanent — an expired signed CDN link, a deleted file — are
    // never retried automatically regardless of this value.
    #[serde(default = "default_download_retries")]
    pub download_retries: u32,
    // How many posts the bulk comment fetch works on at once (1–10). The fetch
    // worker pool re-reads it at the start of each bulk run, so a change applies
    // to the next backfill without a restart. 1 keeps the original strictly
    // sequential behaviour.
    #[serde(default = "default_comment_fetch_concurrency")]
    pub comment_fetch_concurrency: u32,
    #[serde(default = "default_delete_mode")]
    pub delete_mode: String,            // "trash" (move to Trash) | "direct" (permanent)
    #[serde(default)]
    pub last_seen_sync_runs_at: String, // RFC3339 stamp; failed runs after it show the sidebar error dot
    #[serde(default = "default_layout_mode")]
    pub layout_mode: String,            // "classic" (3-pane) | "workbench" (rail + canvas + dock)
    #[serde(default = "default_color_theme")]
    pub color_theme: String,            // "default" | "reading-room" | "dhole" | "nightwolf" | "azure-fox"
    #[serde(default)]
    pub thumbs_backfilled: bool,        // set true once backfill has auto-run on first launch after upgrade
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            view_preferences: None,
            reading: Default::default(),
            default_max_posts: 9999,
            default_sync_mode: "normal".to_string(),
            download_timeout_secs: 60,
            proxy_mode: "auto".to_string(),
            proxy_url: None,
            theme: "dark".to_string(),
            language: "en".to_string(),
            image_download_delay_enabled: true,
            image_download_delay_ms: 300,
            image_download_jitter_enabled: false,
            image_download_jitter_ms: 150,
            sidebar_width: 256,
            post_list_width: 320,
            download_asset_types: DownloadAssetTypes::default(),
            developer_mode_enabled: false,
            perf_hud_enabled: false,
            debug_output_mode: "none".to_string(),
            custom_images_dir: None,
            migration_verify_mode: "size".to_string(),
            demo_mode: false,
            download_concurrency: 3,
            download_retries: 2,
            comment_fetch_concurrency: 1,
            delete_mode: "trash".to_string(),
            last_seen_sync_runs_at: String::new(),
            layout_mode: "workbench".to_string(),
            color_theme: "nightwolf".to_string(),
            thumbs_backfilled: false,
        }
    }
}

/// Managed state holding the current settings (kept in sync with settings.json).
pub struct AppSettingsState(pub std::sync::RwLock<AppSettings>);

impl AppSettingsState {
    pub(crate) fn update_at(
        &self,
        path: &std::path::Path,
        update: impl FnOnce(&mut AppSettings),
    ) -> Result<(), String> {
        // Serialize all writers, including sync notifications. A failed write
        // must leave both the live directory and the previous settings intact.
        let mut current = self.0.write().map_err(|e| e.to_string())?;
        let mut next = current.clone();
        update(&mut next);
        let parent = path.parent().ok_or("Missing settings directory")?;
        let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
        serde_json::to_writer_pretty(tmp.as_file_mut(), &next).map_err(|e| e.to_string())?;
        tmp.as_file().sync_all().map_err(|e| e.to_string())?;
        tmp.persist(path).map_err(|e| e.error.to_string())?;
        *current = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_migration_preserves_active_media_directory() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppSettingsState(std::sync::RwLock::new(AppSettings::default()));
        let path = dir.path().join("settings.json");
        state.update_at(&path, |s| s.custom_images_dir = Some("original".into())).unwrap();
        // A directory cannot be replaced by a settings file, even as root.
        assert!(state.update_at(dir.path(), |s| s.custom_images_dir = Some("target".into())).is_err());
        assert_eq!(state.0.read().unwrap().custom_images_dir.as_deref(), Some("original"));
        state.update_at(&path, |s| s.language = "zh".into()).unwrap();
        let saved: AppSettings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved.custom_images_dir.as_deref(), Some("original"));
        assert_eq!(saved.language, "zh");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[derive(Serialize)]
pub struct StorageUsage {
    pub db_bytes: u64,
    pub images_bytes: u64,
}

pub(super) fn settings_path(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(super::library::directory(app)
        .join("settings.json"))
}

fn dir_size(path: &std::path::Path) -> u64 {
    if !path.exists() { return 0; }
    std::fs::read_dir(path).ok()
        .map(|entries| {
            entries.filter_map(|e| e.ok())
                .map(|e| {
                    let p = e.path();
                    if p.is_dir() { dir_size(&p) }
                    else { std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0) }
                })
                .sum()
        })
        .unwrap_or(0)
}

// read_settings / write_settings / get_app_version touch no UI or window API —
// they are managed-state reads, a settings.json write and a package-info read —
// so they run on the blocking threadpool rather than inline on the main thread
// (`async` on a non-async fn = "sync_threadpool" in Tauri v2, no signature change).
#[tauri::command(async)]
pub fn read_settings(app: AppHandle) -> Result<AppSettings, String> {
    let state = app.state::<AppSettingsState>();
    let settings = state.0.read().map_err(|e| e.to_string())?.clone();
    Ok(settings)
}

/// Render size for an out-of-the-way scraper window.
///
/// A truly hidden (`.visible(false)`) WKWebView has its render loop suspended by
/// macOS, so Patreon's SPA never fires the API requests the scraper intercepts —
/// hiding silently breaks scraping. So the unobtrusive mode shows a *small*
/// window instead: visible enough to keep rendering (and scraping) reliably,
/// small enough to stay out of the way. It only has to be big enough for the SPA
/// to mount and fire its first request; pagination is driven by the scraper
/// swapping the cursor, not by what the window renders, so it needn't be large.
pub const SCRAPER_UNOBTRUSIVE_SIZE: (f64, f64) = (160.0, 120.0);

/// Opacity for the unobtrusive scraper window while it's scraping — nearly
/// see-through so it's barely noticeable, but not zero so it still visibly
/// exists. Restored to 1.0 when the window is grown for a login (a translucent
/// login page would be hard to read). Opacity doesn't affect rendering, so
/// unlike hiding it off-screen this can't throttle the scrape.
pub const SCRAPER_UNOBTRUSIVE_OPACITY: f64 = 0.15;

/// Set a scraper window's opacity (macOS `NSWindow.alphaValue`), which Tauri
/// exposes no wrapper for. Dispatched to the main thread because AppKit UI calls
/// off it are undefined behaviour; returns immediately and applies shortly after.
/// No-op off macOS — there's no equivalent, and the small unfocused window is
/// unobtrusive enough on its own.
#[cfg(target_os = "macos")]
pub fn set_scraper_opacity(app: &AppHandle, label: &str, alpha: f64) {
    use tauri::Manager;
    let app_for_closure = app.clone();
    let label = label.to_string();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app_for_closure.get_webview_window(&label) {
            if let Ok(ptr) = w.ns_window() {
                // ptr is the NSWindow; setAlphaValue: takes a CGFloat (== f64 on
                // 64-bit macOS). Safety: valid NSWindow pointer, called on the
                // main thread via run_on_main_thread above.
                unsafe {
                    let ns = ptr as *mut objc2::runtime::AnyObject;
                    let _: () = objc2::msg_send![&*ns, setAlphaValue: alpha];
                }
            }
        }
    });
}

#[cfg(not(target_os = "macos"))]
pub fn set_scraper_opacity(_app: &AppHandle, _label: &str, _alpha: f64) {}

/// Bottom-right corner (logical coordinates) for a `w`×`h` window on the primary
/// monitor, with a small margin — tucks the unobtrusive scraper window into the
/// corner rather than centering it over whatever the user is doing. Falls back to
/// a modest offset if the monitor can't be queried.
pub fn scraper_corner_pos(app: &AppHandle, w: f64, h: f64) -> (f64, f64) {
    const MARGIN: f64 = 24.0;
    if let Ok(Some(mon)) = app.primary_monitor() {
        let scale = mon.scale_factor();
        let sz = mon.size(); // physical pixels
        let mon_w = sz.width as f64 / scale;
        let mon_h = sz.height as f64 / scale;
        return ((mon_w - w - MARGIN).max(0.0), (mon_h - h - MARGIN).max(0.0));
    }
    (MARGIN, MARGIN)
}

/// Whether the scraper webview windows should run unobtrusively — a small,
/// unfocused window tucked in the corner (see `SCRAPER_UNOBTRUSIVE_SIZE`) rather
/// than a full, focused window centered on screen. Unobtrusive by default for
/// normal users, so an unattended sync doesn't take over the screen; the full
/// window is shown only in developer mode so a developer can watch the scrape. A
/// stuck scrape — e.g. Patreon demanding re-login — is surfaced by the caller
/// growing the window so the user can act.
pub fn scraper_windows_hidden(app: &AppHandle) -> bool {
    let state = app.state::<AppSettingsState>();
    let hidden = match state.0.read() {
        Ok(s) => !s.developer_mode_enabled,
        Err(_) => false, // on lock poisoning, fail open (visible) rather than hide silently
    };
    hidden
}

#[tauri::command(async)]
pub fn write_settings(app: AppHandle, mut settings: AppSettings) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    super::image_migration::check_not_migrating(&app)?;
    let state = app.state::<AppSettingsState>();
    state.update_at(&settings_path(&app)?, |current| {
        // These fields are maintained by backend commands, even if a frontend
        // settings snapshot was taken before migration or notification changes.
        settings.custom_images_dir = current.custom_images_dir.clone();
        settings.last_seen_sync_runs_at = current.last_seen_sync_runs_at.clone();
        settings.thumbs_backfilled = current.thumbs_backfilled;
        *current = settings;
    })
}

#[tauri::command]
pub async fn get_storage_usage(app: AppHandle) -> Result<StorageUsage, String> {
    // dir_size() recursively walks the images directory — on a HDD with 11k+
    // files that's a multi-second main-thread freeze every time Settings opens.
    // Run it on a blocking pool; app_data_dir()/images_dir() resolve fine off the
    // main thread (same pattern as the proactive thumbnail generation in
    // download_manager.rs). A non-async command would execute this body inline
    // on the main thread (Tauri v2 runs sync commands via `body_blocking`).
    tauri::async_runtime::spawn_blocking(move || {
        let base = super::library::directory(&app);
        let db_bytes = std::fs::metadata(base.join("patreonbox.db"))
            .map(|m| m.len()).unwrap_or(0);
        let images_bytes = dir_size(&super::file_ops::images_dir(&app)?);
        Ok(StorageUsage { db_bytes, images_bytes })
    })
    .await
    .map_err(|e| format!("storage usage task failed: {}", e))?
}

#[tauri::command(async)]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
pub async fn clear_all_data(app: AppHandle) -> Result<(), String> {
    let _permit = super::library::mutate(&app)?;
    // Full-table DELETEs + remove_dir_all over thousands of files would freeze
    // the UI on the main thread. Keep the library locked for the whole operation.
    tauri::async_runtime::spawn_blocking(move || {
        let lock = app.state::<super::image_migration::ImageMigrationLock>();
        let _guard = lock.exclusive()?;
        let conn = open_db(&app)?;
        // One transaction for all four DELETEs: a crash part-way through must not
        // leave a half-cleared library (posts gone but assets/sync rows still
        // there). The file work below stays OUTSIDE the transaction so SQLite's
        // write lock is never held across filesystem I/O.
        let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM posts", [])
            .map_err(|e| format!("DB error: {}", e))?;
        tx.execute("DELETE FROM assets", []).map_err(|e| format!("DB error: {}", e))?;
        tx.execute("DELETE FROM sync_runs", []).map_err(|e| format!("DB error: {}", e))?;
        tx.execute("DELETE FROM sync_checkpoints", []).map_err(|e| format!("DB error: {}", e))?;
        tx.commit().map_err(|e| e.to_string())?;
        let images_dir_path = super::file_ops::images_dir(&app)?;
        if images_dir_path.exists() {
            if let Err(e) = std::fs::remove_dir_all(&images_dir_path) {
                eprintln!("WARN: Could not remove images dir: {}", e);
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("clear all data task failed: {}", e))?
}
