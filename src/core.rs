//! The state every callback shares. Its locks are never held across a call into the server.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::{error, scheduler, warn};

use crate::config::{self, Settings};
use crate::logic::book::{Book, Entry};
use crate::logic::journal as lines;
use crate::menus::Session;
use crate::storage::files;
use crate::storage::journal::Journal;
use crate::texts::{self, Texts};

pub struct Core {
    dir: PathBuf,
    settings: RwLock<Arc<Settings>>,
    texts: RwLock<Arc<Texts>>,
    book: Mutex<Book>,
    journal: Journal,
    /// Records are unreadable: only administrators join until someone decides.
    lockdown: AtomicBool,
    /// A look at the server's ban list is under way.
    pub syncing: AtomicBool,
    /// The client language of players seen since the start.
    locales: Mutex<HashMap<u128, String>>,
    /// The players with a menu of this plugin open.
    pub menus: Mutex<HashMap<u128, Session>>,
}

/// Ids left free above the highest readable one of a damaged file.
const DAMAGED_GAP: u64 = 1000;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // Every change under these locks is one step: a panic elsewhere left the value whole.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Milliseconds since 1970.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The book while it is locked, with what is to be written down.
pub struct Change<'a> {
    pub book: MutexGuard<'a, Book>,
    journal: &'a Journal,
}

impl Change<'_> {
    /// Takes an entry into the book and queues it; `false` when it does not fit.
    pub fn record(&mut self, entry: &Entry) -> bool {
        let fits = self.book.apply(entry);
        if fits {
            self.journal.queue(&lines::line(entry));
        }
        fits
    }
}

impl Core {
    /// Reads settings, texts and records. Nothing here fails: a plugin that does not start
    /// lets banned players in.
    pub fn open(dir: PathBuf) -> Core {
        let (settings, mut problems) = read_settings(&dir).unwrap_or_else(|why| {
            error!("config.toml cannot be read, the default settings are used: {why}");
            (Settings::default(), Vec::new())
        });
        let (texts, more) = read_texts(&dir, &settings.language);
        problems.extend(more);
        for problem in problems {
            warn!("{problem}");
        }
        let core = Core {
            journal: Journal::new(&dir),
            dir,
            settings: RwLock::new(Arc::new(settings)),
            texts: RwLock::new(Arc::new(texts)),
            book: Mutex::default(),
            lockdown: AtomicBool::new(false),
            syncing: AtomicBool::new(false),
            locales: Mutex::default(),
            menus: Mutex::default(),
        };
        core.load_records();
        core
    }

    fn load_records(&self) {
        let path = self.journal.path().display().to_string();
        let bytes = match self.journal.read() {
            Ok(bytes) => bytes,
            Err(e) => {
                error!("{path} CANNOT BE READ ({e}): only administrators can join");
                self.lockdown.store(true, Ordering::Release);
                // The ids in the file are unknown: minutes since 1970 are far past them, and
                // past what an earlier start like this one gave.
                lock(&self.book).reserve(now() / 60_000);
                return;
            }
        };
        let mut loaded = lines::read(&bytes);
        if !loaded.bad.is_empty() || loaded.torn {
            match self.journal.back_up() {
                Ok(copy) => warn!("a copy of the records is {}", copy.display()),
                Err(e) => error!("{path} could not be copied: {e}"),
            }
        }
        if !loaded.bad.is_empty() {
            error!(
                "{path} is DAMAGED (lines {:?}): bans may be missing, so only administrators \
                 can join. Repair the file and restart, or run /soulbans recover to continue \
                 with the readable records",
                loaded.bad
            );
            self.lockdown.store(true, Ordering::Release);
            // An unreadable line may hold an id above all the others.
            loaded.book.reserve(loaded.book.next_id() + DAMAGED_GAP);
            if !bytes.ends_with(b"\n") {
                self.journal.queue("\n");
            }
        } else if loaded.kept.as_bytes() != bytes {
            if loaded.torn {
                warn!("{path}: the last line was cut off while it was written and is dropped");
            }
            if let Err(e) = self.journal.rewrite(&loaded.kept) {
                error!("{path} cannot be rewritten: {e}");
            }
        }
        *lock(&self.book) = loaded.book;
    }

    /// Accepts that unreadable records are gone. `false` when there was nothing to accept.
    pub fn recover(&self) -> std::io::Result<bool> {
        if !self.in_lockdown() {
            return Ok(false);
        }
        // Nothing can be recorded while the book is held.
        let mut book = lock(&self.book);
        self.journal.flush()?;
        let loaded = lines::read(&self.journal.read()?);
        let copy = self.journal.back_up()?;
        self.journal.rewrite(&loaded.kept)?;
        // Everything readable, what was recorded since the start among it.
        *book = loaded.book;
        warn!(
            "continuing without the unreadable records; they are in {}",
            copy.display()
        );
        self.lockdown.store(false, Ordering::Release);
        Ok(true)
    }

    pub fn in_lockdown(&self) -> bool {
        self.lockdown.load(Ordering::Acquire)
    }

    /// Reads settings and texts anew; what is wrong with them. An unreadable config.toml
    /// keeps the settings that are in force.
    pub fn reload(&self) -> Vec<String> {
        let (settings, mut problems) = match read_settings(&self.dir) {
            Ok((settings, problems)) => (Arc::new(settings), problems),
            Err(why) => (
                self.settings(),
                vec![format!("config.toml is not used: {why}")],
            ),
        };
        let (texts, more) = read_texts(&self.dir, &settings.language);
        problems.extend(more);
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = settings;
        *self.texts.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(texts);
        problems
    }

    pub fn settings(&self) -> Arc<Settings> {
        let settings = self.settings.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&settings)
    }

    pub fn texts(&self) -> Arc<Texts> {
        let texts = self.texts.read().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(&texts)
    }

    pub fn book(&self) -> MutexGuard<'_, Book> {
        lock(&self.book)
    }

    /// Checks and records in one step; what was recorded is written in the background.
    pub fn change<T>(self: &Arc<Self>, f: impl FnOnce(&mut Change<'_>) -> T) -> T {
        let result = f(&mut Change {
            book: lock(&self.book),
            journal: &self.journal,
        });
        let core = Arc::clone(self);
        if let Err(e) = scheduler::run_async(move || {
            core.flush();
        }) {
            error!("the records cannot be written in the background: {e}");
            self.flush();
        }
        result
    }

    /// Writes what is queued; whether the disk has it now.
    pub fn flush(&self) -> bool {
        let written = self.journal.flush();
        if let Err(e) = &written {
            error!(
                "{} CANNOT BE WRITTEN ({e}): punishments since the error are lost at a restart",
                self.journal.path().display()
            );
        }
        written.is_ok()
    }

    pub fn locale(&self, player: u128) -> Option<String> {
        lock(&self.locales).get(&player).cloned()
    }

    pub fn set_locale(&self, player: u128, locale: &str) {
        // A client names it; more than a language tag is none.
        if locale.len() <= 16 {
            lock(&self.locales).insert(player, locale.to_owned());
        }
    }
}

fn read_settings(dir: &std::path::Path) -> Result<(Settings, Vec<String>), String> {
    match files::read_text(&dir.join("config.toml")) {
        Ok(text) => config::read(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => config::read(config::DEFAULT),
        Err(e) => Err(e.to_string()),
    }
}

fn read_texts(dir: &std::path::Path, language: &str) -> (Texts, Vec<String>) {
    let folder = dir.join("lang");
    let shipped: Vec<(String, &str)> = texts::SHIPPED
        .iter()
        .map(|(name, text)| (format!("{name}.json"), *text))
        .collect();
    let shipped: Vec<(&str, &str)> = shipped.iter().map(|(n, t)| (n.as_str(), *t)).collect();
    let mut problems = Vec::new();
    if let Err(e) = files::write_missing(&folder, &shipped) {
        problems.push(format!("the language files cannot be written: {e}"));
    }
    let (found, unread) = files::languages(&folder);
    problems.extend(unread);
    let (texts, wrong) = Texts::new(language, &found);
    problems.extend(wrong);
    (texts, problems)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::tests::punishment;
    use crate::logic::book::{Kind, Punishment};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("soulbans-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        dir
    }

    fn ban(core: &Arc<Core>, target: u128) -> u64 {
        core.change(|change| {
            let id = change.book.next_id();
            let punishment = punishment(id, Kind::Ban, target, None);
            assert!(change.record(&Entry::Punish(punishment)));
            id
        })
    }

    fn banned(core: &Core) -> Vec<u128> {
        let mut banned: Vec<u128> = core.book().bans(now()).iter().map(|p| p.target).collect();
        banned.sort_unstable();
        banned
    }

    fn old_lines() -> String {
        let old = |id, target| -> Punishment { punishment(id, Kind::Ban, target, None) };
        [old(1, 10), old(2, 20)]
            .map(|p| lines::line(&Entry::Punish(p)))
            .concat()
    }

    #[test]
    fn recovering_from_an_unreadable_file_keeps_every_ban() {
        let dir = folder("unreadable");
        let journal = dir.join("data/journal.jsonl");
        // A folder in the file's place cannot be read.
        std::fs::create_dir(&journal).unwrap();
        let core = Arc::new(Core::open(dir.clone()));
        assert!(core.in_lockdown());
        std::fs::remove_dir(&journal).unwrap();
        std::fs::write(&journal, old_lines()).unwrap();
        let new = ban(&core, 30);
        assert!(new > 2, "an id of the unread file is given again");
        assert!(core.recover().unwrap());
        assert_eq!(banned(&core), [10, 20, 30]);
        assert_eq!(banned(&Core::open(dir.clone())), [10, 20, 30]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ids_of_damaged_lines_are_not_given_again() {
        let dir = folder("damaged");
        let journal = dir.join("data/journal.jsonl");
        let damaged = format!("{}{{broken\n", old_lines());
        std::fs::write(&journal, damaged).unwrap();
        let core = Arc::new(Core::open(dir.clone()));
        let new = ban(&core, 30);
        assert!(new > 1000, "{new}");
        assert!(core.recover().unwrap());
        assert_eq!(banned(&core), [10, 20, 30]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
