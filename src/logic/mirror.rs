//! The server's ban list as a copy of the bans in force, so that they hold without the plugin.
//! An entry of this plugin says so at the end of its reason. What is to be taken over from the
//! list and what is to be written there is worked out here.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};

use super::book::{Book, Kind, Punishment};
use super::time;
use super::vanilla::Listed;

const MARK: &str = "(SoulBans #";

/// Entries written to the list in one pass: the server rewrites its file for each one.
const BATCH: usize = 200;

/// The reason of a ban as the server's list gets it. The end is written for those who read the
/// list: the server itself cannot end such an entry.
pub fn mark(ban: &Punishment) -> String {
    let end = match ban.until {
        Some(until) => format!("ends {}", time::date(written(until))),
        None => "permanent".to_owned(),
    };
    let mark = format!("{MARK}{}, {end})", ban.id);
    if ban.reason.is_empty() {
        mark
    } else {
        format!("{} {mark}", ban.reason)
    }
}

/// An end as the mark has it: rounded up to the minute the date is written in.
fn written(until: u64) -> u64 {
    until.saturating_add(59_999) / 60_000 * 60_000
}

/// The end an entry of the list stands for; none: it has none.
fn end_of(listed: &Listed) -> Option<u64> {
    read_mark(&listed.reason).map_or(listed.until, |mark| mark.until)
}

#[derive(Debug, PartialEq, Eq)]
struct Mark<'a> {
    reason: &'a str,
    id: u64,
    until: Option<u64>,
}

fn read_mark(listed: &str) -> Option<Mark<'_>> {
    let (reason, mark) = listed.rsplit_once(MARK)?;
    let (id, end) = mark.strip_suffix(')')?.split_once(", ")?;
    let until = match end.strip_prefix("ends ") {
        Some(date) => {
            let date = date.strip_suffix(" UTC")?;
            Some(time::parse_list_date(&format!("{date}:00 +0000"))?)
        }
        None if end == "permanent" => None,
        None => return None,
    };
    Some(Mark {
        reason: reason.trim_end(),
        id: id.parse().ok()?,
        until,
    })
}

/// Whether the entry is this plugin's copy of a ban it knows.
fn known(book: &Book, listed: &Listed, mark: &Mark<'_>) -> bool {
    book.get(mark.id)
        .is_some_and(|p| p.kind == Kind::Ban && p.target == listed.uuid)
}

/// A ban of the list that the records lack.
#[derive(Debug, PartialEq, Eq)]
pub struct Import {
    pub ban: Listed,
    /// It is a copy of a ban of this plugin: its records are gone or older than the list.
    pub lost: bool,
}

/// What the records have to take over: entries of others, and copies of bans they do not know.
pub fn imports(book: &Book, listed: &[Listed], now: u64) -> Vec<Import> {
    let import = |entry: &Listed| {
        let mut ban = entry.clone();
        let mark = read_mark(&entry.reason);
        let lost = mark.is_some();
        if let Some(mark) = mark {
            // A ban put back after a restored backup may have a new id.
            let covered = |p: &Punishment| {
                p.until.map_or(u64::MAX, written) >= mark.until.unwrap_or(u64::MAX)
            };
            if known(book, entry, &mark)
                || book
                    .longest(entry.uuid, Kind::Ban, now)
                    .is_some_and(covered)
            {
                return None;
            }
            ban.reason = mark.reason.to_owned();
            ban.until = mark.until;
        }
        let in_force = ban.until.is_none_or(|until| until > now);
        in_force.then_some(Import { ban, lost })
    };
    listed.iter().filter_map(import).collect()
}

/// [`imports`] for one player.
pub fn imports_of(book: &Book, listed: &[Listed], player: u128, now: u64) -> Vec<Import> {
    let mut taken = imports(book, listed, now);
    taken.retain(|import| import.ban.uuid == player);
    taken
}

/// What may be written while the records are damaged: bans given since `since`, and none over
/// an entry that lasts longer, since that may be all that is left of its records.
pub fn given_since<'a>(
    book: &'a Book,
    listed: &[Listed],
    since: u64,
    now: u64,
) -> Vec<&'a Punishment> {
    let ends: HashMap<u128, u64> = listed
        .iter()
        .map(|l| (l.uuid, end_of(l).unwrap_or(u64::MAX)))
        .collect();
    let shortens = |ban: &Punishment| {
        let end = ban.until.map_or(u64::MAX, written);
        ends.get(&ban.target).is_some_and(|&there| there > end)
    };
    let mut add = difference(book, listed, now).add;
    add.retain(|ban| ban.at >= since && !shortens(ban));
    add
}

/// The bans in force the list has no entry for at all.
pub fn unlisted<'a>(book: &'a Book, listed: &[Listed], now: u64) -> Vec<&'a Punishment> {
    let there: HashSet<u128> = listed.iter().map(|l| l.uuid).collect();
    let mut bans = book.bans(now);
    bans.retain(|ban| !there.contains(&ban.target));
    bans
}

/// What a stop still copies of `add`: bans given since `since`. One that only stands for an
/// entry of another, taken over just now, already keeps its player out and waits.
pub fn last_moment<'a>(
    add: Vec<&'a Punishment>,
    listed: &[Listed],
    since: u64,
) -> Vec<&'a Punishment> {
    let others: HashSet<u128> = listed
        .iter()
        .filter(|l| read_mark(&l.reason).is_none())
        .map(|l| l.uuid)
        .collect();
    let mut last = add;
    last.retain(|ban| ban.at >= since && !others.contains(&ban.target));
    last
}

/// Writes a pass's entries one by one: not more than a batch, and none once told to stop.
pub fn pass<T>(items: impl IntoIterator<Item = T>, stop: &AtomicBool, mut write: impl FnMut(T)) {
    for item in items.into_iter().take(BATCH) {
        if stop.load(Ordering::Acquire) {
            return;
        }
        write(item);
    }
}

/// Milliseconds before a read of the list within which a lift may not have reached it yet.
const LIFT_MARGIN: u64 = 2000;

/// Whether what the list held for a player, as read at `read_at`, may be of a ban lifted since:
/// taken over, it would ban again. The next pass reads anew.
pub fn outdated(book: &Book, player: u128, read_at: u64) -> bool {
    let since = read_at.saturating_sub(LIFT_MARGIN);
    let lifted = |p: &Punishment| p.lifted.as_ref().is_some_and(|l| l.at >= since);
    book.history(player)
        .iter()
        .any(|p| p.kind == Kind::Ban && lifted(p))
}

/// Missing bans named one by one in the log; more at once are only counted.
const NAMED: usize = 20;

/// What the log says about bans the list lacks.
#[derive(Debug, PartialEq, Eq)]
pub enum News {
    Nothing,
    Names,
    Count(usize),
}

/// One summary for a long backlog: `counted` holds until nothing is missing.
pub fn news(missing: usize, counted: &AtomicBool) -> News {
    if missing == 0 {
        counted.store(false, Ordering::Release);
        return News::Nothing;
    }
    if missing <= NAMED {
        return match counted.load(Ordering::Acquire) {
            true => News::Nothing,
            false => News::Names,
        };
    }
    match counted.swap(true, Ordering::AcqRel) {
        true => News::Nothing,
        false => News::Count(missing),
    }
}

/// How the list differs from the bans in force.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Difference<'a> {
    /// Bans the list lacks or has an older entry for.
    pub add: Vec<&'a Punishment>,
    /// Players whose entry has to go: this plugin's of a ban that is over, or an expired one.
    pub remove: Vec<u128>,
}

pub fn difference<'a>(book: &'a Book, listed: &[Listed], now: u64) -> Difference<'a> {
    let mut difference = Difference::default();
    let mut entries: HashMap<u128, &Listed> = listed.iter().map(|l| (l.uuid, l)).collect();
    for ban in book.bans(now) {
        let entry = entries.remove(&ban.target);
        let current = entry.and_then(|l| read_mark(&l.reason));
        if current.is_none_or(|mark| mark.id != ban.id) {
            difference.add.push(ban);
        }
    }
    let over = |entry: &Listed| {
        let mark = read_mark(&entry.reason);
        let end = mark.as_ref().map_or(entry.until, |m| m.until);
        mark.is_some_and(|m| known(book, entry, &m)) || end.is_some_and(|end| end <= now)
    };
    difference.remove = entries
        .into_values()
        .filter(|l| over(l))
        .map(|l| l.uuid)
        .collect();
    difference
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::tests::punishment;
    use crate::logic::book::{Actor, Entry, Lift};

    const NOW: u64 = 1_000_000;

    fn book(items: &[Punishment]) -> Book {
        let mut book = Book::default();
        for p in items {
            assert!(book.apply(&Entry::Punish(p.clone())));
        }
        book
    }

    fn listed(uuid: u128, reason: &str) -> Listed {
        Listed {
            uuid,
            name: format!("P{uuid}"),
            source: "Server".to_owned(),
            until: None,
            reason: reason.to_owned(),
        }
    }

    fn added(difference: &Difference<'_>) -> Vec<u64> {
        difference.add.iter().map(|p| p.id).collect()
    }

    #[test]
    fn a_copy_says_which_ban_it_is_and_when_it_ends() {
        let ban = punishment(12, Kind::Ban, 5, Some(120_000));
        let text = mark(&ban);
        assert_eq!(text, "test (SoulBans #12, ends 1970-01-01 00:02 UTC)");
        let read = read_mark(&text).unwrap();
        assert_eq!(
            (read.reason, read.id, read.until),
            ("test", 12, Some(120_000))
        );
        let mut silent = punishment(3, Kind::Ban, 5, None);
        silent.reason.clear();
        assert_eq!(mark(&silent), "(SoulBans #3, permanent)");
        assert_eq!(read_mark("spam (SoulBans #x, permanent)"), None);
        assert_eq!(read_mark("spam"), None);
    }

    #[test]
    fn bans_without_a_copy_are_written_to_the_list() {
        // An update from a version that left the list empty.
        let book = book(&[
            punishment(1, Kind::Ban, 5, None),
            punishment(2, Kind::Ban, 6, Some(NOW + 1)),
            punishment(3, Kind::Mute, 7, None),
            punishment(4, Kind::Ban, 8, Some(NOW - 1)),
        ]);
        let difference = difference(&book, &[], NOW);
        assert_eq!(added(&difference), [2, 1]);
        assert!(difference.remove.is_empty());
    }

    #[test]
    fn copies_of_bans_that_are_over_leave_the_list() {
        let lifted = punishment(1, Kind::Ban, 5, None);
        let ended = punishment(2, Kind::Ban, 6, Some(NOW - 1));
        let mut book = book(&[lifted.clone(), ended.clone()]);
        let by = Actor {
            id: None,
            name: "Console".to_owned(),
        };
        let lift = Lift { by, at: NOW };
        assert!(book.apply(&Entry::Lift { id: 1, lift }));
        let list = [listed(5, &mark(&lifted)), listed(6, &mark(&ended))];
        let mut remove = difference(&book, &list, NOW).remove;
        remove.sort_unstable();
        assert_eq!(remove, [5, 6]);
        assert!(imports(&book, &list, NOW).is_empty());
    }

    #[test]
    fn a_current_copy_stays_and_an_older_one_is_replaced() {
        let old = punishment(1, Kind::Ban, 5, Some(NOW + 1));
        let new = punishment(2, Kind::Ban, 5, None);
        let one = book(std::slice::from_ref(&new));
        let current = difference(&one, &[listed(5, &mark(&new))], NOW);
        assert_eq!(current, Difference::default());
        let two = book(&[old.clone(), new]);
        let replaced = difference(&two, &[listed(5, &mark(&old))], NOW);
        assert_eq!((added(&replaced), replaced.remove.len()), (vec![2], 0));
    }

    #[test]
    fn entries_of_others_are_taken_over_and_never_removed_while_in_force() {
        let empty = Book::default();
        let mut past = listed(6, "old");
        past.until = Some(NOW - 1);
        let list = [listed(5, "from the console"), past];
        let taken = imports(&empty, &list, NOW);
        assert_eq!(taken.len(), 1);
        assert!(!taken[0].lost);
        assert_eq!(difference(&empty, &list, NOW).remove, [6]);
    }

    #[test]
    fn a_pass_ends_after_its_batch_or_when_told_to_stop() {
        let stop = AtomicBool::new(false);
        let mut written = 0;
        pass(0..BATCH + 100, &stop, |_| written += 1);
        assert_eq!(written, BATCH);
        written = 0;
        pass(0..BATCH, &stop, |_| {
            written += 1;
            stop.store(written == 3, Ordering::Release);
        });
        assert_eq!(written, 3);
    }

    #[test]
    fn a_long_backlog_is_counted_once() {
        let counted = AtomicBool::new(false);
        assert_eq!(news(NAMED, &counted), News::Names);
        assert_eq!(news(3000, &counted), News::Count(3000));
        assert_eq!(news(2800, &counted), News::Nothing);
        assert_eq!(news(5, &counted), News::Nothing);
        assert_eq!(news(0, &counted), News::Nothing);
        assert_eq!(news(1, &counted), News::Names);
    }

    #[test]
    fn a_stop_leaves_bans_just_taken_over_to_the_next_start() {
        let mut taken = punishment(1, Kind::Ban, 5, None);
        taken.at = NOW;
        let mut new = punishment(2, Kind::Ban, 6, None);
        new.at = NOW;
        let both = book(&[taken, new]);
        let list = [listed(5, "from the console")];
        let add = difference(&both, &list, NOW).add;
        let last: Vec<u64> = last_moment(add, &list, NOW).iter().map(|p| p.id).collect();
        assert_eq!(last, [2]);
    }

    #[test]
    fn a_fresh_entry_of_another_is_taken_over_for_one_player() {
        // `/unban` right after `/minecraft:ban`, before the list was looked at.
        let empty = Book::default();
        let list = [listed(5, "console"), listed(6, "console")];
        let taken = imports_of(&empty, &list, 6, NOW);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].ban.uuid, 6);
    }

    #[test]
    fn a_ban_with_a_new_id_is_not_taken_over_again() {
        let old = punishment(9, Kind::Ban, 5, Some(NOW + 1));
        let mut renumbered = old.clone();
        renumbered.id = 20;
        let one = book(&[renumbered]);
        let list = [listed(5, &mark(&old))];
        assert!(imports(&one, &list, NOW).is_empty());
        assert_eq!(added(&difference(&one, &list, NOW)), [20]);
    }

    #[test]
    fn only_new_bans_are_written_while_the_records_are_damaged() {
        let mut old = punishment(1, Kind::Ban, 5, None);
        old.at = 10;
        let mut new = punishment(2, Kind::Ban, 6, None);
        new.at = NOW;
        let mut short = punishment(3, Kind::Ban, 7, Some(NOW + 1));
        short.at = NOW;
        let both = book(&[old, new, short]);
        // Player 7 has a permanent entry that the records may have lost.
        let list = [listed(7, "from before")];
        let add: Vec<u64> = given_since(&both, &list, NOW, NOW)
            .iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(add, [2]);
        let without: Vec<u64> = unlisted(&both, &list, NOW).iter().map(|p| p.id).collect();
        assert_eq!(without, [2, 1]);
    }

    #[test]
    fn copies_of_lost_records_come_back() {
        // No journal, or one from before the ban: the list still knows it.
        let gone = punishment(9, Kind::Ban, 5, Some(NOW + 3_600_000));
        let list = [listed(5, &mark(&gone))];
        let taken = imports(&Book::default(), &list, NOW);
        assert!(taken[0].lost);
        assert_eq!(taken[0].ban.reason, "test");
        assert_eq!(taken[0].ban.until, Some(4_620_000));
        assert!(difference(&Book::default(), &list, NOW).remove.is_empty());
        // The id belongs to somebody else by now.
        let reused = book(&[punishment(9, Kind::Ban, 8, None)]);
        assert_eq!(imports(&reused, &list, NOW).len(), 1);
    }
}
