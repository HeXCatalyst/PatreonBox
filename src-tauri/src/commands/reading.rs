//! Read marks survive history deletion. Visits and resume positions share a
//! per-post row but each has its own clock and opt-in switch.
use super::{library, util::open_db, AppSettingsState};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ReadingSettings {
    pub auto_mark: bool,
    pub record_history: bool,
    pub save_position: bool,
    pub private_mode: bool,
    pub delay_seconds: u32,
    pub retention_days: u32,
    pub include_in_backup: bool,
}

impl Default for ReadingSettings {
    fn default() -> Self {
        Self {
            auto_mark: true,
            record_history: true,
            save_position: true,
            private_mode: false,
            delay_seconds: 5,
            retention_days: 90,
            include_in_backup: false,
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReadingAction {
    Visit {
        post_id: String,
        asset_id: Option<String>,
        image_number: u32,
        image_count: u32,
        scroll_percent: u8,
        finished: bool,
    },
    Mark {
        post_id: String,
        read: bool,
    },
    MarkCreator {
        creator_id: String,
        read: bool,
    },
    Forget {
        post_id: String,
    },
    Clear,
    Prune,
}

// Runs inside the library mutation barrier, including retention and bulk edits.
fn apply(
    db: &mut Connection,
    settings: &ReadingSettings,
    action: ReadingAction,
    now: i64,
) -> Result<()> {
    use ReadingAction::*;
    let tx = db.transaction()?;
    match action {
        Visit {
            post_id,
            asset_id,
            image_number,
            image_count,
            scroll_percent,
            finished,
        } => {
            if settings.private_mode {
                return Ok(());
            }
            ensure!(
                scroll_percent <= 100
                    && image_number <= image_count
                    && asset_id.is_some() == (image_number != 0),
                "Invalid reading progress"
            );
            if let Some(asset) = &asset_id {
                ensure!(tx.query_row("SELECT EXISTS(SELECT 1 FROM assets WHERE id=?1 AND post_id=?2 AND downloaded_at IS NOT NULL)",
                  params![asset, post_id], |r| r.get::<_, bool>(0))?, "Image unavailable");
            }
            if settings.record_history || settings.save_position {
                let save = settings.save_position;
                tx.execute(
                    "INSERT INTO reading_activity(post_id,visited_at,progress_at,asset_id,image_number,image_count,scroll_percent)
                     VALUES (?1,?2,?3,?4,?5,?6,?7)
                     ON CONFLICT(post_id) DO UPDATE SET
                        visited_at=COALESCE(excluded.visited_at,visited_at),
                        progress_at=COALESCE(excluded.progress_at,progress_at),
                        asset_id=CASE WHEN ?3 IS NULL THEN asset_id ELSE ?4 END,
                        image_number=CASE WHEN ?3 IS NULL THEN image_number ELSE ?5 END,
                        image_count=CASE WHEN ?3 IS NULL THEN image_count ELSE ?6 END,
                        scroll_percent=CASE WHEN ?3 IS NULL THEN scroll_percent ELSE ?7 END",
                    params![post_id,settings.record_history.then_some(now),save.then_some(now),
                        asset_id.filter(|_| save),if save {image_number} else {0},
                        if save {image_count} else {0},if save {scroll_percent} else {0}])?;
            }
            if settings.auto_mark && finished {
                tx.execute(
                    "UPDATE posts SET read_state='read' WHERE id=?1 AND read_state='unread'",
                    [&post_id],
                )?;
            }
        }
        Mark { .. } | MarkCreator { .. } => {
            let (key, value, read) = match action {
                Mark { post_id, read } => ("id", post_id, read),
                MarkCreator { creator_id, read } => ("creator_id", creator_id, read),
                _ => unreachable!(),
            };
            let scope = format!("{key}=?1 AND read_state IN ('unread','read')");
            if !read {
                let selected = format!("post_id IN (SELECT id FROM posts WHERE {scope})");
                tx.execute(
                    &format!(
                        "DELETE FROM reading_activity WHERE {selected} AND visited_at IS NULL"
                    ),
                    [&value],
                )?;
                tx.execute(
                    &format!(
                        "UPDATE reading_activity SET progress_at=NULL,asset_id=NULL,
                    image_number=0,image_count=0,scroll_percent=0 WHERE {selected}"
                    ),
                    [&value],
                )?;
            }
            tx.execute(
                &format!("UPDATE posts SET read_state=?2 WHERE {scope} AND read_state<>?2"),
                params![value, if read { "read" } else { "unread" }],
            )?;
        }
        Forget { post_id } => {
            tx.execute("DELETE FROM reading_activity WHERE post_id=?1", [post_id])?;
        }
        Clear => {
            tx.execute("DELETE FROM reading_activity", [])?;
        }
        Prune => {
            if settings.retention_days > 0 {
                let cutoff = now - i64::from(settings.retention_days) * 86_400_000;
                // Do not keep an expired visit alive with a new progress-only write, or vice versa.
                tx.execute(
                    "DELETE FROM reading_activity WHERE COALESCE(visited_at,0) < ?1
                            AND COALESCE(progress_at,0) < ?1",
                    [cutoff],
                )?;
                tx.execute(
                    "UPDATE reading_activity SET visited_at=NULL WHERE visited_at < ?1",
                    [cutoff],
                )?;
                tx.execute(
                    "UPDATE reading_activity SET progress_at=NULL,asset_id=NULL,
                            image_number=0,image_count=0,scroll_percent=0 WHERE progress_at < ?1",
                    [cutoff],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

#[tauri::command(async)]
pub fn update_reading(app: AppHandle, action: ReadingAction) -> Result<(), String> {
    let _permit = library::mutate(&app)?;
    let state = app.state::<AppSettingsState>();
    let settings = state.0.read().map_err(|_| "Settings unavailable")?;
    if settings.demo_mode {
        return Err("Demo library".into());
    }
    apply(
        &mut open_db(&app)?,
        &settings.reading,
        action,
        chrono::Utc::now().timestamp_millis(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{ReadingAction::*, *};
    const DAY: i64 = 86_400_000;
    fn sample() -> Connection {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys=ON;
            CREATE TABLE posts(id TEXT PRIMARY KEY,creator_id TEXT,read_state TEXT DEFAULT 'unread');
            CREATE TABLE assets(id TEXT PRIMARY KEY,post_id TEXT,downloaded_at TEXT);
            INSERT INTO posts(id,creator_id) VALUES ('p','c'),('q','c'),('other','another');
            INSERT INTO assets VALUES ('a','p','test'),('b','q','test');").unwrap();
        db.execute_batch(include_str!("../../migrations/00018_reading_activity.sql"))
            .unwrap();
        db
    }
    fn visit(finished: bool) -> ReadingAction {
        Visit {
            post_id: "p".into(),
            asset_id: Some("a".into()),
            image_number: 2,
            image_count: 2,
            scroll_percent: 30,
            finished,
        }
    }
    fn snapshot(db: &Connection) -> (i64, i64, i64, i64) {
        db.query_row(
            "SELECT (SELECT COUNT(*) FROM posts WHERE read_state='read'),
            COUNT(*),COUNT(visited_at),COUNT(progress_at) FROM reading_activity",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    }
    #[test]
    fn visit_upserts_and_forgetting_preserves_marks() -> Result<()> {
        let mut db = sample();
        let s = ReadingSettings::default();
        apply(&mut db, &s, visit(false), DAY)?;
        assert_eq!(snapshot(&db), (0, 1, 1, 1));
        apply(&mut db, &s, visit(true), DAY * 2)?;
        assert_eq!(snapshot(&db), (1, 1, 1, 1));
        apply(
            &mut db,
            &s,
            Forget {
                post_id: "p".into(),
            },
            DAY * 2,
        )?;
        assert_eq!(snapshot(&db), (1, 0, 0, 0));
        apply(&mut db, &s, visit(false), DAY * 3)?;
        apply(&mut db, &s, Clear, DAY * 3)?;
        assert_eq!(snapshot(&db), (1, 0, 0, 0));
        Ok(())
    }
    #[test]
    fn incognito_and_independent_retention() -> Result<()> {
        let mut db = sample();
        let mut s = ReadingSettings {
            private_mode: true,
            ..Default::default()
        };
        apply(&mut db, &s, visit(true), DAY)?;
        assert_eq!(snapshot(&db), (0, 0, 0, 0));
        s.private_mode = false;
        s.record_history = false;
        s.auto_mark = false;
        apply(&mut db, &s, visit(true), DAY)?;
        assert_eq!(snapshot(&db), (0, 1, 0, 1));
        s.record_history = true;
        s.save_position = false;
        apply(&mut db, &s, visit(true), DAY * 90)?;
        apply(&mut db, &s, Prune, DAY * 92)?;
        assert_eq!(snapshot(&db), (0, 1, 1, 0));
        apply(&mut db, &s, Prune, DAY * 181)?;
        assert_eq!(snapshot(&db), (0, 0, 0, 0));
        Ok(())
    }
    #[test]
    fn manual_and_bulk_marks_reset_only_the_selected_positions() -> Result<()> {
        let mut db = sample();
        let s = ReadingSettings::default();
        apply(
            &mut db,
            &s,
            MarkCreator {
                creator_id: "c".into(),
                read: true,
            },
            DAY,
        )?;
        assert_eq!(snapshot(&db), (2, 0, 0, 0));
        apply(&mut db, &s, visit(false), DAY)?;
        apply(
            &mut db,
            &s,
            Mark {
                post_id: "p".into(),
                read: false,
            },
            DAY,
        )?;
        assert_eq!(snapshot(&db), (1, 1, 1, 0));
        apply(
            &mut db,
            &s,
            MarkCreator {
                creator_id: "c".into(),
                read: false,
            },
            DAY,
        )?;
        assert_eq!(snapshot(&db), (0, 1, 1, 0));
        db.execute("DELETE FROM posts WHERE id='p'", [])?;
        assert_eq!(snapshot(&db), (0, 0, 0, 0));
        Ok(())
    }
    #[test]
    fn rejects_stale_and_cross_post_progress() {
        let mut db = sample();
        let s = ReadingSettings::default();
        db.execute("UPDATE assets SET post_id='q' WHERE id='a'", [])
            .unwrap();
        assert!(apply(&mut db, &s, visit(true), DAY).is_err());
        assert_eq!(snapshot(&db), (0, 0, 0, 0));
    }
}
