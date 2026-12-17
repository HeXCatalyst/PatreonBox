use super::*;

struct Sample {
    temp: tempfile::TempDir,
    base: PathBuf,
    layout: Layout,
    settings: AppSettings,
}
impl Sample {
    fn new() -> Result<Self> {
        let temp = tempfile::tempdir()?;
        let base = temp.path().join("device-a");
        let layout = Layout::boot(base.clone())?;
        let db = Connection::open(base.join(DB))?;
        data::schema(&db)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE _sqlx_migrations(version INTEGER);
            INSERT INTO _sqlx_migrations VALUES(18);
            INSERT INTO creators(id,source_key,name,is_pinned,created_at,updated_at) VALUES('c','source','Example',1,'a','b');
            INSERT INTO posts(id,creator_id,source_key,title,content_raw,read_state,is_starred,created_at,updated_at,comments_fetched_at)
                VALUES('p','c','source','Test','Offline body','read',1,'a','b','fetched');
            INSERT INTO comments(id,post_id,body) VALUES('reply','p','Cached comment');
            INSERT INTO post_tags VALUES('p','sample');
            INSERT INTO sync_runs(id,source_key,status,started_at) VALUES('run','c','success','yesterday');
            INSERT INTO sync_checkpoints VALUES('c','PRIVATE_CURSOR',2,'full','today');
            INSERT INTO assets(id,post_id,local_path,file_name,created_at,updated_at,downloaded_at,favorited_at,download_error,source_url)
              VALUES('a','p','images/c/high_res/a.jpg','a.jpg','a','b','y','fav',NULL,'https://example.invalid/?PRIVATE_LINK'),
                    ('b','p','images/c/high_res/lost.jpg','lost.jpg','a','b','y',NULL,NULL,NULL),
                    ('d','p','images/c/high_res/audio.mp3','audio.mp3','a','b',NULL,NULL,'registration failed',NULL);")?;
        let root = base.join("images");
        for f in [
            "c/high_res/a.jpg",
            "c/high_res/orphan.pdf",
            "c/high_res/audio.mp3",
            "c/thumb/a.webp",
            "c/high_res/a.jpg.part",
            "__demo__/foo",
        ] {
            let path = root.join(f);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, format!("bytes-{f}"))?;
        }
        let settings = AppSettings {
            language: "zh".into(),
            proxy_url: Some("PRIVATE_PROXY".into()),
            ..Default::default()
        };
        fs::write(base.join("settings.json"), serde_json::to_vec(&settings)?)?;
        fs::write(base.join("account.json"), "PRIVATE_ACCOUNT")?;
        fs::create_dir(temp.path().join("backups"))?;
        fs::create_dir(temp.path().join("empty"))?;
        Ok(Self {
            temp,
            base,
            layout,
            settings,
        })
    }
    fn request(&self, source: Option<PathBuf>) -> Request {
        let restore = source.is_some();
        Request {
            mode: if restore { Mode::Restore } else { Mode::Backup },
            source,
            destination: Some(
                self.temp
                    .path()
                    .join(if restore { "empty" } else { "backups" }),
            ),
            previous: None,
            preferences: true,
            token: None,
            view_preferences: None,
        }
    }
    fn backup(&self) -> Result<PathBuf> {
        let plan = transfer::run(
            &self.layout,
            &self.settings,
            &self.request(None),
            &Job::default(),
        )?;
        assert_eq!(plan.missing, ["c/high_res/lost.jpg"]);
        assert_eq!(
            plan.unregistered,
            ["c/high_res/audio.mp3", "c/high_res/orphan.pdf"]
        );
        Ok(plan.target)
    }
    fn reboot(mut self) -> Result<Self> {
        drop(self.layout);
        self.layout = Layout::boot(self.base.clone())?;
        Ok(self)
    }
}

#[test]
fn round_trip_restores_relationships_preferences_and_files_then_switches_back() -> Result<()> {
    for preferences in [true, false] {
        let s = Sample::new()?;
        let live = Connection::open(s.base.join(DB))?;
        live.execute_batch("PRAGMA wal_autocheckpoint=0;UPDATE posts SET title='WAL record';")?;
        let backup = s.backup()?;
        for name in ["library.jsonl", "preferences.json", "manifest.json"] {
            let text = fs::read_to_string(backup.join(name))?;
            assert!(
                !text.contains("PRIVATE_")
                    && !text.contains("proxy_url")
                    && !text.contains("custom_images_dir")
            );
        }
        assert!(!backup.join("media/c/thumb").exists() && !backup.join("media/__demo__").exists());
        assert!(!backup.join("media/c/high_res/a.jpg.part").exists());
        assert!(s.base.join("images/c/high_res/a.jpg.part").exists());
        live.execute("UPDATE posts SET title='After backup'", [])?;
        drop(live);
        let mut request = s.request(Some(backup.clone()));
        request.preferences = preferences;
        let local = AppSettings {
            proxy_url: Some("target".into()),
            ..Default::default()
        };
        let planned = transfer::run(&s.layout, &local, &request, &Job::default())?;
        assert_eq!(s.layout.dir, s.base);
        s.layout.arm_restart()?;
        fs::rename(backup, s.temp.path().join("disconnected"))?;
        fs::rename(s.base.join("images"), s.base.join("offline"))?;
        let s = s.reboot()?;
        assert_ne!(s.layout.dir, s.base);
        let dir = &s.layout.dir;
        let saved: AppSettings = serde_json::from_slice(&fs::read(dir.join("settings.json"))?)?;
        assert_eq!(saved.language, if preferences { "zh" } else { "en" });
        assert_eq!(saved.proxy_url, local.proxy_url);
        let db = read_db(&dir.join(DB))?;
        assert!(db.prepare("SELECT 1 FROM creators c JOIN posts p ON p.creator_id=c.id JOIN comments m ON m.post_id=p.id
             JOIN assets a ON a.post_id=p.id JOIN post_tags t ON t.post_id=p.id JOIN sync_runs r ON r.source_key=c.id
             WHERE c.is_pinned=1 AND p.title='WAL record' AND p.content_raw='Offline body' AND p.read_state='read'
             AND p.is_starred=1 AND p.comments_fetched_at='fetched' AND m.body='Cached comment' AND a.favorited_at='fav'
             AND t.tag='sample' AND r.status='success'")?.exists([])?);
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM assets WHERE downloaded_at IS NOT NULL",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        assert!(db.prepare("SELECT 1 FROM assets WHERE id='d' AND download_error='registration failed' AND downloaded_at IS NULL")?.exists([])?);
        assert_eq!(
            fs::read(planned.target.join("c/high_res/a.jpg"))?,
            b"bytes-c/high_res/a.jpg"
        );
        drop(db);
        s.layout.confirm()?;
        let s = s.reboot()?;
        assert_ne!(s.layout.dir, s.base);
        fs::rename(s.base.join("offline"), s.base.join("images"))?;
        request.mode = Mode::Rollback;
        request.previous = Some("".into());
        transfer::run(&s.layout, &local, &request, &Job::default())?;
        s.layout.arm_restart()?;
        let s = s.reboot()?;
        s.layout.confirm()?;
        assert_eq!(s.layout.dir, s.base);
        assert!(read_db(&s.base.join(DB))?
            .prepare("SELECT 1 FROM posts WHERE title='After backup'")?
            .exists([])?);
        assert!(planned.target.join("c/high_res/orphan.pdf").is_file());
    }
    Ok(())
}

#[test]
fn rejects_corrupt_backup_and_lists_bad_media_without_switching() -> Result<()> {
    for name in [
        "manifest.json",
        "preferences.json",
        "library.jsonl",
        "media/c/high_res/a.jpg",
    ] {
        let s = Sample::new()?;
        let b = s.backup()?;
        fs::write(b.join(name), "broken")?;
        if name.starts_with("media/") {
            fs::remove_file(b.join("media/c/high_res/audio.mp3"))?;
        }
        let req = s.request(Some(b.clone()));
        let err = transfer::run(&s.layout, &s.settings, &req, &Job::default())
            .err()
            .context("Unexpected success")?;
        if name.starts_with("media/") {
            assert!(err.to_string().contains("a.jpg") && err.to_string().contains("audio.mp3"));
        }
        assert!(b.exists() && s.layout.snapshot()?.pending.is_none());
        assert_eq!(fs::read_dir(req.destination.unwrap())?.count(), 0);
        assert_eq!(s.layout.dir, s.base);
    }
    Ok(())
}

#[test]
fn crash_before_confirm_recovers_old_library_but_never_deletes_a_completed_backup() -> Result<()> {
    let s = Sample::new()?;
    let b = s.backup()?;
    let req = s.request(Some(b.clone()));
    let planned = transfer::run(&s.layout, &s.settings, &req, &Job::default())?;
    s.layout.arm_restart()?;
    let s = s.reboot()?;
    assert_ne!(s.layout.dir, s.base);
    let s = s.reboot()?;
    assert_eq!(s.layout.dir, s.base);
    assert!(b.join("manifest.json").exists() && !planned.target.exists());
    assert!(s.layout.notice.is_some());
    Ok(())
}

#[test]
fn cancellation_and_unsafe_destinations_leave_the_library_untouched() -> Result<()> {
    let s = Sample::new()?;
    let job = Job::default();
    job.cancel.store(true, Ordering::Release);
    assert!(transfer::run(&s.layout, &s.settings, &s.request(None), &job).is_err());
    let mut r = s.request(None);
    r.destination = Some(s.base.join("images"));
    assert!(transfer::plan(&s.layout, &r, &Job::default()).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(s.base.join("account.json"), s.base.join("images/c/link"))?;
        assert!(s.backup().is_err());
    }
    Ok(())
}

#[test]
fn simulated_interruption_removes_only_created_files() -> Result<()> {
    let s = Sample::new()?;
    let target = s.temp.path().join("partial");
    let p = Pending {
        mode: Mode::Backup,
        id: "1111111111111111".into(),
        target: target.clone(),
        phase: Phase::Copying,
    };
    let mut st = s.layout.snapshot()?;
    st.pending = Some(p.clone());
    s.layout.publish(st)?;
    let mut out = Output::create(&s.base, &p)?;
    out.file("media/incomplete")?.write_all(b"partial")?;
    fs::write(target.join("other"), "untouched")?;
    drop(out);
    let s = s.reboot()?;
    assert!(s.layout.notice.unwrap().contains("Cleanup incomplete"));
    assert!(target.join("other").exists() && !target.join("media").exists());
    Ok(())
}

#[test]
fn unexpected_exit_before_restart_does_not_apply_prepared_switch() -> Result<()> {
    let s = Sample::new()?;
    let b = s.backup()?;
    let request = s.request(Some(b.clone()));
    let target = transfer::run(&s.layout, &s.settings, &request, &Job::default())?.target;
    let s = s.reboot()?;
    assert!(s.layout.notice.is_some() && !target.exists());
    assert_eq!(s.layout.dir, s.base);
    assert!(b.join("manifest.json").exists());
    Ok(())
}

#[test]
fn damaged_staged_copy_falls_back_and_missing_active_database_is_never_recreated() -> Result<()> {
    let s = Sample::new()?;
    let b = s.backup()?;
    let request = s.request(Some(b));
    let plan = transfer::run(&s.layout, &s.settings, &request, &Job::default())?;
    s.layout.arm_restart()?;
    fs::write(plan.target.join("c/high_res/a.jpg"), b"changed")?;
    let s = s.reboot()?;
    assert!(s.layout.notice.as_ref().unwrap().contains("a.jpg"));
    assert_eq!(s.layout.dir, s.base);
    let db = s.base.join(DB);
    fs::rename(&db, s.base.join("disconnected"))?;
    drop(s.layout);
    assert!(Layout::boot(s.base.clone()).is_err());
    assert!(!db.exists());
    Ok(())
}

#[test]
fn even_resealed_unknown_formats_unsafe_paths_and_invalid_records_are_rejected() -> Result<()> {
    for fault in ["version", "structure", "traversal", "corrupt", "space"] {
        let s = Sample::new()?;
        let b = s.backup()?;
        let path = b.join("manifest.json");
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&path)?)?;
        match fault {
            "version" => v["format"] = 99.into(),
            "structure" => v["schema"] = 999.into(),
            "traversal" => v["files"]["../elsewhere"] = v["files"]["c/high_res/a.jpg"].clone(),
            "space" => v["records"]["bytes"] = u64::MAX.into(),
            _ => {
                let bad = b"invalid library";
                fs::write(b.join("library.jsonl"), bad)?;
                v["records"]["bytes"] = bad.len().into();
                v["records"]["sha256"] = format!("{:x}", Sha256::digest(bad)).into();
            }
        }
        let data = serde_json::to_vec(&v)?;
        fs::write(&path, &data)?;
        fs::write(
            b.join("manifest.sha256"),
            format!("{:x}", Sha256::digest(&data)),
        )?;
        let r = s.request(Some(b));
        let err = transfer::run(&s.layout, &s.settings, &r, &Job::default())
            .err()
            .context("Accepted bad backup")?;
        if fault == "space" {
            assert!(err.to_string().contains("Insufficient"));
        }
        assert!(s.layout.snapshot()?.pending.is_none());
        assert_eq!(fs::read_dir(r.destination.unwrap())?.count(), 0);
        assert_eq!(s.layout.dir, s.base);
    }
    Ok(())
}

#[test]
fn reading_backup_is_opt_in_and_previous_six_table_backups_still_restore() -> Result<()> {
    for (legacy, opt_in) in [(true, false), (false, false), (false, true)] {
        let mut s = Sample::new()?;
        s.settings.reading.include_in_backup = opt_in;
        Connection::open(s.base.join(DB))?.execute(
            "INSERT INTO reading_activity VALUES ('p',1234567,1234567,'a',1,2,35)",
            [],
        )?;
        let b = s.backup()?;
        let records = b.join("library.jsonl");
        let text = fs::read_to_string(&records)?;
        assert_eq!(text.contains("1234567"), opt_in);
        if legacy {
            // Recreate the v17 wire format: six sections, unchanged post columns.
            let six = text.split_once("[\"reading_activity\",").unwrap().0;
            fs::write(&records, six)?;
            let manifest = b.join("manifest.json");
            let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&manifest)?)?;
            v["schema"] = 17.into();
            v["records"]["sha256"] = format!("{:x}", Sha256::digest(six)).into();
            v["records"]["bytes"] = six.len().into();
            let bytes = serde_json::to_vec(&v)?;
            fs::write(&manifest, &bytes)?;
            fs::write(
                b.join("manifest.sha256"),
                format!("{:x}", Sha256::digest(&bytes)),
            )?;
        }
        let before = fs::read(&records)?;
        transfer::run(&s.layout, &s.settings, &s.request(Some(b)), &Job::default())?;
        s.layout.arm_restart()?;
        let s = s.reboot()?;
        let db = Connection::open(s.layout.dir.join(DB))?;
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM reading_activity", [], |r| r
                .get::<_, i64>(0))?,
            i64::from(opt_in)
        );
        assert!(db.query_row(
            "SELECT read_state='read' FROM posts WHERE id='p'",
            [],
            |r| r.get::<_, bool>(0)
        )?);
        assert_eq!(before, fs::read(records)?);
        s.layout.confirm()?;
    }
    Ok(())
}
