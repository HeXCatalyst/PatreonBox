//! The active slot never changes underneath an open connection. The old slot
//! remains authoritative through copy, verification and the new slot's first
//! boot. Only a successful frontend handshake publishes the switch.
use super::*;
use std::io::{BufRead, BufReader};
use std::sync::Mutex;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    pub active: String,
    pub history: Vec<Previous>,
    pub pending: Option<Pending>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Previous {
    pub id: String,
    pub date: String,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub(super) enum Phase {
    Copying,
    Prepared,
    Ready,
    Testing,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Pending {
    pub mode: Mode,
    pub id: String,
    pub target: PathBuf,
    pub phase: Phase,
}
pub struct Layout {
    pub base: PathBuf,
    pub dir: PathBuf,
    pub url: String,
    pub(super) state: Mutex<State>,
    pub notice: Option<String>,
    _lock: File,
}

pub(super) fn slot(base: &Path, id: &str) -> Result<PathBuf> {
    if id.is_empty() {
        return Ok(base.to_owned());
    }
    ensure!(
        id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "Invalid library identifier"
    );
    checked(base, &format!("libraries/{id}"))
}

pub(super) fn media(dir: &Path) -> Result<PathBuf> {
    let path = dir.join("settings.json");
    if !path.try_exists()? {
        return Ok(dir.join("images"));
    }
    let settings: AppSettings = serde_json::from_slice(&fs::read(path)?)?;
    Ok(settings
        .custom_images_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| dir.join("images")))
}

fn validate(dir: &Path, require_media: bool) -> Result<()> {
    let path = checked(dir, DB)?;
    ensure!(
        path.is_file() && fs::metadata(&path)?.len() > 0,
        "Missing library database: {}",
        path.display()
    );
    let db = read_db(&path)?;
    data::check(&db)?;
    if require_media {
        ensure!(
            media(dir)?.is_dir(),
            "Reconnect the media directory before switching libraries"
        );
    }
    Ok(())
}

impl State {
    pub fn save(&self, base: &Path) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(base)?;
        serde_json::to_writer(file.as_file_mut(), self)?;
        file.as_file().sync_all()?;
        file.persist(base.join("library-state.json"))?;
        #[cfg(unix)]
        File::open(base)?.sync_all()?;
        Ok(())
    }
    fn recover(&mut self, base: &Path) -> Result<Option<String>> {
        let Some(p) = self.pending.clone() else {
            return Ok(None);
        };
        if p.mode == Mode::Restore {
            ensure!(
                !p.id.is_empty()
                    && p.id != self.active
                    && !self.history.iter().any(|h| h.id == p.id),
                "Refusing to overwrite an existing library"
            );
        }
        let mut notice = "Interrupted transfer. The previous library is still active.".to_string();
        if p.phase == Phase::Ready && p.mode != Mode::Backup {
            let dir = slot(base, &p.id)?;
            // Claim the single boot attempt before doing any expensive work.
            self.pending.as_mut().unwrap().phase = Phase::Testing;
            self.save(base)?;
            let test = validate(&dir, true).and_then(|_| {
                if p.mode == Mode::Restore {
                    ensure!(media(&dir)? == p.target, "Media directory mismatch");
                    let proof: Manifest =
                        serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
                    verify_media(&p.target, &proof, &Job::default())?;
                    ensure!(
                        proof.counts == data::counts(&read_db(&dir.join(DB))?)?,
                        "Record counts changed"
                    );
                }
                Ok(())
            });
            match test {
                Ok(()) => return Ok(None),
                Err(e) => notice = format!("Switch failed: {e:#}"),
            }
        }
        validate(&slot(base, &self.active)?, false)?;
        if let Err(e) = cleanup(base, &p) {
            notice.push_str(&format!(" Cleanup incomplete: {e:#}"));
        }
        self.pending = None;
        self.save(base)?;
        Ok(Some(notice))
    }
}

impl Layout {
    pub fn boot(base: PathBuf) -> Result<Self> {
        fs::create_dir_all(&base)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(base.join("library.lock"))?;
        // During an OS relaunch the previous process may still be exiting.
        let started = Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) if started.elapsed().as_secs() < 2 => {
                    std::thread::sleep(std::time::Duration::from_millis(50))
                }
                Err(e) => return Err(e).context("Another library window is still open"),
            }
        }
        let path = base.join("library-state.json");
        let mut state: State = if path.try_exists()? {
            serde_json::from_slice(&fs::read(&path)?)?
        } else {
            ensure!(
                !base.join("libraries").exists(),
                "Missing library selection. Refusing to create an empty database"
            );
            State::default()
        };
        let notice = state.recover(&base)?;
        let id = state
            .pending
            .as_ref()
            .map(|p| &p.id)
            .unwrap_or(&state.active);
        let dir = slot(&base, id)?;
        if path.exists() {
            let db = checked(&dir, DB)?;
            ensure!(
                db.is_file() && db.metadata()?.len() > 0,
                "Active library is unavailable: {}",
                dir.display()
            );
            if !id.is_empty() {
                ensure!(
                    dir.join("settings.json").is_file(),
                    "Missing library settings"
                );
                media(&dir)?;
            }
        }
        let url = if id.is_empty() {
            format!("sqlite:{DB}")
        } else {
            format!("sqlite:libraries/{id}/{DB}")
        };
        Ok(Self {
            base,
            dir,
            url,
            state: Mutex::new(state),
            notice,
            _lock: lock,
        })
    }
    pub(crate) fn testing(&self) -> bool {
        self.snapshot()
            .is_ok_and(|s| s.pending.is_some_and(|p| p.phase == Phase::Testing))
    }
    pub(super) fn snapshot(&self) -> Result<State> {
        Ok(self
            .state
            .lock()
            .map_err(|_| anyhow!("Library state unavailable"))?
            .clone())
    }
    pub(super) fn publish(&self, next: State) -> Result<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| anyhow!("Library state unavailable"))?;
        next.save(&self.base)?;
        *state = next;
        Ok(())
    }
    pub(super) fn arm_restart(&self) -> Result<()> {
        let mut state = self.snapshot()?;
        let pending = state.pending.as_mut().context("No pending library")?;
        ensure!(
            pending.phase == Phase::Prepared,
            "No verified switch pending"
        );
        pending.phase = Phase::Ready;
        self.publish(state)
    }
    pub(super) fn confirm(&self) -> Result<()> {
        let mut state = self.snapshot()?;
        if let Some(p) = state.pending.take() {
            ensure!(
                p.phase == Phase::Testing && self.dir == slot(&self.base, &p.id)?,
                "Switch has not restarted"
            );
            state.history.retain(|h| h.id != p.id);
            state.history.push(Previous {
                id: state.active,
                date: chrono::Local::now().to_rfc3339(),
            });
            state.active = p.id.clone();
            self.publish(state)?;
            if p.mode == Mode::Restore {
                let _ = fs::remove_file(self.dir.join("transfer.json"));
                let _ = fs::remove_file(self.dir.join(".owned"));
                let _ = fs::remove_file(journal(&self.base, &p));
            }
        }
        Ok(())
    }
}

fn journal(base: &Path, p: &Pending) -> PathBuf {
    base.join(format!("transfer-{}.jsonl", p.id))
}

#[derive(Serialize, Deserialize)]
struct Entry {
    rel: String,
    dir: bool,
    identity: (u64, u64),
}

#[cfg(unix)]
fn identity(m: &fs::Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (m.dev(), m.ino())
}
#[cfg(not(unix))]
fn identity(_: &fs::Metadata) -> (u64, u64) {
    (0, 0)
}

// An exclusive new child is the only place we write on external storage.
// Log identities, never recursively delete a user-selected directory.
pub(super) struct Output {
    root: PathBuf,
    log: File,
}
impl Output {
    pub fn create(base: &Path, p: &Pending) -> Result<Self> {
        let mut out = Self {
            root: p.target.clone(),
            log: File::create_new(journal(base, p))?,
        };
        fs::create_dir(&out.root)?;
        out.record("", true)?;
        out.log.sync_all()?;
        Ok(out)
    }
    fn record(&mut self, rel: &str, dir: bool) -> Result<()> {
        let entry = Entry {
            rel: rel.into(),
            dir,
            identity: identity(&fs::symlink_metadata(self.root.join(rel))?),
        };
        serde_json::to_writer(&mut self.log, &entry)?;
        writeln!(self.log)?;
        Ok(())
    }
    pub fn file(&mut self, rel: &str) -> Result<File> {
        let path = checked(&self.root, rel)?;
        for (i, _) in rel.match_indices('/') {
            let parent = &rel[..i];
            let dest = self.root.join(parent);
            if !dest.try_exists()? {
                fs::create_dir(dest)?;
                self.record(parent, true)?;
            }
        }
        let file = File::create_new(&path).with_context(|| format!("Creating {rel}"))?;
        self.record(rel, false)?;
        Ok(file)
    }
    pub fn finish(&self) -> Result<()> {
        self.log.sync_all()?;
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        Ok(())
    }
}

pub(super) fn discard_log(base: &Path, p: &Pending) {
    let _ = fs::remove_file(journal(base, p));
}

pub(super) fn cleanup(base: &Path, p: &Pending) -> Result<()> {
    if p.mode == Mode::Rollback {
        return Ok(());
    }
    let path = journal(base, p);
    if p.mode == Mode::Restore {
        let dir = slot(base, &p.id)?;
        ensure!(dir != base, "Cannot clean original library");
        if dir.exists() && fs::read_to_string(dir.join(".owned")).is_ok_and(|id| id == p.id) {
            for name in [
                "settings.json",
                "transfer.json",
                DB,
                "patreonbox.db-wal",
                "patreonbox.db-shm",
                "patreonbox.db-journal",
                ".owned",
            ] {
                let f = dir.join(name);
                if f.try_exists()? {
                    fs::remove_file(f)?;
                }
            }
            fs::remove_dir(dir)?;
        }
    }
    if !path.try_exists()? {
        return Ok(());
    }
    let mut entries = Vec::new();
    for line in BufReader::new(File::open(&path)?).lines() {
        entries.push(serde_json::from_str::<Entry>(&line?)?);
    }
    if !entries.is_empty() {
        ensure!(
            p.target.try_exists()?,
            "Check remaining files at {}",
            p.target.display()
        );
        for entry in entries.into_iter().rev() {
            let dest = if entry.rel.is_empty() {
                p.target.clone()
            } else {
                checked(&p.target, &entry.rel)?
            };
            if !dest.try_exists()? {
                continue;
            }
            let meta = fs::symlink_metadata(&dest)?;
            ensure!(
                !meta.is_symlink() && identity(&meta) == entry.identity,
                "Changed file retained: {}",
                dest.display()
            );
            if entry.dir {
                fs::remove_dir(&dest)
            } else {
                fs::remove_file(&dest)
            }
            .with_context(|| format!("Check remaining files at {}", dest.display()))?;
        }
    }
    fs::remove_file(path)?;
    Ok(())
}
