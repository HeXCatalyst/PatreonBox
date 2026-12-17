//! The portable file contains rows only. Never attach a supplied SQLite file,
//! execute its DDL or import its triggers, migration ledger or deleted pages.
use super::*;
use rusqlite::{
    params_from_iter,
    types::{Value as Sql, ValueRef},
};
use serde_json::Value;
use std::io::{BufRead, BufReader, BufWriter};

const TABLES: [&str; 6] = [
    "creators",
    "posts",
    "post_tags",
    "comments",
    "assets",
    "sync_runs",
];
pub(super) const SCHEMA: i64 = 18;
const ACTIVITY: &str = "reading_activity";
const PREFS: &[&str] = &[
    "view_preferences",
    "default_max_posts",
    "default_sync_mode",
    "download_timeout_secs",
    "theme",
    "language",
    "image_download_delay_enabled",
    "image_download_delay_ms",
    "image_download_jitter_enabled",
    "image_download_jitter_ms",
    "sidebar_width",
    "post_list_width",
    "downloadAssetTypes",
    "download_concurrency",
    "download_retries",
    "comment_fetch_concurrency",
    "layout_mode",
    "color_theme",
    "migration_verify_mode",
];

pub(super) fn portable(settings: &AppSettings) -> Result<Value> {
    let mut value = serde_json::to_value(settings)?;
    value
        .as_object_mut()
        .unwrap()
        .retain(|key, _| PREFS.contains(&key.as_str()));
    Ok(value)
}

pub(super) fn settings(
    current: &AppSettings,
    prefs: Value,
    apply: bool,
    media: &Path,
) -> Result<AppSettings> {
    let mut next = serde_json::to_value(current)?;
    let map = prefs.as_object().context("Invalid preferences")?;
    ensure!(
        map.len() == PREFS.len() && PREFS.iter().all(|k| map.contains_key(*k)),
        "Unexpected preferences"
    );
    for k in PREFS {
        next[*k] = prefs[*k].clone();
    }
    let mut result: AppSettings = serde_json::from_value(next)?;
    if !apply {
        result = current.clone();
    }
    ensure!(
        (1..=10).contains(&result.download_concurrency)
            && (1..=10).contains(&result.comment_fetch_concurrency)
            && result
                .image_download_delay_ms
                .checked_add(result.image_download_jitter_ms)
                .is_some(),
        "Invalid download preferences"
    );
    result.custom_images_dir = Some(media.to_str().context("Invalid destination")?.into());
    result.thumbs_backfilled = false;
    result.demo_mode = false;
    result.last_seen_sync_runs_at = String::new();
    Ok(result)
}

pub(super) fn schema(db: &Connection) -> Result<()> {
    let migrations = crate::library_migrations();
    ensure!(
        migrations.last().unwrap().version == SCHEMA,
        "Backup schema requires review"
    );
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA synchronous=FULL;")?;
    for migration in migrations {
        db.execute_batch(migration.sql)?;
    }
    db.execute_batch(
        "ALTER TABLE posts ADD COLUMN is_starred INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE posts ADD COLUMN min_cents_pledged_to_view INTEGER;",
    )?;
    Ok(())
}

pub(super) fn check(db: &Connection) -> Result<()> {
    ensure!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
        "Database integrity check failed"
    );
    ensure!(
        !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "Broken library relationships"
    );
    for table in TABLES {
        db.prepare(&format!("SELECT 1 FROM {table} LIMIT 1"))?;
    }
    Ok(())
}

pub(super) fn from_sql(v: ValueRef<'_>) -> Result<Value> {
    Ok(match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(n) => n.into(),
        ValueRef::Real(n) => n.into(),
        ValueRef::Text(t) => std::str::from_utf8(t)?.into(),
        ValueRef::Blob(_) => bail!("Unexpected binary field"),
    })
}
pub(super) fn to_sql(value: Value) -> Result<Sql> {
    Ok(match value {
        Value::Null => Sql::Null,
        Value::String(s) => Sql::Text(s),
        Value::Bool(b) => Sql::Integer(b as i64),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Sql::Integer(i)
            } else {
                Sql::Real(n.as_f64().context("Invalid number")?)
            }
        }
        _ => bail!("Invalid value"),
    })
}

fn columns(db: &Connection, table: &str) -> Result<Vec<String>> {
    let mut q = db.prepare("SELECT name FROM pragma_table_info(?) ORDER BY name")?;
    let rows = q.query_map([table], |r| r.get(0))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

// Each header describes one table, including empty tables. The key order is
// independent of when legacy installations added the two healed columns.
pub(super) fn export(db: &Connection, file: File, job: &Job, include_activity: bool) -> Result<()> {
    let canonical = Connection::open_in_memory()?;
    schema(&canonical)?;
    let mut out = BufWriter::new(file);
    for table in TABLES.into_iter().chain([ACTIVITY]) {
        let cols = columns(&canonical, table)?;
        ensure!(
            columns(db, table)? == cols,
            "Unsupported library schema ({table})"
        );
        serde_json::to_writer(&mut out, &(table, &cols))?;
        writeln!(out)?;
        if table == ACTIVITY && !include_activity {
            writeln!(out, "null")?;
            continue;
        }
        let mut q = db.prepare(&format!("SELECT {} FROM {table}", cols.join(",")))?;
        let mut rows = q.query([])?;
        while let Some(row) = rows.next()? {
            job.check()?;
            let mut values = Vec::with_capacity(cols.len());
            for (i, name) in cols.iter().enumerate() {
                let mut v = from_sql(row.get_ref(i)?)?;
                // Signed CDN links are temporary capabilities. A manual sync
                // refreshes them on the target, even for undownloaded rows.
                if table == "assets" && name == "source_url" {
                    v = Value::Null;
                }
                // Remote avatars would fetch on first paint. Refresh them on
                // the next user-initiated subscription sync.
                if table == "creators"
                    && name == "avatar_path"
                    && v.as_str().is_some_and(|s| s.contains("://"))
                {
                    v = Value::Null;
                }
                if matches!(name.as_str(), "download_error" | "error_message") {
                    if let Some(text) = v.as_str() {
                        if let Some((before, _)) = text.split_once('?') {
                            if before.contains("://") {
                                v = format!("{before} [query omitted]").into();
                            }
                        }
                    }
                }
                values.push(v);
            }
            serde_json::to_writer(&mut out, &values)?;
            writeln!(out)?;
        }
        writeln!(out, "null")?;
    }
    out.flush()?;
    out.get_ref().sync_all()?;
    Ok(())
}

pub(super) fn import(
    db: &mut Connection,
    file: File,
    job: &Job,
    live: &Path,
    version: i64,
) -> Result<()> {
    schema(db)?;
    // Only the local, already migrated installation supplies sqlx checksums.
    db.execute(
        "ATTACH DATABASE ? AS installed",
        [live.to_str().context("Invalid library path")?],
    )?;
    let ddl: String = db.query_row(
        "SELECT sql FROM installed.sqlite_master WHERE type='table' AND name='_sqlx_migrations'",
        [],
        |r| r.get(0),
    )?;
    db.execute_batch(&ddl)?;
    db.execute_batch(
        "INSERT INTO _sqlx_migrations SELECT * FROM installed._sqlx_migrations;
        DETACH DATABASE installed;",
    )?;
    let tx = db.transaction()?;
    let mut lines = BufReader::new(file).lines();
    // V17 has exactly the six original tables and no reading metadata.
    ensure!(matches!(version, 17 | SCHEMA), "Unsupported backup schema");
    for table in TABLES
        .into_iter()
        .chain((version == SCHEMA).then_some(ACTIVITY))
    {
        let cols = columns(&tx, table)?;
        let header: (String, Vec<String>) =
            serde_json::from_str(&lines.next().context("Incomplete library")??)?;
        ensure!(
            header.0 == table && header.1 == cols,
            "Invalid table or columns ({table})"
        );
        let mut insert = tx.prepare(&format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            cols.join(","),
            vec!["?"; cols.len()].join(",")
        ))?;
        loop {
            job.check()?;
            let Some(row) = serde_json::from_str::<Option<Vec<Value>>>(
                &lines.next().context("Incomplete records")??,
            )?
            else {
                break;
            };
            ensure!(row.len() == cols.len(), "Invalid {table} record");
            for (key, value) in cols.iter().zip(&row) {
                if key == "id" {
                    ensure!(
                        value.as_str().is_some_and(|s| !s.is_empty()),
                        "Invalid record ID"
                    );
                }
                if table == "assets" && key == "source_url" {
                    ensure!(value.is_null(), "Unexpected CDN credentials");
                }
            }
            insert.execute(params_from_iter(
                row.into_iter().map(to_sql).collect::<Result<Vec<_>>>()?,
            ))?;
        }
    }
    ensure!(lines.next().is_none(), "Trailing library data");
    ensure!(
        !tx.prepare(
            "SELECT 1 FROM reading_activity r JOIN assets a ON a.id=r.asset_id
        WHERE a.post_id <> r.post_id LIMIT 1"
        )?
        .exists([])?,
        "Invalid reading position"
    );
    tx.commit()?;
    check(db)
}

pub(super) fn counts(db: &Connection) -> Result<[u64; 6]> {
    let mut counts = [0; 6];
    for (i, table) in TABLES.iter().enumerate() {
        counts[i] = db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))?;
    }
    Ok(counts)
}

pub(super) fn registered(db: &Connection) -> Result<BTreeSet<String>> {
    let mut paths = BTreeSet::new();
    let mut stmt = db.prepare("SELECT local_path,downloaded_at IS NOT NULL FROM assets")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let raw: String = row.get(0)?;
        let rel = raw.strip_prefix("images/").unwrap_or(&raw);
        valid_relative(rel)?;
        if row.get::<_, bool>(1)? {
            paths.insert(rel.to_owned());
        }
    }
    Ok(paths)
}
