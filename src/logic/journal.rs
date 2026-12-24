//! The journal as text: one entry per line, appended and never rewritten in normal use.

use super::book::{Book, Entry, Punishment};

/// What reading a journal gave.
#[derive(Debug, Default)]
pub struct Loaded {
    pub book: Book,
    /// Lines (from 1) that cannot be used: what they said is missing from the book.
    pub bad: Vec<usize>,
    /// The last line was cut off while it was written and is dropped.
    pub torn: bool,
    /// The text to keep: the good lines, each ended.
    pub kept: String,
}

/// One entry as its line.
pub fn line(entry: &Entry) -> String {
    // Writing these plain types into a string cannot fail.
    let mut line = serde_json::to_string(entry).unwrap_or_default();
    line.push('\n');
    line
}

/// The punishments of a lockdown's records, each line one as it was after a change, and how
/// many lines cannot be read.
pub fn snapshots(bytes: &[u8]) -> (Vec<Punishment>, usize) {
    let mut found = Vec::new();
    let mut bad = 0;
    for part in bytes.split_inclusive(|&b| b == b'\n') {
        match serde_json::from_slice::<Entry>(part.trim_ascii()) {
            Ok(Entry::Punish(punishment)) => found.push(punishment),
            // A cut off last line is the normal end of a crash.
            _ if part.ends_with(b"\n") && !part.trim_ascii().is_empty() => bad += 1,
            _ => {}
        }
    }
    (found, bad)
}

pub fn read(bytes: &[u8]) -> Loaded {
    let mut loaded = Loaded::default();
    let parts: Vec<&[u8]> = bytes.split_inclusive(|&b| b == b'\n').collect();
    for (number, part) in (1..).zip(&parts) {
        let ended = part.ends_with(b"\n");
        let text = part.trim_ascii();
        if text.is_empty() {
            continue;
        }
        let used = serde_json::from_slice::<Entry>(text).is_ok_and(|e| loaded.book.apply(&e));
        if used {
            loaded.kept.push_str(&String::from_utf8_lossy(text));
            loaded.kept.push('\n');
        } else if ended {
            loaded.bad.push(number);
        } else {
            loaded.torn = true;
        }
    }
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::Kind;
    use crate::logic::book::tests::punishment;

    fn ban(id: u64) -> String {
        line(&Entry::Punish(punishment(
            id,
            Kind::Ban,
            u128::from(id),
            None,
        )))
    }

    #[test]
    fn what_is_written_is_read_back() {
        let text = ban(1) + &ban(2) + &line(&Entry::Told { id: 1 });
        let loaded = read(text.as_bytes());
        assert!(loaded.bad.is_empty() && !loaded.torn);
        assert_eq!(loaded.kept, text);
        assert_eq!(loaded.book.bans(0).len(), 2);
    }

    #[test]
    fn a_damaged_line_is_reported_and_the_others_count() {
        let text = ban(1) + "{\"op\":\"pun\u{fffd}\n" + &ban(3);
        let loaded = read(text.as_bytes());
        assert_eq!(loaded.bad, [2]);
        assert!(!loaded.torn);
        assert_eq!(loaded.book.bans(0).len(), 2);
    }

    #[test]
    fn a_cut_off_last_line_is_dropped() {
        let text = ban(1) + "{\"op\":\"punish\",\"id\":2";
        let loaded = read(text.as_bytes());
        assert!(loaded.torn && loaded.bad.is_empty());
        assert_eq!(loaded.kept, ban(1));
    }

    #[test]
    fn a_whole_last_line_without_its_end_counts() {
        let text = ban(1) + ban(2).trim_end();
        let loaded = read(text.as_bytes());
        assert!(!loaded.torn && loaded.bad.is_empty());
        assert_eq!(loaded.kept, ban(1) + &ban(2));
    }

    #[test]
    fn bytes_that_are_no_text_are_a_bad_line() {
        let mut bytes = ban(1).into_bytes();
        bytes.extend([0, 0xff, b'\n']);
        assert_eq!(read(&bytes).bad, [2]);
    }
}
