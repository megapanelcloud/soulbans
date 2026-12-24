//! Taking a player's history out of the lines of a journal or of a copy of it.

use std::collections::{HashMap, HashSet};

use super::book::{Entry, Punishment};
use super::journal::line;

/// The punishments of each id in the file, as they were after their last change.
fn punishments(bytes: &[u8]) -> HashMap<u64, Punishment> {
    let mut found = HashMap::new();
    for text in bytes.split(|&b| b == b'\n') {
        match serde_json::from_slice::<Entry>(text.trim_ascii()) {
            Ok(Entry::Punish(p)) => {
                found.insert(p.id, p);
            }
            Ok(Entry::Lift { id, lift }) => {
                if let Some(p) = found.get_mut(&id) {
                    p.lifted = Some(lift);
                }
            }
            _ => {}
        }
    }
    found
}

/// The file without the lines about `target`, except, with `keep_at`, those of punishments in
/// force then. Lines that cannot be read stay as they are: nobody knows whom they are about.
pub fn scrub(bytes: &[u8], target: u128, keep_at: Option<u64>) -> Vec<u8> {
    let found = punishments(bytes);
    let in_force = |p: &Punishment| keep_at.is_some_and(|at| p.is_active(at));
    let theirs = found.values().filter(|p| p.target == target);
    let (kept, gone): (Vec<_>, Vec<_>) = theirs.partition(|p| in_force(p));
    let gone: HashSet<u64> = gone.iter().map(|p| p.id).collect();
    let mut out = Vec::new();
    // A later name of the player, for what stays.
    let mut name = None;
    for part in bytes.split_inclusive(|&b| b == b'\n') {
        match serde_json::from_slice::<Entry>(part.trim_ascii()) {
            Ok(Entry::Punish(p)) if gone.contains(&p.id) => {}
            Ok(Entry::Lift { id, .. } | Entry::Told { id }) if gone.contains(&id) => {}
            Ok(entry @ Entry::Name { target: t, .. }) if t == target => name = Some(entry),
            // A punishment given after a rename has the newer name.
            Ok(Entry::Punish(p)) if p.target == target => {
                name = None;
                out.extend_from_slice(part);
            }
            _ => out.extend_from_slice(part),
        }
    }
    // After all of the player's lines: a name needs a punishment before it.
    if let Some(name) = name.filter(|_| !kept.is_empty()) {
        if !out.ends_with(b"\n") {
            out.push(b'\n');
        }
        out.extend_from_slice(line(&name).as_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::tests::punishment;
    use crate::logic::book::{Actor, Kind, Lift};
    use crate::logic::journal::read;

    fn file() -> String {
        let lift = Lift {
            by: Actor {
                id: None,
                name: "Console".to_owned(),
            },
            at: 2000,
        };
        let name = |target| Entry::Name {
            target,
            name: format!("New{target}"),
        };
        [
            Entry::Punish(punishment(1, Kind::Ban, 7, None)),
            Entry::Lift { id: 1, lift },
            Entry::Punish(punishment(2, Kind::Warning, 7, Some(3000))),
            Entry::Punish(punishment(3, Kind::Mute, 7, None)),
            name(7),
            Entry::Punish(punishment(4, Kind::Kick, 8, None)),
            name(8),
        ]
        .map(|e| line(&e))
        .concat()
    }

    #[test]
    fn only_what_is_in_force_stays() {
        let text = String::from_utf8(scrub(file().as_bytes(), 7, Some(5000))).unwrap();
        let loaded = read(text.as_bytes());
        assert!(loaded.bad.is_empty(), "{text}");
        let ids: Vec<u64> = loaded.book.history(7).iter().map(|p| p.id).collect();
        assert_eq!(ids, [3]);
        assert_eq!(loaded.book.name(7), Some("New7"));
        assert_eq!(loaded.book.history(8).len(), 1);
    }

    #[test]
    fn a_copy_loses_every_line_of_the_player_and_keeps_the_others() {
        // Snapshots of one punishment repeat in a lockdown's records; damaged lines stay.
        let again = line(&Entry::Punish(punishment(3, Kind::Mute, 7, None)));
        let text = file() + &again + "{broken\n";
        let out = String::from_utf8(scrub(text.as_bytes(), 7, None)).unwrap();
        assert!(!out.contains("P7") && !out.contains("New7") && !out.contains("\"id\":1,"));
        assert!(out.contains("P8") && out.contains("New8") && out.ends_with("{broken\n"));
    }
}
