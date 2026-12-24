//! `data/journal.jsonl`: appended and flushed to disk. A damaged file is copied before
//! anything is written to it. While it is damaged, what is recorded is also kept in
//! `data/lockdown.jsonl`, so that putting a backup in its place loses none of it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug)]
pub struct Journal {
    path: PathBuf,
    /// Lines not yet on disk.
    pending: Mutex<String>,
    /// One writer at a time.
    disk: Mutex<()>,
}

impl Journal {
    pub fn new(data_dir: &Path) -> Journal {
        Journal::named(data_dir, "journal.jsonl")
    }

    /// The second copy of what is recorded during a lockdown.
    pub fn of_lockdown(data_dir: &Path) -> Journal {
        Journal::named(data_dir, "lockdown.jsonl")
    }

    /// Who was protected from punishments when last seen.
    pub fn of_protection(data_dir: &Path) -> Journal {
        Journal::named(data_dir, "protection.jsonl")
    }

    fn named(data_dir: &Path, name: &str) -> Journal {
        Journal {
            path: data_dir.join("data").join(name),
            pending: Mutex::default(),
            disk: Mutex::default(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The whole file; empty when there is none yet.
    pub fn read(&self) -> io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        match File::open(&self.path) {
            Ok(mut file) => file.read_to_end(&mut bytes).map(|_| bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(bytes),
            Err(e) => Err(e),
        }
    }

    /// Queues lines for the next [`flush`](Self::flush); they are written in this order.
    pub fn queue(&self, line: &str) {
        let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        pending.push_str(line);
    }

    /// Appends what is queued and waits until the disk has it. After an error the file is as
    /// before and the lines stay queued.
    pub fn flush(&self) -> io::Result<()> {
        let _disk = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        let take = || {
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut *pending)
        };
        let lines = take();
        if lines.is_empty() {
            return Ok(());
        }
        let written = self.append(&lines);
        if written.is_err() {
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            pending.insert_str(0, &lines);
        }
        written
    }

    fn append(&self, lines: &str) -> io::Result<()> {
        self.create_folder()?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let length = file.metadata()?.len();
        let result = file
            .write_all(lines.as_bytes())
            .and_then(|()| file.sync_data());
        if result.is_err() {
            // Half a line would damage the next one.
            let _ = file.set_len(length);
        }
        result
    }

    fn create_folder(&self) -> io::Result<()> {
        match self.path.parent() {
            Some(folder) => fs::create_dir_all(folder),
            None => Ok(()),
        }
    }

    /// Deletes the file; fine when there is none. What is queued is written first, so that it
    /// does not bring the file back.
    pub fn remove(&self) -> io::Result<()> {
        self.flush()?;
        let _disk = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        match fs::remove_file(&self.path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// Copies the file next to itself; the copy's path, none when there is no file.
    pub fn back_up(&self) -> io::Result<Option<PathBuf>> {
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        let name = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let copy = self
            .path
            .with_file_name(format!("{name}.damaged-{millis}.jsonl"));
        match fs::copy(&self.path, &copy) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            copied => copied?,
        };
        File::open(&copy)?.sync_all()?;
        Ok(Some(copy))
    }

    /// Replaces the whole file in one step.
    pub fn rewrite(&self, content: impl AsRef<[u8]>) -> io::Result<()> {
        let _disk = self.disk.lock().unwrap_or_else(PoisonError::into_inner);
        super::files::replace(&self.path, content)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::files::tests::Folder;

    #[test]
    fn appends_in_order_and_keeps_a_copy() {
        let folder = Folder::new("journal");
        let journal = Journal::new(folder.path());
        assert_eq!(journal.read().unwrap(), b"");
        journal.queue("a\n");
        journal.queue("b\n");
        journal.flush().unwrap();
        journal.queue("c\n");
        journal.flush().unwrap();
        assert_eq!(journal.read().unwrap(), b"a\nb\nc\n");
        let copy = journal.back_up().unwrap().unwrap();
        journal.rewrite("a\n").unwrap();
        assert_eq!(journal.read().unwrap(), b"a\n");
        assert_eq!(fs::read(copy).unwrap(), b"a\nb\nc\n");
    }

    #[test]
    fn lines_stay_queued_while_they_cannot_be_written() {
        let folder = Folder::new("blocked");
        // A file where the folder should be.
        fs::write(folder.path().join("data"), "").unwrap();
        let journal = Journal::new(folder.path());
        journal.queue("a\n");
        assert!(journal.flush().is_err());
        fs::remove_file(folder.path().join("data")).unwrap();
        journal.queue("b\n");
        journal.flush().unwrap();
        assert_eq!(journal.read().unwrap(), b"a\nb\n");
    }
}
