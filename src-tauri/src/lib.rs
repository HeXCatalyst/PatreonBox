use tauri_plugin_sql::{Builder as SqlBuilder, Migration, MigrationKind};
mod commands;

// debug_output_mode: "terminal" (open a standalone Terminal.app tailing a log file),
// "none" (silence stderr entirely), or anything else (default: inherit — stderr flows
// wherever it already does, e.g. the terminal that launched `npm run tauri dev`).
#[cfg(unix)]
fn apply_debug_output_mode(mode: &str, app_data_dir: &std::path::Path) {
    use std::os::unix::io::AsRawFd;

    match mode {
        "terminal" => {
            let log_path = app_data_dir.join("debug.log");
            let file = std::fs::OpenOptions::new().create(true).write(true).truncate(true).open(&log_path);
            if let Ok(file) = file {
                unsafe { libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO); }
            }
            #[cfg(target_os = "macos")]
            {
                let script = format!("tell application \"Terminal\" to do script \"tail -f '{}'\"", log_path.display());
                let _ = std::process::Command::new("osascript").arg("-e").arg(script).spawn();
            }
        }
        "none" => {
            if let Ok(null) = std::fs::OpenOptions::new().write(true).open("/dev/null") {
                unsafe { libc::dup2(null.as_raw_fd(), libc::STDERR_FILENO); }
            }
        }
        _ => {}
    }
}

#[cfg(not(unix))]
fn apply_debug_output_mode(_mode: &str, _app_data_dir: &std::path::Path) {}

fn library_migrations() -> Vec<Migration> {
    vec![
        Migration {
            version: 1,
            description: "create_initial_tables",
            sql: include_str!("../migrations/00001_init.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 2,
            description: "add_downloaded_at_to_assets",
            sql: "ALTER TABLE assets ADD COLUMN downloaded_at TEXT;",
            kind: MigrationKind::Up,
        },
        Migration {
            version: 3,
            description: "add_subscription_type_and_is_subscribed",
            sql: "ALTER TABLE creators ADD COLUMN subscription_type TEXT; \
                  ALTER TABLE creators ADD COLUMN is_subscribed INTEGER NOT NULL DEFAULT 1;",
            kind: MigrationKind::Up,
        },
        Migration {
            version: 4,
            description: "add_sync_checkpoints",
            sql: "CREATE TABLE IF NOT EXISTS sync_checkpoints (
                    creator_id TEXT PRIMARY KEY,
                    cursor     TEXT NOT NULL,
                    posts_done INTEGER NOT NULL DEFAULT 0,
                    mode       TEXT NOT NULL,
                    created_at TEXT NOT NULL
                  );",
            kind: MigrationKind::Up,
        },
        Migration {
            version: 5,
            description: "add_creator_pinning",
            sql: "ALTER TABLE creators ADD COLUMN is_pinned INTEGER NOT NULL DEFAULT 0; \
                  ALTER TABLE creators ADD COLUMN pin_order INTEGER NOT NULL DEFAULT 0;",
            kind: MigrationKind::Up,
        },
        Migration {
            // An asset is uniquely one file within one post. Asset ids used to be
            // hashed from the (token-carrying) CDN URL, then later from post_id+
            // file_name — so rows synced under the old scheme and re-synced under
            // the new one landed with different ids and no longer deduped, leaving
            // a duplicate placeholder per image. Collapse those duplicates (keeping
            // the downloaded/newest row per post+filename) and enforce the natural
            // key with a UNIQUE index, so dedup no longer depends on the id scheme.
            version: 6,
            description: "dedupe_assets_and_unique_post_file",
            sql: "DELETE FROM assets \
                  WHERE id IN ( \
                    SELECT id FROM ( \
                      SELECT id, ROW_NUMBER() OVER ( \
                        PARTITION BY post_id, file_name \
                        ORDER BY (downloaded_at IS NOT NULL) DESC, updated_at DESC, created_at DESC \
                      ) AS rn FROM assets \
                    ) WHERE rn > 1 \
                  ); \
                  CREATE UNIQUE INDEX IF NOT EXISTS idx_assets_post_file ON assets(post_id, file_name);",
            kind: MigrationKind::Up,
        },
        Migration {
            // Records why a download failed, so the download manager can tell
            // "failed" apart from "not yet attempted": downloaded_at IS NULL AND
            // download_error IS NULL = queued; download_error IS NOT NULL = failed.
            version: 7,
            description: "add_download_error_to_assets",
            sql: "ALTER TABLE assets ADD COLUMN download_error TEXT;",
            kind: MigrationKind::Up,
        },
        Migration {
            // Post comments, fetched on-demand when a post is opened and cached
            // for offline reading. parent_id links replies to their top-level
            // comment (NULL = top-level).
            version: 8,
            description: "add_comments",
            sql: "CREATE TABLE IF NOT EXISTS comments (
                    id TEXT PRIMARY KEY,
                    post_id TEXT NOT NULL,
                    parent_id TEXT,
                    author_name TEXT,
                    author_id TEXT,
                    body TEXT,
                    published_at TEXT,
                    reply_count INTEGER NOT NULL DEFAULT 0,
                    fetched_at TEXT
                  );
                  CREATE INDEX IF NOT EXISTS idx_comments_post ON comments(post_id);",
            kind: MigrationKind::Up,
        },
        Migration {
            // Per-image favourites. A timestamp rather than a flag so the
            // favourites view can sort by when it was favourited (NULL = not).
            version: 9,
            description: "add_favorited_at_to_assets",
            sql: "ALTER TABLE assets ADD COLUMN favorited_at TEXT;
                  CREATE INDEX IF NOT EXISTS idx_assets_favorited ON assets(favorited_at);",
            kind: MigrationKind::Up,
        },
        Migration {
            // 'transient' (network blip, 5xx — worth retrying) vs 'permanent'
            // (401/403/404/410 — an expired signed CDN link or a deleted file,
            // which will fail identically no matter how often we retry).
            // start_downloads clears only the transient ones, so a creator with
            // hundreds of expired links no longer re-queues them on every click.
            // Existing rows stay NULL and are treated as transient, preserving
            // today's retry-everything behaviour for already-recorded failures.
            version: 10,
            description: "add_download_error_kind_to_assets",
            sql: "ALTER TABLE assets ADD COLUMN download_error_kind TEXT;",
            kind: MigrationKind::Up,
        },
        Migration {
            // Every per-creator query (post list, media wall, post counts,
            // retry-all) filters or groups by posts.creator_id; without this the
            // COUNT(*) in getCreators() alone scans the whole posts table on
            // every refresh, and it refreshes on each sync/delete/clear.
            version: 11,
            description: "add_posts_creator_index",
            sql: "CREATE INDEX IF NOT EXISTS idx_posts_creator ON posts(creator_id);
                  CREATE INDEX IF NOT EXISTS idx_assets_post ON assets(post_id);",
            kind: MigrationKind::Up,
        },
        Migration {
            // Marks a comment written by the post's creator, so the UI can badge
            // it the way Patreon's own site does. Derived at fetch time from the
            // campaign's `creator` relationship, which the comments API already
            // returns in `included` — creators.external_id can't be used for
            // this, as that's a campaign id while comment author_id is a user id.
            version: 12,
            description: "add_is_author_to_comments",
            sql: "ALTER TABLE comments ADD COLUMN is_author INTEGER NOT NULL DEFAULT 0;",
            kind: MigrationKind::Up,
        },
        Migration {
            // The commenter's public profile URL, so their name can link out.
            // Taken from the user object's `url` attribute rather than the
            // relationship's `links.related`, which points at the API endpoint.
            version: 13,
            description: "add_author_url_to_comments",
            sql: "ALTER TABLE comments ADD COLUMN author_url TEXT;",
            kind: MigrationKind::Up,
        },
        Migration {
            // Persistent log of every image-directory migration: when it
            // started/finished, source→target paths, file/byte counts, verify
            // mode, and final status (success/failed/rolled_back). Lets the user
            // audit past migrations from Settings → 迁移记录, and lets a crash
            // mid-migration leave a trace of how far the copy got. Safe as a
            // CREATE TABLE IF NOT EXISTS — no ALTER TABLE, so the "ADD COLUMN
            // IF NOT EXISTS doesn't exist in SQLite" problem that blocked
            // putting posts.min_cents_pledged_to_view into a real migration
            // (see schemaHeal.ts) doesn't apply here.
            version: 14,
            description: "add_image_migrations_log",
            sql: "CREATE TABLE IF NOT EXISTS image_migrations (
                    id           INTEGER PRIMARY KEY AUTOINCREMENT,
                    started_at   TEXT NOT NULL,
                    finished_at  TEXT,
                    source_dir   TEXT NOT NULL,
                    target_dir   TEXT NOT NULL,
                    is_restore   INTEGER NOT NULL DEFAULT 0,
                    file_count   INTEGER,
                    total_bytes  INTEGER,
                    copied_bytes INTEGER,
                    verify_mode  TEXT NOT NULL,
                    status       TEXT NOT NULL,
                    error        TEXT
                  );
                  CREATE INDEX IF NOT EXISTS idx_image_migrations_started ON image_migrations(started_at);",
            kind: MigrationKind::Up,
        },
        Migration {
            // P1-10 index gaps. The per-creator post list (getPosts) orders by
            // published_at DESC filtered by creator_id; without a composite
            // index the planner scans + sorts every call. The single-column
            // idx_posts_creator_id (v1) / idx_posts_creator (v11) can't help with
            // the sort, so this composite makes both the filter and the ORDER BY
            // a single index walk. The sync_runs index covers
            // get_unseen_failed_count's WHERE status='failed' AND started_at > ?
            // — previously only idx_sync_runs_source_key existed.
            //
            // NOTE: posts.is_starred / min_cents_pledged_to_view columns are
            // added by the frontend's schemaHeal.ts (SQLite has no ADD COLUMN IF
            // NOT EXISTS, so they can't be in a migration). Their indexes are
            // also added there, after the columns exist.
            version: 15,
            description: "add_perf_indexes",
            sql: "CREATE INDEX IF NOT EXISTS idx_posts_creator_date \
                  ON posts(creator_id, published_at DESC); \
                  CREATE INDEX IF NOT EXISTS idx_sync_runs_status_started \
                  ON sync_runs(status, started_at);",
            kind: MigrationKind::Up,
        },
        Migration {
            version: 16,
            description: "add_comment_fetch_state",
            sql: include_str!("../migrations/00016_comment_fetch_state.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 17,
            description: "cascade_post_comment_cleanup",
            sql: include_str!("../migrations/00017_comment_ownership.sql"),
            kind: MigrationKind::Up,
        },
        Migration {
            version: 18,
            description: "reading_activity",
            sql: include_str!("../migrations/00018_reading_activity.sql"),
            kind: MigrationKind::Up,
        },
    ]
}

fn app_context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let migrations = library_migrations();

    let mut context = app_context();
    let base = dirs::data_dir().expect("Application data directory unavailable").join(&context.config().identifier);
    let layout = commands::library::Layout::boot(base).expect("Cannot open library safely");
    let db_url = layout.url.clone();
    context.config_mut().plugins.0.insert("sql".into(), serde_json::json!({"preload":[db_url]}));

    tauri::Builder::default()
        .manage(layout)
        .manage(commands::library::Gate::default())
        .setup(|app| {
            use tauri::Manager;
            let app_data_dir = app.path().app_data_dir().expect("failed to get app data dir");
            let library_dir = commands::library::directory(app.handle());
            std::fs::create_dir_all(&app_data_dir).unwrap_or_default();

            eprintln!("DEBUG: App data dir = {:?}", app_data_dir);

            // Load persisted settings (fall back to defaults if file missing/corrupt)
            let settings = {
                let path = library_dir.join("settings.json");
                std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
                    .unwrap_or_else(commands::settings::AppSettings::default)
            };

            // Ensure the active images directory exists: the default
            // app_data_dir/images, or the user's custom_images_dir if a
            // migration has already relocated it.
            let images_dir = settings.custom_images_dir.clone()
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| library_dir.join("images"));
            std::fs::create_dir_all(&images_dir).unwrap_or_default();
            app.asset_protocol_scope().allow_directory(&images_dir, true)?;

            // debug_output_mode only takes effect while developer mode is on; when
            // it's off, output behaves as the default ("inherit") regardless of the
            // stored mode — so the user's mode choice is preserved across toggles
            // without leaking a standalone-terminal/silenced state into normal use.
            let effective_debug_mode = if settings.developer_mode_enabled {
                settings.debug_output_mode.as_str()
            } else {
                "inherit"
            };
            apply_debug_output_mode(effective_debug_mode, &app_data_dir);
            // Capture the flag BEFORE manage() moves settings — the one-shot
            // auto-backfill runs on the first launch after upgrade (existing
            // settings.json files lack this field and deserialize to false thanks
            // to #[serde(default)]), then we mark it set immediately so a crash
            // mid-backfill re-runs on next launch (safe — idempotent, skips
            // existing thumbs) rather than silently skipping the work.
            let needs_thumb_backfill = !settings.thumbs_backfilled && !app.state::<commands::library::Layout>().testing();
            app.manage(commands::AppSettingsState(std::sync::RwLock::new(settings)));

            // Load persisted account info (None if file missing/corrupt = logged out)
            let account_info = {
                let path = library_dir.join("account.json");
                std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|s| serde_json::from_str(&s).ok())
            };
            app.manage(commands::AccountInfoState(std::sync::RwLock::new(account_info)));

            // The SQL plugin preloads the library and runs migrations before setup.
            // Reap any orphaned 'running' image-migration record left by a
            // process that died mid-migration (the migration lock is process-
            // wide, so no live migration can survive a restart). Best-effort:
            // the history table may be unavailable if the disk is offline.
            commands::migration_history::cleanup_orphan_runs(app.handle());

            // Upgrade the FTS search index to the current trigger form if an older
            // version is present (one-time rebuild; a no-op — six sqlite_master
            // reads — once current). Fresh DBs are skipped: the index is created lazily
            // on the first search. Best-effort: on failure, search falls back to LIKE
            // and the frontend can repair the index via refresh_search_index.
            {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(e) = commands::search::upgrade_search_index_if_present(&handle) {
                        eprintln!("[search] startup index upgrade failed (will retry on next search): {e}");
                    }
                });
            }

            if needs_thumb_backfill {
                // Mark the flag set NOW (task STARTED), not when it finishes — a
                // crash mid-backfill re-runs on next launch, which is safe
                // (idempotent, skips existing thumbs). Persist immediately so
                // the flag survives even if backfill is still in flight.
                if let Some(state) = app.try_state::<commands::AppSettingsState>() {
                    let _ = state.update_at(&library_dir.join("settings.json"), |s| {
                        s.thumbs_backfilled = true;
                    });
                }
                let _ = commands::thumbnails::backfill_thumbnails(app.handle().clone());
            }

            Ok(())
        })
        .manage(commands::ScrapedSubscriptionsState(std::sync::Mutex::new(None)))
        .manage(commands::ScrapedPostsRawState(std::sync::Mutex::new(None)))
        .manage(commands::ScrapeProgressTick(std::sync::atomic::AtomicU64::new(0)))
        .manage(commands::comments::PostCommentsRawState(std::sync::Mutex::new(None)))
        .manage(commands::comments::BulkCommentsState::default())
        .manage(commands::perf::SysState(std::sync::Mutex::new(sysinfo::System::new())))
        .manage(commands::ImageDownloadCancelFlag(
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false))
        ))
        .manage(commands::ImageMigrationLock::default())
        .manage(commands::DownloadManagerState::new())
        .plugin(SqlBuilder::default().add_migrations(&db_url, migrations).build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            commands::library::library_query,
            commands::reading::update_reading,
            commands::library::library_status,
            commands::library::preview_library_transfer,
            commands::library::run_library_transfer,
            commands::library::cancel_library_transfer,
            commands::library::restart_library,
            commands::library::confirm_library,
            commands::file_ops::resolve_app_data_dir,
            commands::file_ops::resolve_images_dir,
            commands::file_ops::ensure_demo_assets_on_disk,
            commands::file_ops::save_asset_to_downloads,
            commands::file_ops::open_asset_in_system,
            commands::file_ops::delete_downloaded_assets,
            commands::file_ops::clear_creator_data,
            commands::file_ops::delete_creator,
            commands::logging::log_sync_error,
            commands::auth::open_auth_webview,
            commands::auth::trigger_login_success,
            commands::scraping::scrape_creator_posts,
            commands::scraping::report_scraped_posts_progress,
            commands::scraping::report_scraped_post_page,
            commands::scraping::report_scraped_posts_raw,
            commands::scraping::get_sync_checkpoint,
            commands::scraping::clear_sync_checkpoint,
            commands::scraping::cancel_image_download,
            commands::scraping::close_post_sync_window,
            commands::subscriptions::scrape_subscriptions,
            commands::subscriptions::report_scraped_subscriptions,
            commands::subscriptions::save_scraped_to_db,
            commands::subscriptions::set_creator_pinned,
            commands::subscriptions::reorder_pinned_creators,
            commands::settings::read_settings,
            commands::settings::write_settings,
            commands::settings::get_storage_usage,
            commands::settings::get_app_version,
            commands::settings::clear_all_data,
            commands::image_migration::migrate_images_dir,
            commands::migration_history::get_migration_history,
            commands::migration_history::get_last_migration,
            commands::migration_history::clear_migration_history,
            commands::account::report_account_info,
            commands::account::get_account_info,
            commands::account::logout,
            commands::self_check::run_self_check,
            commands::download_manager::start_downloads,
            commands::download_manager::get_download_state,
            commands::download_manager::get_download_summary,
            commands::download_manager::pause_downloads,
            commands::download_manager::resume_downloads,
            commands::download_manager::cancel_download,
            commands::download_manager::cancel_all_downloads,
            commands::download_manager::retry_download,
            commands::download_manager::retry_all_failed,
            // Recorded-failure count, so the Downloads page can offer "retry all
            // failed" even when the in-memory queue is empty (a failure left by a
            // previous run has no resident row).
            commands::download_manager::count_recorded_failures,
            commands::download_manager::clear_completed_downloads,
            commands::thumbnails::ensure_thumbnail,
            commands::thumbnails::backfill_thumbnails,
            commands::sync_history::get_sync_runs,
            commands::sync_history::clear_sync_runs,
            commands::comments::fetch_post_comments,
            commands::comments::report_post_comments,
            commands::comments::report_bulk_comments,
            commands::comments::fetch_comments_for_posts,
            commands::perf::process_stats,
            commands::perf::disk_io_stats,
            commands::sync_history::get_unseen_failed_count,
            commands::sync_history::mark_sync_runs_seen,
            commands::search::search_posts,
            commands::search::rebuild_search_index,
            commands::search::refresh_search_index,
        ])
        .run(context)
        .expect("error while running tauri application");
}

#[cfg(test)]
mod permission_tests {
    use tauri::ipc::Origin;

    #[test]
    fn only_local_main_can_access_the_library_and_each_remote_window_can_only_report_its_data() {
        let mut context = super::app_context();
        let acl = context.runtime_authority_mut();
        let patreon = Origin::Remote { url: "https://www.patreon.com/home".parse().unwrap() };
        let other = Origin::Remote { url: "https://example.invalid/".parse().unwrap() };
        let allowed = |label: &str, cmd: &str, origin: &Origin| {
            acl.resolve_access(cmd, label, label, origin).is_some()
        };
        let windows = [
            ("auth-window", "report_account_info"),
            ("auth-window", "trigger_login_success"),
            ("subscription-scraper", "report_scraped_subscriptions"),
            ("post-scraper", "report_scraped_posts_progress"),
            ("post-scraper", "report_scraped_post_page"),
            ("post-scraper", "report_scraped_posts_raw"),
            ("single-comment-scraper", "report_post_comments"),
            ("comment-scraper", "report_bulk_comments"),
        ];
        // Only the preloaded library is needed. No webview should open a new database.
        assert!(!allowed("main", "plugin:sql|load", &Origin::Local));
        assert!(!allowed("main", "plugin:sql|execute", &Origin::Local));
        assert!(!allowed("main", "plugin:sql|select", &Origin::Local));
        for (window, report) in windows {
            assert!(!allowed(window, "plugin:sql|load", &patreon));
            for cmd in ["library_query", "run_library_transfer", "confirm_library", "restart_library",
                        "plugin:dialog|open", "clear_all_data", "read_settings", "write_settings",
                        "migrate_images_dir", "delete_downloaded_assets", "open_asset_in_system"] {
                assert!(!allowed(window, cmd, &patreon), "{window} must not have {cmd}");
                assert!(!allowed("main", cmd, &patreon));
                assert!(allowed("main", cmd, &Origin::Local), "missing local {cmd}");
            }
            assert!(allowed(window, report, &patreon), "missing {report}");
            assert!(!allowed(window, report, &other));
            assert!(!allowed(window, report, &Origin::Local));
            for (other_window, cmd) in windows {
                assert_eq!(allowed(window, cmd, &patreon), window == other_window);
            }
        }
    }
}
