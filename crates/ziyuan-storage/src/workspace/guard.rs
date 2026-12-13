//! 受管写锁守卫、进程内占用登记与原子控制文件辅助。
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::recovery::{
    DecodedRecovery, MAX_RECORD_BYTES, RecordState, RecoveryRecord, RecoveryRecordV2,
    decode_record, decode_record_any, encode_record, encode_record_v2,
};

use super::{RECORD_FILE, WRITE_PROTOCOL, Workspace, WorkspaceError};

/// The caller's verdict that a published operation left no trace: every target still
/// matches `before` and none of the batch's events reached the event log.
///
/// Constructed by the code that actually read the files and the log, so the decision is
/// named where it is made instead of being passed as a bare `bool`.
#[derive(Debug, Clone, Copy)]
pub struct Untouched {
    confirmed: bool,
}

impl Untouched {
    /// The caller verified nothing was written.
    pub fn confirmed() -> Self {
        Self { confirmed: true }
    }

    /// The caller found traces of the operation, or could not rule them out.
    pub fn ruled_out() -> Self {
        Self { confirmed: false }
    }
}

/// The file is dropped before the in-process reservation. Dropping never finishes
/// an interrupted generation.
pub struct WriteGuard {
    pub(super) workspace: Workspace,
    pub(super) _file: File,
    pub(super) _reserved: Reservation,
}
impl WriteGuard {
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// Explicitly raise the compatibility barrier under exclusion, only on an
    /// even generation with no recovery record. Never called by ordinary writes.
    /// This does not upgrade recovery/event/project formats or authorize approval.
    /// Callers must separately gate writers that do not use this workspace API.
    pub fn upgrade_write_protocol(&mut self) -> Result<(), WorkspaceError> {
        self.workspace.ensure_writable()?;
        if let Some(record) = self.workspace.pending_record()? {
            return Err(WorkspaceError::RecordExists {
                operation_id: record.operation_id,
            });
        }
        if self.workspace.write_protocol()? != Some(WRITE_PROTOCOL) {
            atomic_replace(
                &self.workspace.root.join(".ziyuan/write-protocol"),
                format!("{WRITE_PROTOCOL}\n").as_bytes(),
            )?;
        }
        Ok(())
    }

    pub fn generation(&self) -> Result<u64, WorkspaceError> {
        self.workspace.generation()
    }

    /// Persist an odd generation before starting any managed writes.
    pub fn begin(&mut self) -> Result<u64, WorkspaceError> {
        let generation = self.generation()?;
        if generation % 2 != 0 {
            return Err(WorkspaceError::Unfinished { generation });
        }
        self.advance(generation)
    }

    /// Persist an even generation after all managed writes have completed.
    pub fn finish(&mut self) -> Result<u64, WorkspaceError> {
        let generation = self.generation()?;
        if generation % 2 == 0 {
            return Err(WorkspaceError::NotStarted { generation });
        }
        self.advance(generation)
    }

    fn advance(&self, generation: u64) -> Result<u64, WorkspaceError> {
        let next = generation
            .checked_add(1)
            .ok_or_else(|| WorkspaceError::Corrupt("generation overflow".into()))?;
        atomic_replace(
            &self.workspace.root.join(".ziyuan/write.generation"),
            format!("{next}\n").as_bytes(),
        )?;
        Ok(next)
    }

    /// `begin`, for callers that reserve the odd generation before planning.
    pub fn reserve(&mut self) -> Result<u64, WorkspaceError> {
        self.begin()
    }

    /// Write the single recovery record atomically.
    ///
    /// Only `Prepared` and `Published` may be published; a record already present
    /// (in any state) is never overwritten here — `complete`, `abandon` and
    /// `remove_record` are the only ways past it.
    pub fn publish(&mut self, record: &RecoveryRecord) -> Result<(), WorkspaceError> {
        if !matches!(record.state, RecordState::Prepared | RecordState::Published) {
            return Err(WorkspaceError::Unsafe(format!(
                "recovery record state {:?} cannot be published",
                record.state
            )));
        }
        // recovery.rs does not canonicalize, so compare against the root this handle
        // was opened with. Only the separator form and a leading verbatim prefix may
        // differ; any other textual difference is a different workspace.
        let root = self.workspace.root();
        if !same_root(root, &record.workspace) {
            return Err(WorkspaceError::Unsafe(format!(
                "recovery record workspace {} is not this workspace {}",
                record.workspace.display(),
                root.display()
            )));
        }
        let path = self.workspace.root().join(".ziyuan").join(RECORD_FILE);
        if check_path(&self.workspace.root().join(".ziyuan"), true)? && self.readable()?.is_some() {
            return Err(WorkspaceError::RecordExists {
                operation_id: record.operation_id.clone(),
            });
        }
        let bytes = encode_record(record)?;
        atomic_replace(&path, &bytes)
    }

    /// Write a second-format record atomically. Only `Published` is accepted:
    /// managed writers publish exactly what they will do; `Prepared` staging and
    /// terminal states are never created here. A record of either format already
    /// on disk is never overwritten.
    pub fn publish_second_format(
        &mut self,
        record: &RecoveryRecordV2,
    ) -> Result<(), WorkspaceError> {
        if record.state != RecordState::Published {
            return Err(WorkspaceError::Unsafe(format!(
                "second-format record state {:?} cannot be published",
                record.state
            )));
        }
        let root = self.workspace.root();
        if !same_root(root, &record.workspace) {
            return Err(WorkspaceError::Unsafe(format!(
                "recovery record workspace {} is not this workspace {}",
                record.workspace.display(),
                root.display()
            )));
        }
        let dir = root.join(".ziyuan");
        if check_path(&dir, true)? && self.workspace.pending_record_any()?.is_some() {
            return Err(WorkspaceError::RecordExists {
                operation_id: record.operation_id.clone(),
            });
        }
        let bytes = encode_record_v2(record)?;
        atomic_replace(&dir.join(RECORD_FILE), &bytes)
    }

    /// Mark the published record completed. Does not advance the generation.
    pub fn complete(&mut self, operation_id: &str) -> Result<RecoveryRecord, WorkspaceError> {
        let mut record = self.matching(operation_id, RecordState::Published)?;
        record.state = RecordState::Completed;
        self.rewrite(&record)?;
        Ok(record)
    }

    /// Mark the prepared record abandoned. Does not advance the generation.
    pub fn abandon(&mut self, operation_id: &str) -> Result<RecoveryRecord, WorkspaceError> {
        let mut record = self.matching(operation_id, RecordState::Prepared)?;
        record.state = RecordState::Abandoned;
        self.rewrite(&record)?;
        Ok(record)
    }

    /// Mark a **published** record abandoned. Does not advance the generation.
    ///
    /// A published record normally means "files may already be written", so abandoning it
    /// discards an approved write. The caller must have verified that nothing happened:
    /// every target still matches `before` and this batch's events are not in the event log.
    /// `observed` is that verdict — the store cannot check the files itself, but refusing to
    /// act on a bare `false` keeps the decision explicit at the call site instead of implicit.
    pub fn abandon_published(
        &mut self,
        operation_id: &str,
        observed: Untouched,
    ) -> Result<RecoveryRecord, WorkspaceError> {
        if !observed.confirmed {
            return Err(WorkspaceError::Unsafe(format!(
                "published record {operation_id} was not confirmed untouched; refusing to abandon"
            )));
        }
        let mut record = self.matching(operation_id, RecordState::Published)?;
        record.state = RecordState::Abandoned;
        self.rewrite(&record)?;
        Ok(record)
    }

    /// Delete the record. The caller advances the generation with `finish` first;
    /// a still-published record is never removed, so no one can "unlock" by deletion.
    pub fn remove_record(&mut self) -> Result<(), WorkspaceError> {
        let Some(record) = self.readable()? else {
            return Err(WorkspaceError::NoPendingRecord);
        };
        if !matches!(
            record.state,
            RecordState::Completed | RecordState::Abandoned
        ) {
            return Err(WorkspaceError::Unsafe(format!(
                "recovery record state {:?} cannot be removed",
                record.state
            )));
        }
        let path = self.workspace.root().join(".ziyuan").join(RECORD_FILE);
        check_path(&path, false)?;
        fs::remove_file(&path)?;
        #[cfg(unix)]
        if let Ok(dir) = File::open(self.workspace.root().join(".ziyuan")) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    /// Complete a second-format record in place. First-format callers keep `complete`.
    pub fn complete_second_format(
        &mut self,
        operation_id: &str,
    ) -> Result<RecoveryRecordV2, WorkspaceError> {
        let record = self
            .workspace
            .pending_record_any()?
            .ok_or(WorkspaceError::NoPendingRecord)?;
        let DecodedRecovery::V2(mut record) = record else {
            return Err(WorkspaceError::Unsafe("record is not second format".into()));
        };
        if record.operation_id != operation_id
            || record.state != RecordState::Published
            || !same_root(self.workspace.root(), &record.workspace)
        {
            return Err(WorkspaceError::RecordMismatch {
                operation_id: operation_id.to_string(),
            });
        }
        record.state = RecordState::Completed;
        self.rewrite_second_format(&record)?;
        Ok(record)
    }

    /// Promote a prepared second-format record to published. Only an explicit
    /// caller decision may move it; the codec never guesses from state names.
    pub fn publish_prepared_second_format(
        &mut self,
        operation_id: &str,
    ) -> Result<RecoveryRecordV2, WorkspaceError> {
        let record = self
            .workspace
            .pending_record_any()?
            .ok_or(WorkspaceError::NoPendingRecord)?;
        let DecodedRecovery::V2(mut record) = record else {
            return Err(WorkspaceError::Unsafe("record is not second format".into()));
        };
        if record.operation_id != operation_id
            || record.state != RecordState::Prepared
            || !same_root(self.workspace.root(), &record.workspace)
        {
            return Err(WorkspaceError::RecordMismatch {
                operation_id: operation_id.to_string(),
            });
        }
        record.state = RecordState::Published;
        self.rewrite_second_format(&record)?;
        Ok(record)
    }

    /// Mark a prepared second-format record abandoned after the caller verified
    /// that nothing was written and the batch is absent.
    pub fn abandon_prepared_second_format(
        &mut self,
        operation_id: &str,
    ) -> Result<RecoveryRecordV2, WorkspaceError> {
        let record = self
            .workspace
            .pending_record_any()?
            .ok_or(WorkspaceError::NoPendingRecord)?;
        let DecodedRecovery::V2(mut record) = record else {
            return Err(WorkspaceError::Unsafe("record is not second format".into()));
        };
        if record.operation_id != operation_id
            || record.state != RecordState::Prepared
            || !same_root(self.workspace.root(), &record.workspace)
        {
            return Err(WorkspaceError::RecordMismatch {
                operation_id: operation_id.to_string(),
            });
        }
        record.state = RecordState::Abandoned;
        self.rewrite_second_format(&record)?;
        Ok(record)
    }

    /// Mark a published second-format record abandoned. The caller must have
    /// verified every target is still old and the batch is absent from the log.
    pub fn abandon_published_second_format(
        &mut self,
        operation_id: &str,
    ) -> Result<RecoveryRecordV2, WorkspaceError> {
        let record = self
            .workspace
            .pending_record_any()?
            .ok_or(WorkspaceError::NoPendingRecord)?;
        let DecodedRecovery::V2(mut record) = record else {
            return Err(WorkspaceError::Unsafe("record is not second format".into()));
        };
        if record.operation_id != operation_id
            || record.state != RecordState::Published
            || !same_root(self.workspace.root(), &record.workspace)
        {
            return Err(WorkspaceError::RecordMismatch {
                operation_id: operation_id.to_string(),
            });
        }
        record.state = RecordState::Abandoned;
        self.rewrite_second_format(&record)?;
        Ok(record)
    }

    /// Delete a second-format record after the caller advanced the generation.
    pub fn remove_second_format(&mut self) -> Result<(), WorkspaceError> {
        let Some(record) = self.workspace.pending_record_any()? else {
            return Err(WorkspaceError::NoPendingRecord);
        };
        let DecodedRecovery::V2(record) = record else {
            return Err(WorkspaceError::Unsafe("record is not second format".into()));
        };
        if !matches!(
            record.state,
            RecordState::Completed | RecordState::Abandoned
        ) {
            return Err(WorkspaceError::Unsafe(format!(
                "recovery record state {:?} cannot be removed",
                record.state
            )));
        }
        let path = self.workspace.root().join(".ziyuan").join(RECORD_FILE);
        check_path(&path, false)?;
        fs::remove_file(&path)?;
        #[cfg(unix)]
        if let Ok(dir) = File::open(self.workspace.root().join(".ziyuan")) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    fn rewrite_second_format(&self, record: &RecoveryRecordV2) -> Result<(), WorkspaceError> {
        let path = self.workspace.root().join(".ziyuan").join(RECORD_FILE);
        atomic_replace(&path, &encode_record_v2(record)?)
    }

    fn readable(&self) -> Result<Option<RecoveryRecord>, WorkspaceError> {
        self.workspace.pending_record()
    }

    fn matching(
        &self,
        operation_id: &str,
        expected: RecordState,
    ) -> Result<RecoveryRecord, WorkspaceError> {
        let record = self.readable()?.ok_or(WorkspaceError::NoPendingRecord)?;
        if record.operation_id != operation_id
            || record.state != expected
            || !same_root(self.workspace.root(), &record.workspace)
        {
            return Err(WorkspaceError::RecordMismatch {
                operation_id: operation_id.to_string(),
            });
        }
        Ok(record)
    }

    fn rewrite(&self, record: &RecoveryRecord) -> Result<(), WorkspaceError> {
        let path = self.workspace.root().join(".ziyuan").join(RECORD_FILE);
        atomic_replace(&path, &encode_record(record)?)
    }
}

struct Held {
    roots: Mutex<HashSet<PathBuf>>,
    freed: Condvar,
}
fn held() -> &'static Held {
    static HELD: OnceLock<Held> = OnceLock::new();
    HELD.get_or_init(|| Held {
        roots: Mutex::new(HashSet::new()),
        freed: Condvar::new(),
    })
}
pub(super) struct Reservation(Arc<PathBuf>);
impl Reservation {
    pub(super) fn acquire(
        root: Arc<PathBuf>,
        started: Instant,
        timeout: Duration,
    ) -> Result<Self, WorkspaceError> {
        let held = held();
        let mut roots = held
            .roots
            .lock()
            .map_err(|_| io::Error::other("workspace registry poisoned"))?;
        loop {
            if roots.insert(root.as_ref().clone()) {
                return Ok(Self(root));
            }
            let remaining = timeout.saturating_sub(started.elapsed());
            if remaining.is_zero() {
                return Err(WorkspaceError::Timeout {
                    waited: started.elapsed(),
                });
            }
            (roots, _) = held
                .freed
                .wait_timeout(roots, remaining)
                .map_err(|_| io::Error::other("workspace registry poisoned"))?;
        }
    }
}
impl Drop for Reservation {
    fn drop(&mut self) {
        let held = held();
        let mut roots = held.roots.lock().unwrap_or_else(|e| e.into_inner());
        roots.remove(self.0.as_ref());
        held.freed.notify_all();
    }
}

fn redirected(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

/// Missing is distinct from every other metadata error.
pub(super) fn check_path(path: &Path, directory: bool) -> Result<bool, WorkspaceError> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if redirected(&meta)
                || if directory {
                    !meta.is_dir()
                } else {
                    !meta.is_file()
                }
            {
                return Err(WorkspaceError::Unsafe(path.display().to_string()));
            }
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

pub(super) fn read_control(path: &Path) -> Result<Option<Vec<u8>>, WorkspaceError> {
    if !check_path(path, false)? {
        return Ok(None);
    }
    let mut bytes = Vec::new();
    File::open(path)?.take(33).read_to_end(&mut bytes)?;
    if bytes.len() > 32 {
        return Err(WorkspaceError::Corrupt(format!(
            "{} exceeds 32 bytes",
            path.display()
        )));
    }
    Ok(Some(bytes))
}

/// Read the record with bounded reading: one byte past the codec limit is enough for
/// [`decode_record`] to report `TooLarge` without the caller buffering more.
pub(super) fn read_record(path: &Path) -> Result<Option<RecoveryRecord>, WorkspaceError> {
    let Some(file) = open_checked_record(path, |path| File::open(path))? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.take(MAX_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    decode_record(&bytes).map(Some).map_err(Into::into)
}

pub(super) fn read_record_any(path: &Path) -> Result<Option<DecodedRecovery>, WorkspaceError> {
    let Some(file) = open_checked_record(path, |path| File::open(path))? else {
        return Ok(None);
    };
    let mut bytes = Vec::new();
    file.take(MAX_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    decode_record_any(&bytes).map(Some).map_err(Into::into)
}

/// Open a previously checked regular control file. A recovery record may be removed
/// by a finisher between metadata validation and opening it; that normal race is absence.
pub(super) fn open_checked_record(
    path: &Path,
    open: impl FnOnce(&Path) -> io::Result<File>,
) -> Result<Option<File>, WorkspaceError> {
    if !check_path(path, false)? {
        return Ok(None);
    }
    match open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The record codec accepts only `/` or `X:\` leading bytes, while a canonical
/// Same root, allowing either separator and an optional leading verbatim prefix
/// (`\\?\`) on both sides. Nothing else is relaxed:
/// a relative, verbatim, unresolved or different path never matches.
fn same_root(root: &Path, recorded: &Path) -> bool {
    if root == recorded {
        return true;
    }
    let split = |path: &Path| -> Vec<String> {
        path.to_string_lossy()
            .split(['\\', '/'])
            .map(str::to_string)
            .collect()
    };
    let (left, right) = (split(root), split(recorded));
    // `Workspace::open` stores a verbatim root on Windows; the record codec cannot
    // represent the `\\?\` prefix, so it is dropped on both sides before comparing.
    let strip = |mut parts: Vec<String>| {
        if parts.len() > 1 && parts[0].is_empty() && parts[1].is_empty() {
            parts.drain(..2);
            if parts.first().is_some_and(|first| first == "?") {
                parts.remove(0);
            }
        }
        parts
    };
    let (left, right) = (strip(left), strip(right));
    !left.is_empty() && left == right
}

pub(super) fn decimal(bytes: &[u8]) -> Result<u64, WorkspaceError> {
    let invalid = || WorkspaceError::Corrupt("expected ASCII decimal followed by LF".into());
    let digits = bytes.strip_suffix(b"\n").ok_or_else(invalid)?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(invalid());
    }
    std::str::from_utf8(digits)
        .map_err(|_| invalid())?
        .parse()
        .map_err(|_| invalid())
}

pub(super) fn atomic_replace(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let dir = path.parent().expect("control file has a parent");
    let (temp, mut file) = loop {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temp = dir.join(format!(
            "{}.tmp-{}-{nanos}-{}",
            path.file_name()
                .expect("control file has a name")
                .to_string_lossy(),
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().create_new(true).write(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok::<_, io::Error>(())
    })();
    drop(file);
    let result = result.and_then(|()| replace(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result?;
    #[cfg(unix)]
    if let Ok(dir) = File::open(dir) {
        let _ = dir.sync_all();
    }
    Ok(())
}

pub(super) fn replace(temp: &Path, target: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        let started = Instant::now();
        loop {
            match fs::rename(temp, target) {
                Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => {
                    let remaining = Duration::from_millis(250).saturating_sub(started.elapsed());
                    if remaining.is_zero() {
                        return Err(e);
                    }
                    std::thread::sleep(remaining.min(Duration::from_millis(10)));
                }
                result => return result,
            }
        }
    }
    #[cfg(not(windows))]
    fs::rename(temp, target)
}
