//! The server's ban list as a copy of the bans in force, so that they hold without the plugin.
//! An entry of this plugin says so at the end of its reason. What is to be taken over from the
//! list and what is to be written there is worked out here.

use std::collections::HashMap;

use super::book::{Book, Kind, Punishment};
use super::time;
use super::vanilla::Listed;

const MARK: &str = "(SoulBans #";

/// The reason of a ban as the server's list gets it. The end is written for those who read the
/// list: the server itself cannot end such an entry.
pub fn mark(ban: &Punishment) -> String {
    let end = match ban.until {
        // Rounded up to the minute the date is written in.
        Some(until) => format!("ends {}", time::date(until.saturating_add(59_999))),
        None => "permanent".to_owned(),
    };
    let mark = format!("{MARK}{}, {end})", ban.id);
    if ban.reason.is_empty() {
        mark
    } else {
        format!("{} {mark}", ban.reason)
    }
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
            if known(book, entry, &mark) {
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
