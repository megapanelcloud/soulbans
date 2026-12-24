//! Who is protected from punishments, also while away: permission plugins only answer for
//! players who are online, so what was last seen is remembered.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::book::uuid_text;

/// What is known about a player's protection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    Protected,
    Free,
    /// Away and never seen: nobody can say.
    Unknown,
}

/// `answer`: what the server says about the right now, none when it cannot. A yes always
/// protects. A no only counts for a player who is online, since permission plugins do not
/// know players who are away.
pub fn protection(online: bool, answer: Option<bool>, remembered: Option<bool>) -> Protection {
    let known = match (online, answer) {
        (_, Some(true)) => Some(true),
        (true, Some(false)) => Some(false),
        _ => remembered,
    };
    match known {
        Some(true) => Protection::Protected,
        Some(false) => Protection::Free,
        None => Protection::Unknown,
    }
}

#[derive(Serialize, Deserialize)]
struct Line {
    #[serde(with = "uuid_text")]
    player: u128,
    exempt: bool,
}

/// Whether each player seen was protected, as of the last look.
#[derive(Debug, Default)]
pub struct Marks(HashMap<u128, bool>);

impl Marks {
    /// The lines of the file, the later ones counting; unreadable ones are skipped and counted.
    pub fn read(bytes: &[u8]) -> (Marks, usize) {
        let mut marks = Marks::default();
        let mut bad = 0;
        for text in bytes.split(|&b| b == b'\n').map(<[u8]>::trim_ascii) {
            match serde_json::from_slice::<Line>(text) {
                Ok(line) => {
                    marks.0.insert(line.player, line.exempt);
                }
                Err(_) if !text.is_empty() => bad += 1,
                Err(_) => {}
            }
        }
        (marks, bad)
    }

    pub fn get(&self, player: u128) -> Option<bool> {
        self.0.get(&player).copied()
    }

    /// Takes in what was seen; the line to append when it is news.
    pub fn set(&mut self, player: u128, exempt: bool) -> Option<String> {
        if self.0.insert(player, exempt) == Some(exempt) {
            return None;
        }
        // Writing these plain types into a string cannot fail.
        let mut line = serde_json::to_string(&Line { player, exempt }).unwrap_or_default();
        line.push('\n');
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_away_is_judged_by_what_was_seen_last() {
        use Protection::{Free, Protected, Unknown};
        // Online the server's answer counts; without one, the memory does.
        assert_eq!(protection(true, Some(false), Some(true)), Free);
        assert_eq!(protection(true, None, Some(true)), Protected);
        assert_eq!(protection(true, None, None), Unknown);
        // Away, a no is only the default of a permission plugin that does not know the player.
        assert_eq!(protection(false, Some(false), Some(true)), Protected);
        assert_eq!(protection(false, Some(false), Some(false)), Free);
        assert_eq!(protection(false, Some(false), None), Unknown);
        // An operator, also one made while away.
        assert_eq!(protection(false, Some(true), Some(false)), Protected);
    }

    #[test]
    fn what_was_seen_is_read_back_and_only_news_are_written() {
        let mut marks = Marks::default();
        let mut file = marks.set(1, true).unwrap();
        file += &marks.set(2, false).unwrap();
        assert_eq!(marks.set(1, true), None);
        file += &marks.set(1, false).unwrap();
        file += "{broken\n";
        let (read, bad) = Marks::read(file.as_bytes());
        assert_eq!(
            (read.get(1), read.get(2), read.get(3)),
            (Some(false), Some(false), None)
        );
        assert_eq!(bad, 1);
    }
}
