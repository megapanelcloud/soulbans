//! Deleting a player's history: from the records, a lockdown's records and the copies the
//! plugin made of both.

use std::io;
use std::path::Path;

use super::{Core, now};
use crate::logic::forget::scrub;
use crate::logic::journal as lines;
use crate::storage::files;

/// The highest id ever given, written when the lines that showed it may be gone.
const LAST_ID: &str = "data/last-id";

/// Entries deleted, and those in force that stay.
#[derive(Debug, PartialEq, Eq)]
pub struct Forgotten {
    pub removed: usize,
    pub kept: usize,
}

/// The floor for new ids from an earlier deletion.
pub fn last_id(dir: &Path) -> u64 {
    match files::read_text(&dir.join(LAST_ID)) {
        Ok(text) => text.trim().parse().unwrap_or(0),
        Err(_) => 0,
    }
}

impl Core {
    /// How much of a player's history would go and stay.
    pub fn forgettable(&self, target: u128) -> Forgotten {
        let book = self.book();
        let at = now();
        let history = book.history(target);
        let kept = history.iter().filter(|p| p.is_active(at)).count();
        Forgotten {
            removed: history.len() - kept,
            kept,
        }
    }

    /// Deletes a player's history except what is in force. `None` while the records are
    /// damaged: they are not rewritten then.
    pub fn forget(&self, target: u128) -> io::Result<Option<Forgotten>> {
        // Nothing can be recorded while the book is held.
        let mut book = self.book();
        if self.in_lockdown() {
            return Ok(None);
        }
        self.journal.flush()?;
        self.held.flush()?;
        let before = book.history(target).len();
        let bytes = scrub(&self.journal.read()?, target, Some(now()));
        let mut loaded = lines::read(&bytes);
        if !loaded.bad.is_empty() {
            return Err(io::Error::other("the records would not be readable"));
        }
        // No id is given twice.
        let highest = book.next_id() - 1;
        files::replace(&self.dir.join(LAST_ID), highest.to_string())?;
        self.journal.rewrite(&bytes)?;
        loaded.book.reserve(highest);
        *book = loaded.book;
        let kept = book.history(target).len();
        self.scrub_copies(target)?;
        Ok(Some(Forgotten {
            removed: before - kept,
            kept,
        }))
    }

    fn scrub_copies(&self, target: u128) -> io::Result<()> {
        for path in files::copies(&self.dir.join("data"))? {
            // Left over from a write that a crash cut short.
            if path.extension().is_some_and(|e| e == "tmp") {
                std::fs::remove_file(path)?;
                continue;
            }
            let bytes = std::fs::read(&path)?;
            let scrubbed = scrub(&bytes, target, None);
            if scrubbed != bytes {
                files::replace(&path, scrubbed)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::tests::folder;
    use super::*;
    use crate::logic::book::tests::punishment;
    use crate::logic::book::{Entry, Kind, Punishment};

    fn give(core: &Arc<Core>, kind: Kind, target: u128, until: Option<u64>) {
        core.change(|change| {
            let id = change.book.next_id();
            let p: Punishment = punishment(id, kind, target, until);
            assert!(change.record(&Entry::Punish(p)));
        });
    }

    #[test]
    fn the_history_goes_from_the_records_and_the_copies() {
        let dir = folder("forget");
        let core = Arc::new(Core::open(dir.clone()));
        give(&core, Kind::Ban, 7, None);
        give(&core, Kind::Kick, 8, None);
        give(&core, Kind::Warning, 7, Some(2000));
        let copy = dir.join("data/journal.damaged-1.jsonl");
        std::fs::copy(dir.join("data/journal.jsonl"), &copy).unwrap();
        std::fs::write(dir.join("data/lockdown.tmp"), "P7").unwrap();
        let gone = Forgotten {
            removed: 1,
            kept: 1,
        };
        assert_eq!(core.forgettable(7), gone);
        assert_eq!(core.forget(7).unwrap(), Some(gone));
        assert!(!std::fs::read_to_string(&copy).unwrap().contains("P7"));
        assert!(!dir.join("data/lockdown.tmp").exists());
        // The deleted warning had the highest id.
        assert_eq!(core.book().next_id(), 4);
        let core = Core::open(dir.clone());
        assert_eq!(core.book().next_id(), 4);
        assert_eq!(core.book().history(7).len(), 1);
        assert_eq!(core.book().history(8).len(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damaged_records_are_not_rewritten() {
        let dir = folder("forget-damaged");
        let journal = dir.join("data/journal.jsonl");
        std::fs::write(&journal, "{broken\n").unwrap();
        let core = Core::open(dir.clone());
        assert_eq!(core.forget(7).unwrap(), None);
        assert_eq!(std::fs::read_to_string(&journal).unwrap(), "{broken\n");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
