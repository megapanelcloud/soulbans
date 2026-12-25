//! The state every callback shares. Its locks are never held across a call into the server.

mod forget;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use soulshale_plugin::{error, scheduler, warn};

use crate::config::{self, Settings};
use crate::logic::book::{Book, Entry, Punishment};
use crate::logic::journal as lines;
use crate::logic::pardons::Pardons;
use crate::logic::restore::restore;
use crate::menus::Session;
use crate::protection::Staff;
use crate::storage::files;
use crate::storage::journal::Journal;
use crate::texts::{self, Texts};

pub struct Core {
    dir: PathBuf,
    settings: RwLock<Arc<Settings>>,
    texts: RwLock<Arc<Texts>>,
    book: Mutex<Book>,
    journal: Journal,
    /// What a lockdown records, until the records are sound again.
    held: Journal,
    /// Bans being lifted.
    pub pardons: Mutex<Pardons>,
    /// Who is protected from punishments.
    pub staff: Staff,
    /// When this start was.
    pub started: u64,
    /// The plugin is stopping: long work ends.
    pub stopping: AtomicBool,
    /// Records are unreadable: only operators join until someone decides.
    lockdown: AtomicBool,
    /// A look at the server's ban list is under way.
    pub syncing: AtomicBool,
    /// The bans the list lacks have been counted in the log.
    pub backlog: AtomicBool,
    /// The client language of players seen since the start.
    locales: Mutex<HashMap<u128, String>>,
    /// The players with a menu of this plugin open.
    pub menus: Mutex<HashMap<u128, Session>>,
    /// Held while the files are read in anew: the last to read is the one that stays.
    reloading: Mutex<()>,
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
    /// In a lockdown: where each punishment is also kept as it is after the change.
    held: Option<&'a Journal>,
}

impl Change<'_> {
    /// Takes an entry into the book and queues it; `false` when it does not fit.
    pub fn record(&mut self, entry: &Entry) -> bool {
        let fits = self.book.apply(entry);
        if fits {
            self.journal.queue(&lines::line(entry));
            self.hold(entry);
        }
        fits
    }

    fn hold(&self, entry: &Entry) {
        let id = match entry {
            Entry::Punish(p) => p.id,
            Entry::Lift { id, .. } | Entry::Told { id } => *id,
            Entry::Name { .. } => return,
        };
        if let (Some(held), Some(p)) = (self.held, self.book.get(id)) {
            held.queue(&lines::line(&Entry::Punish(p.clone())));
        }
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
            held: Journal::of_lockdown(&dir),
            pardons: Mutex::default(),
            staff: Staff::open(&dir),
            started: now(),
            stopping: AtomicBool::new(false),
            reloading: Mutex::default(),
            dir,
            settings: RwLock::new(Arc::new(settings)),
            texts: RwLock::new(Arc::new(texts)),
            book: Mutex::default(),
            lockdown: AtomicBool::new(false),
            syncing: AtomicBool::new(false),
            backlog: AtomicBool::new(false),
            locales: Mutex::default(),
            menus: Mutex::default(),
        };
        core.load_records();
        core
    }

    fn load_records(&self) {
        let mut book = self.read_records();
        self.take_held(&mut book);
        book.reserve(forget::last_id(&self.dir));
        *lock(&self.book) = book;
    }

    fn read_records(&self) -> Book {
        let path = self.journal.path().display().to_string();
        let bytes = match self.journal.read() {
            Ok(bytes) => bytes,
            Err(e) => {
                error!("{path} CANNOT BE READ ({e}): only operators can join");
                self.lockdown.store(true, Ordering::Release);
                // The ids in the file are unknown: minutes since 1970 are far past them, and
                // past what an earlier start like this one gave.
                let mut book = Book::default();
                book.reserve(now() / 60_000);
                return book;
            }
        };
        let mut loaded = lines::read(&bytes);
        if !loaded.bad.is_empty() || loaded.torn {
            match self.journal.back_up() {
                Ok(Some(copy)) => warn!("a copy of the records is {}", copy.display()),
                Ok(None) => {}
                Err(e) => error!("{path} could not be copied: {e}"),
            }
        }
        if !loaded.bad.is_empty() {
            error!(
                "{path} is DAMAGED (lines {:?}): bans may be missing, so only operators \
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
        loaded.book
    }

    /// Puts back what an earlier lockdown recorded and the records lack, after a backup was put
    /// in their place for example.
    fn take_held(&self, book: &mut Book) {
        let path = self.held.path().display().to_string();
        let bytes = match self.held.read() {
            Ok(bytes) if bytes.is_empty() => return,
            Ok(bytes) => bytes,
            Err(e) => {
                error!("{path} cannot be read: {e}");
                return;
            }
        };
        let (held, _) = lines::snapshots(&bytes);
        let missing = restore(book, &held);
        // While the records are damaged they are kept apart.
        if self.in_lockdown() {
            // The next line must not end up on a cut off one.
            if !bytes.ends_with(b"\n") {
                self.held.queue("\n");
            }
            return;
        }
        for entry in &missing {
            self.journal.queue(&lines::line(entry));
        }
        if !self.flush() {
            return;
        }
        if let Err(e) = self.retire_held() {
            warn!("{path} cannot be removed: {e}");
        }
    }

    /// Puts the lockdown's records away once the journal has them. A file with unreadable lines
    /// is kept under another name, where no later start takes it up again.
    fn retire_held(&self) -> std::io::Result<()> {
        let (_, bad) = lines::snapshots(&self.held.read()?);
        if bad > 0
            && let Some(copy) = self.held.back_up()?
        {
            warn!(
                "{bad} lines of the lockdown's records cannot be read; the file is kept as {}",
                copy.display()
            );
        }
        self.held.remove()
    }

    /// Accepts that unreadable records are gone. `false` when there was nothing to accept.
    pub fn recover(&self) -> std::io::Result<bool> {
        if !self.in_lockdown() {
            return Ok(false);
        }
        // Nothing can be recorded while the book is held.
        let mut book = lock(&self.book);
        self.journal.flush()?;
        let mut loaded = lines::read(&self.journal.read()?);
        let copy = self.journal.back_up()?;
        self.journal.rewrite(&loaded.kept)?;
        // What was read or given since the start and is not in the file, after a backup was put
        // there, is added again.
        let known: Vec<Punishment> = book.punishments().cloned().collect();
        for entry in restore(&mut loaded.book, &known) {
            self.journal.queue(&lines::line(&entry));
        }
        loaded.book.reserve(forget::last_id(&self.dir));
        *book = loaded.book;
        self.journal.flush()?;
        self.held.flush()?;
        self.retire_held()?;
        match copy {
            Some(copy) => warn!(
                "continuing without the unreadable records; they are in {}",
                copy.display()
            ),
            None => warn!("the records were deleted: continuing with what was known"),
        }
        self.lockdown.store(false, Ordering::Release);
        Ok(true)
    }

    pub fn in_lockdown(&self) -> bool {
        self.lockdown.load(Ordering::Acquire)
    }

    /// Reads settings and texts anew; what is wrong with them. An unreadable config.toml
    /// keeps the settings that are in force.
    pub fn reload(&self) -> Vec<String> {
        // Held over reading files only, never over a call into the server.
        let _one_at_a_time = lock(&self.reloading);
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

    /// The plugin's folder.
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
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
            held: self.in_lockdown().then_some(&self.held),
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
        let write = |journal: &Journal| {
            let written = journal.flush();
            if let Err(e) = &written {
                error!(
                    "{} CANNOT BE WRITTEN ({e}): punishments since the error are lost at a restart",
                    journal.path().display()
                );
            }
            written.is_ok()
        };
        let held = write(&self.held);
        write(&self.journal) && held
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
    let (mut found, unread) = files::languages(&folder);
    problems.extend(unread);
    // A file an earlier release wrote and nobody changed follows this release.
    for (language, content) in &mut found {
        let Some(shipped) = texts::update(language, content) else {
            continue;
        };
        match files::replace(&folder.join(format!("{language}.json")), shipped) {
            Ok(()) => shipped.clone_into(content),
            Err(e) => problems.push(format!("lang/{language}.json cannot be updated: {e}")),
        }
    }
    let (texts, wrong) = Texts::new(language, &found);
    problems.extend(wrong);
    (texts, problems)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::logic::book::tests::punishment;
    use crate::logic::book::{Actor, Kind, Lift};

    pub fn folder(name: &str) -> PathBuf {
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

    fn lift(core: &Arc<Core>, id: u64) {
        let by = Actor {
            id: None,
            name: "Console".to_owned(),
        };
        let lift = Lift { by, at: now() };
        assert!(core.change(|change| change.record(&Entry::Lift { id, lift })));
    }

    /// Damaged records under which a ban is given, one mute and one lifted ban; then a backup
    /// is put in their place that has another punishment under the id of the new ban.
    fn restored_backup(name: &str) -> (PathBuf, Arc<Core>) {
        let dir = folder(name);
        let journal = dir.join("data/journal.jsonl");
        std::fs::write(&journal, format!("{}{{broken\n", old_lines())).unwrap();
        let core = Arc::new(Core::open(dir.clone()));
        let new = ban(&core, 30);
        lift(&core, 1);
        core.change(|change| {
            let id = change.book.next_id();
            let mute = punishment(id, Kind::Mute, 40, None);
            assert!(change.record(&Entry::Punish(mute)));
        });
        let other = punishment(new, Kind::Ban, 50, None);
        let backup = old_lines() + &lines::line(&Entry::Punish(other));
        std::fs::write(&journal, backup).unwrap();
        (dir, core)
    }

    fn assert_nothing_is_lost(core: &Core) {
        assert_eq!(banned(core), [20, 30, 50]);
        assert!(core.book().longest(40, Kind::Mute, now()).is_some());
    }

    #[test]
    fn recovering_with_a_restored_backup_loses_nothing() {
        let (dir, core) = restored_backup("backup");
        assert!(core.recover().unwrap());
        assert_nothing_is_lost(&core);
        assert_nothing_is_lost(&Core::open(dir.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn restarting_with_a_restored_backup_loses_nothing() {
        let (dir, core) = restored_backup("restart");
        drop(core);
        let core = Core::open(dir.clone());
        assert!(!core.in_lockdown());
        assert_nothing_is_lost(&core);
        assert!(!dir.join("data/lockdown.jsonl").exists());
        assert_nothing_is_lost(&Core::open(dir.clone()));
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A damaged journal and a lockdown under which player 30 is banned, then `lockdown.jsonl`
    /// as `spoil` leaves it.
    fn spoilt_lockdown(name: &str, spoil: impl FnOnce(String) -> String) -> PathBuf {
        let dir = folder(name);
        let damaged = format!("{}{{broken\n", old_lines());
        std::fs::write(dir.join("data/journal.jsonl"), damaged).unwrap();
        let core = Arc::new(Core::open(dir.clone()));
        ban(&core, 30);
        let held = dir.join("data/lockdown.jsonl");
        let text = std::fs::read_to_string(&held).unwrap();
        std::fs::write(&held, spoil(text)).unwrap();
        dir
    }

    fn put_backup(dir: &std::path::Path) {
        std::fs::write(dir.join("data/journal.jsonl"), old_lines()).unwrap();
    }

    #[test]
    fn a_damaged_lockdown_file_is_put_away_and_does_not_act_again() {
        let dir = spoilt_lockdown("held-damaged", |text| text + "{broken\n");
        put_backup(&dir);
        let core = Arc::new(Core::open(dir.clone()));
        assert_eq!(banned(&core), [10, 20, 30]);
        assert!(!dir.join("data/lockdown.jsonl").exists());
        let names = std::fs::read_dir(dir.join("data")).unwrap();
        let kept = names.filter_map(Result::ok).any(|f| {
            f.file_name()
                .to_string_lossy()
                .starts_with("lockdown.damaged-")
        });
        assert!(kept);
        // The backup once more: the ban of the lockdown does not come back from that file.
        put_backup(&dir);
        assert_eq!(banned(&Core::open(dir.clone())), [10, 20]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_record_after_a_cut_off_line_survives_a_backup() {
        let dir = spoilt_lockdown("held-torn", |text| text[..text.len() / 2].to_owned());
        let core = Arc::new(Core::open(dir.clone()));
        core.change(|change| {
            let id = change.book.next_id();
            let mute = punishment(id, Kind::Mute, 40, None);
            assert!(change.record(&Entry::Punish(mute)));
        });
        drop(core);
        put_backup(&dir);
        let core = Core::open(dir.clone());
        assert!(core.book().longest(40, Kind::Mute, now()).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn recovering_without_the_file_keeps_what_is_known() {
        let dir = folder("deleted");
        let journal = dir.join("data/journal.jsonl");
        std::fs::write(&journal, format!("{}{{broken\n", old_lines())).unwrap();
        let core = Arc::new(Core::open(dir.clone()));
        std::fs::remove_file(&journal).unwrap();
        assert!(core.recover().unwrap());
        assert_eq!(banned(&core), [10, 20]);
        assert_eq!(banned(&Core::open(dir.clone())), [10, 20]);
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
