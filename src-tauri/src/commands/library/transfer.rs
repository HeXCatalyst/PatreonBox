use super::*;

const RECORDS: &str = "library.jsonl";
const PREFS: &str = "preferences.json";
const MANIFEST: &str = "manifest.json";
const SEAL: &str = "manifest.sha256";

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct DigestEntry {
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    format: u32,
    schema: i64,
    date: String,
    pub counts: [u64; 6],
    records: DigestEntry,
    preferences: DigestEntry,
    files: BTreeMap<String, DigestEntry>,
    missing: Vec<String>,
    unregistered: Vec<String>,
    partial: bool,
}

impl Manifest {
    fn classify(&mut self, registered: &BTreeSet<String>) {
        self.missing = registered
            .iter()
            .filter(|r| !self.files.contains_key(*r))
            .cloned()
            .collect();
        self.unregistered = self
            .files
            .keys()
            .filter(|r| !registered.contains(*r))
            .cloned()
            .collect();
        self.partial = !self.missing.is_empty();
    }
    fn validate(&self, db: &Connection) -> Result<()> {
        ensure!(
            self.counts == data::counts(db)?,
            "Record counts do not match the manifest"
        );
        let mut actual = self.clone();
        actual.classify(&data::registered(db)?);
        ensure!(
            self.missing == actual.missing
                && self.partial == actual.partial
                && self.unregistered == actual.unregistered,
            "Media inventory does not match library records"
        );
        Ok(())
    }
}

#[derive(Serialize)]
pub struct Plan {
    pub(super) token: String,
    source: PathBuf,
    pub(super) target: PathBuf,
    date: String,
    counts: [u64; 6],
    files: usize,
    bytes: u64,
    available: u64,
    local_bytes: u64,
    local_available: u64,
    pub(super) missing: Vec<String>,
    pub(super) unregistered: Vec<String>,
    enough: bool,
    #[serde(skip)]
    manifest: Manifest,
}

fn excluded(part: &str) -> bool {
    matches!(
        part,
        "thumb"
            | "thumbs"
            | "__demo__"
            | ".DS_Store"
            | ".Spotlight-V100"
            | ".Trashes"
            | ".fseventsd"
    ) || part.starts_with("._")
        || part.ends_with(".part")
}

fn scan(
    root: &Path,
    dir: &Path,
    files: &mut BTreeMap<String, DigestEntry>,
    job: &Job,
) -> Result<()> {
    for entry in fs::read_dir(dir)
        .with_context(|| format!("Cannot read media directory {}", dir.display()))?
    {
        job.check()?;
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow!("Invalid media filename"))?;
        if excluded(&name) {
            continue;
        }
        let path = entry.path();
        let ty = entry.file_type()?;
        ensure!(
            !ty.is_symlink(),
            "Unsupported media link: {}",
            path.display()
        );
        if ty.is_dir() {
            scan(root, &path, files, job)?;
        } else {
            ensure!(ty.is_file(), "Unsupported media file: {}", path.display());
            let rel = path
                .strip_prefix(root)?
                .to_str()
                .context("Invalid filename")?
                .replace(std::path::MAIN_SEPARATOR, "/");
            valid_relative(&rel)?;
            files.insert(
                rel,
                DigestEntry {
                    bytes: entry.metadata()?.len(),
                    ..Default::default()
                },
            );
        }
    }
    Ok(())
}

fn pump(path: &Path, mut output: Option<File>, job: &Job) -> Result<DigestEntry> {
    let meta =
        fs::symlink_metadata(path).with_context(|| format!("Cannot read {}", path.display()))?;
    ensure!(
        meta.is_file(),
        "Expected a regular file at {}",
        path.display()
    );
    let mut input = File::open(path)?;
    let mut hash = Sha256::new();
    let mut bytes = 0;
    let mut buf = vec![0u8; 512 * 1024];
    loop {
        job.check()?;
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        if let Some(dest) = output.as_mut() {
            dest.write_all(&buf[..n])?;
        }
        bytes += n as u64;
    }
    if let Some(dest) = output {
        dest.sync_all()?;
    }
    ensure!(
        meta.len() == bytes,
        "File changed during transfer: {}",
        path.display()
    );
    Ok(DigestEntry {
        bytes,
        sha256: format!("{:x}", hash.finalize()),
    })
}

fn put(mut file: File, value: &impl Serialize) -> Result<()> {
    serde_json::to_writer_pretty(&mut file, value)?;
    file.sync_all()?;
    Ok(())
}

fn read_manifest(folder: &Path, job: &Job) -> Result<Manifest> {
    let hash = pump(&checked(folder, MANIFEST)?, None, job)?;
    let seal = checked(folder, SEAL)?;
    ensure!(
        seal.is_file() && seal.metadata()?.len() == 64 && fs::read_to_string(seal)? == hash.sha256,
        "Damaged backup manifest"
    );
    let manifest: Manifest = serde_json::from_slice(&fs::read(folder.join(MANIFEST))?)?;
    ensure!(
        manifest.format == 1 && matches!(manifest.schema, 17 | data::SCHEMA),
        "Unsupported backup version or database schema"
    );
    for rel in manifest.files.keys() {
        valid_relative(rel)?;
        ensure!(!rel.split('/').any(excluded), "Invalid backup entry {rel}");
    }
    ensure!(
        manifest.partial == !manifest.missing.is_empty(),
        "Invalid missing-file list"
    );
    Ok(manifest)
}

fn real_dir(path: &Path) -> Result<PathBuf> {
    ensure!(
        path.is_absolute() && path.is_dir(),
        "Directory unavailable: {}",
        path.display()
    );
    Ok(path.canonicalize()?)
}
fn separate(a: &Path, b: &Path) -> Result<()> {
    let a = a.canonicalize().unwrap_or_else(|_| a.to_owned());
    let b = b.canonicalize().unwrap_or_else(|_| b.to_owned());
    ensure!(
        !a.starts_with(&b) && !b.starts_with(&a),
        "Overlapping directories: {} / {}",
        a.display(),
        b.display()
    );
    Ok(())
}

pub(super) fn protect(layout: &Layout, path: &Path) -> Result<()> {
    separate(&layout.base, path)?;
    separate(&state::media(&layout.dir)?, path)?;
    for old in layout.snapshot()?.history {
        let dir = slot(&layout.base, &old.id)?;
        if dir.exists() {
            separate(&state::media(&dir)?, path)?;
        }
    }
    for ancestor in path.ancestors() {
        ensure!(
            !ancestor.join(SEAL).exists() && !ancestor.join(MANIFEST).exists(),
            "Destination is inside a backup"
        );
    }
    Ok(())
}

pub(super) fn plan(layout: &Layout, r: &Request, job: &Job) -> Result<Plan> {
    let state = layout.snapshot()?;
    ensure!(state.pending.is_none(), "Another transfer is pending");
    let token = r
        .token
        .clone()
        .unwrap_or_else(|| format!("{:016x}", fastrand::u64(..)));
    ensure!(
        token.len() == 16 && token.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid operation ID"
    );
    let now = chrono::Local::now().to_rfc3339();
    let rollback = r.mode == Mode::Rollback;
    let old = if rollback {
        Some(
            state
                .history
                .iter()
                .find(|h| Some(&h.id) == r.previous.as_ref())
                .context("Unknown rollback library")?,
        )
    } else {
        None
    };
    let dir = if let Some(h) = old {
        slot(&layout.base, &h.id)?
    } else {
        layout.dir.clone()
    };
    let source = if r.mode == Mode::Restore {
        let src = real_dir(r.source.as_deref().context("Select a backup")?)?;
        separate(&layout.base, &src)?;
        separate(&state::media(&layout.dir)?, &src)?;
        for old in &state.history {
            separate(&state::media(&slot(&layout.base, &old.id)?)?, &src)?;
        }
        src
    } else {
        real_dir(&state::media(&dir)?)?
    };
    ensure!(
        !layout.base.starts_with(&source),
        "A media directory must not contain application data"
    );
    let parent = if rollback {
        source.clone()
    } else {
        real_dir(r.destination.as_deref().context("Select a destination")?)?
    };
    let target = match r.mode {
        Mode::Backup => parent.join(format!("PatreonBox-{}-{token}", &now[..10])),
        Mode::Restore => parent.join(format!("PatreonBox-Media-{token}")),
        Mode::Rollback => source.clone(),
    };
    if !rollback {
        protect(layout, &target)?;
        separate(&source, &target)?;
        ensure!(!target.try_exists()?, "Destination already exists");
        if r.mode == Mode::Restore {
            ensure!(
                fs::read_dir(&parent)?.next().is_none(),
                "Choose an empty destination"
            );
            separate(&source, &parent)?;
        }
    }
    let manifest = if r.mode == Mode::Restore {
        read_manifest(&source, job)?
    } else {
        let db = read_db(&dir.join(DB))?;
        let mut files = BTreeMap::new();
        scan(&source, &source, &mut files, job)?;
        let mut m = Manifest {
            format: 1,
            schema: data::SCHEMA,
            date: old.map(|h| h.date.clone()).unwrap_or(now),
            counts: data::counts(&db)?,
            files,
            missing: vec![],
            unregistered: vec![],
            partial: false,
            records: DigestEntry::default(),
            preferences: DigestEntry::default(),
        };
        m.classify(&data::registered(&db)?);
        m
    };
    if rollback {
        separate(&source, &state::media(&layout.dir)?)?;
    }
    let size = manifest
        .files
        .values()
        .try_fold(0u64, |n, f| n.checked_add(f.bytes))
        .context("Invalid media size")?;
    let local_bytes = if r.mode == Mode::Restore {
        manifest
            .records
            .bytes
            .saturating_mul(4)
            .saturating_add(4 << 20)
    } else {
        0
    };
    let bytes = match r.mode {
        Mode::Backup => {
            let db = read_db(&dir.join(DB))?;
            let db_size: u64 = db.query_row(
                "SELECT page_count*page_size FROM pragma_page_count, pragma_page_size",
                [],
                |row| row.get(0),
            )?;
            size.saturating_add(db_size.saturating_mul(2))
                .saturating_add(1 << 20)
        }
        Mode::Restore => size,
        Mode::Rollback => 0,
    };
    let available = fs4::available_space(&parent)?;
    let local_available = fs4::available_space(&layout.base)?;
    #[cfg(unix)]
    let shared = {
        use std::os::unix::fs::MetadataExt;
        parent.metadata()?.dev() == layout.base.metadata()?.dev()
    };
    #[cfg(not(unix))]
    let shared = true;
    let enough = local_bytes <= local_available
        && bytes.saturating_add(if shared { local_bytes } else { 0 }) <= available;
    Ok(Plan {
        token,
        source,
        target,
        date: manifest.date.clone(),
        counts: manifest.counts,
        files: manifest.files.len(),
        bytes,
        available,
        local_bytes,
        local_available,
        enough,
        missing: manifest.missing.clone(),
        unregistered: manifest.unregistered.clone(),
        manifest,
    })
}

pub(super) fn verify_media(root: &Path, m: &Manifest, job: &Job) -> Result<()> {
    let mut bad = Vec::new();
    for (i, (rel, expected)) in m.files.iter().enumerate() {
        job.progress("verify", i as u64, m.files.len() as u64);
        let actual = checked(root, rel).and_then(|path| pump(&path, None, job));
        job.check()?;
        if actual.as_ref().ok() != Some(expected) {
            bad.push(rel.as_str());
        }
    }
    ensure!(
        bad.is_empty(),
        "Missing or damaged media:\n{}",
        bad.join("\n")
    );
    Ok(())
}

fn backup(
    layout: &Layout,
    p: &Pending,
    settings: &AppSettings,
    plan: &mut Plan,
    job: &Job,
) -> Result<()> {
    let mut out = Output::create(&layout.base, p)?;
    let db = read_db(&layout.dir.join(DB))?;
    let tx = db.unchecked_transaction()?;
    data::check(&tx)?;
    plan.manifest.validate(&tx)?;
    data::export(&tx, out.file(RECORDS)?, job, settings.reading.include_in_backup)?;
    tx.commit()?;
    put(out.file(PREFS)?, &data::portable(settings)?)?;
    let m = &mut plan.manifest;
    m.records = pump(&plan.target.join(RECORDS), None, job)?;
    m.preferences = pump(&plan.target.join(PREFS), None, job)?;
    for (i, (rel, entry)) in m.files.iter_mut().enumerate() {
        job.progress("copy", i as u64, plan.files as u64);
        let result = pump(
            &checked(&plan.source, rel)?,
            Some(out.file(&format!("media/{rel}"))?),
            job,
        )?;
        ensure!(entry.bytes == result.bytes, "Media changed: {rel}");
        *entry = result;
    }
    verify_media(&plan.target.join("media"), m, job)?;
    put(out.file(MANIFEST)?, m)?;
    let seal = pump(&plan.target.join(MANIFEST), None, job)?;
    let mut file = out.file(SEAL)?;
    file.write_all(seal.sha256.as_bytes())?;
    file.sync_all()?;
    read_manifest(&plan.target, job)?;
    out.finish()
}

fn restore(
    layout: &Layout,
    p: &Pending,
    settings: &AppSettings,
    plan: &Plan,
    apply: bool,
    job: &Job,
) -> Result<()> {
    let m = &plan.manifest;
    let root = &plan.source;
    let media = root.join("media");
    verify_media(&media, m, job)?;
    let mut out = Output::create(&layout.base, p)?;
    fs::create_dir_all(layout.base.join("libraries"))?;
    let dir = slot(&layout.base, &p.id)?;
    fs::create_dir(&dir)?;
    let mut owner = File::create_new(dir.join(".owned"))?;
    owner.write_all(p.id.as_bytes())?;
    owner.sync_all()?;
    // Verify and parse a private copy, so changing the source after hashing
    // cannot change the database that gets activated.
    let stage = |name: &str, expected: &DigestEntry| -> Result<File> {
        let mut tmp = tempfile::tempfile_in(&dir)?;
        let actual = pump(&checked(root, name)?, Some(tmp.try_clone()?), job)?;
        ensure!(&actual == expected, "Damaged backup file: {name}");
        use std::io::Seek;
        tmp.rewind()?;
        Ok(tmp)
    };
    let prefs = serde_json::from_reader(stage(PREFS, &m.preferences)?)?;
    let next = data::settings(settings, prefs, apply, &p.target)?;
    put(File::create_new(dir.join("settings.json"))?, &next)?;
    let mut db = Connection::open(dir.join(DB))?;
    data::import(
        &mut db,
        stage(RECORDS, &m.records)?,
        job,
        &layout.dir.join(DB),
        m.schema,
    )?;
    m.validate(&db)?;
    let tx = db.transaction()?;
    for rel in &m.missing {
        tx.execute(
            "UPDATE assets SET downloaded_at=NULL WHERE local_path=? OR local_path=?",
            rusqlite::params![rel, format!("images/{rel}")],
        )?;
    }
    tx.commit()?;
    data::check(&db)?;
    drop(db);
    for (i, (rel, entry)) in m.files.iter().enumerate() {
        job.progress("copy", i as u64, plan.files as u64);
        ensure!(
            pump(&checked(&media, rel)?, Some(out.file(rel)?), job)? == *entry,
            "Changed backup file: {rel}"
        );
    }
    verify_media(&p.target, m, job)?;
    put(File::create_new(dir.join("transfer.json"))?, m)?;
    #[cfg(unix)]
    File::open(&dir)?.sync_all()?;
    out.finish()
}

pub(super) fn run(layout: &Layout, settings: &AppSettings, r: &Request, job: &Job) -> Result<Plan> {
    job.check()?;
    job.progress("inventory", 0, 0);
    let mut plan = plan(layout, r, job)?;
    ensure!(plan.enough, "Insufficient free space");
    let mut state = layout.snapshot()?;
    let p = Pending {
        mode: r.mode,
        id: r
            .previous
            .clone()
            .filter(|_| r.mode == Mode::Rollback)
            .unwrap_or_else(|| plan.token.clone()),
        target: plan.target.clone(),
        phase: Phase::Copying,
    };
    if r.mode == Mode::Restore {
        ensure!(
            !slot(&layout.base, &p.id)?.try_exists()?,
            "Library slot already exists"
        );
    }
    state.pending = Some(p.clone());
    layout.publish(state.clone())?;
    let task = (|| -> Result<()> {
        job.progress("records", 0, 0);
        match r.mode {
            Mode::Backup => backup(layout, &p, settings, &mut plan, job)?,
            Mode::Restore => restore(layout, &p, settings, &plan, r.preferences, job)?,
            Mode::Rollback => data::check(&read_db(&slot(&layout.base, &p.id)?.join(DB))?)?,
        }
        job.check()?;
        job.progress("finish", 1, 1);
        if r.mode == Mode::Backup {
            state.pending = None;
        } else {
            state.pending.as_mut().unwrap().phase = Phase::Prepared;
        }
        layout.publish(state.clone())
    })();
    if let Err(e) = task {
        let cleanup = state::cleanup(&layout.base, &p);
        state.pending = None;
        layout.publish(state)?;
        if let Err(error) = cleanup {
            bail!("{e:#}. Cleanup incomplete: {error:#}");
        }
        return Err(e);
    }
    if r.mode == Mode::Backup {
        state::discard_log(&layout.base, &p);
    }
    Ok(plan)
}
