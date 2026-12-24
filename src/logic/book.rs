//! Everything ever punished: who, what, when, by whom, why, how long and who lifted it.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// What a punishment does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ban,
    Kick,
    /// A short chat block, always with an end.
    Timeout,
    /// The chat ban.
    Mute,
    Warning,
}

impl Kind {
    /// The word used in keys, permissions and lists.
    pub fn word(self) -> &'static str {
        match self {
            Kind::Ban => "ban",
            Kind::Kick => "kick",
            Kind::Timeout => "timeout",
            Kind::Mute => "mute",
            Kind::Warning => "warning",
        }
    }
}

/// Who did something: a player, or the console and the server itself (no id).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Actor {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "uuid_text::option"
    )]
    pub id: Option<u128>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lift {
    pub by: Actor,
    /// Milliseconds since 1970.
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Punishment {
    pub id: u64,
    pub kind: Kind,
    #[serde(with = "uuid_text")]
    pub target: u128,
    /// The target's name at that time.
    pub name: String,
    pub by: Actor,
    #[serde(default)]
    pub reason: String,
    /// Milliseconds since 1970.
    pub at: u64,
    /// The end in milliseconds since 1970; none: until lifted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifted: Option<Lift>,
    /// The target's client language then, for its ban screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// A warning its target has not read yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untold: bool,
}

impl Punishment {
    /// Whether it still has an effect at `now`. A kick is over as it happens.
    pub fn is_active(&self, now: u64) -> bool {
        self.kind != Kind::Kick && self.lifted.is_none() && self.until.is_none_or(|u| u > now)
    }

    /// Seconds left, rounded up; none for a permanent one.
    pub fn seconds_left(&self, now: u64) -> Option<u64> {
        self.until.map(|u| u.saturating_sub(now).div_ceil(1000))
    }
}

/// One line of the journal.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "lowercase")]
pub enum Entry {
    Punish(Punishment),
    Lift {
        id: u64,
        #[serde(flatten)]
        lift: Lift,
    },
    /// A punished player joined under another name.
    Name {
        #[serde(with = "uuid_text")]
        target: u128,
        name: String,
    },
    /// A warning was shown to its target.
    Told {
        id: u64,
    },
}

#[derive(Debug, Default)]
struct Record {
    name: String,
    /// In the order they were given.
    items: Vec<Punishment>,
}

#[derive(Debug, Default)]
pub struct Book {
    players: HashMap<u128, Record>,
    /// The target of each punishment.
    owners: HashMap<u64, u128>,
    last_id: u64,
}

impl Book {
    pub fn next_id(&self) -> u64 {
        self.last_id + 1
    }

    /// Leaves the ids up to `floor` to entries that are on disk and cannot be read.
    pub fn reserve(&mut self, floor: u64) {
        self.last_id = self.last_id.max(floor);
    }

    pub fn get(&self, id: u64) -> Option<&Punishment> {
        let owner = self.owners.get(&id)?;
        self.history(*owner).iter().find(|p| p.id == id)
    }

    /// Takes in one entry. `false` when it does not fit what is there.
    pub fn apply(&mut self, entry: &Entry) -> bool {
        match entry {
            Entry::Punish(p) => {
                if self.owners.contains_key(&p.id) {
                    return false;
                }
                self.last_id = self.last_id.max(p.id);
                self.owners.insert(p.id, p.target);
                let record = self.players.entry(p.target).or_default();
                // By time: one that is put back later may be older than what is there.
                let place = record.items.partition_point(|q| q.at <= p.at);
                if place == record.items.len() {
                    record.name.clone_from(&p.name);
                }
                record.items.insert(place, p.clone());
            }
            Entry::Lift { id, lift } => {
                let Some(p) = self.get_mut(*id) else {
                    return false;
                };
                p.lifted = Some(lift.clone());
            }
            Entry::Name { target, name } => {
                let Some(record) = self.players.get_mut(target) else {
                    return false;
                };
                record.name.clone_from(name);
            }
            Entry::Told { id } => {
                let Some(p) = self.get_mut(*id) else {
                    return false;
                };
                p.untold = false;
            }
        }
        true
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Punishment> {
        let owner = self.owners.get(&id)?;
        let record = self.players.get_mut(owner)?;
        record.items.iter_mut().find(|p| p.id == id)
    }

    pub fn punishments(&self) -> impl Iterator<Item = &Punishment> {
        self.players.values().flat_map(|record| &record.items)
    }

    /// Everybody ever punished.
    pub fn players(&self) -> impl Iterator<Item = u128> {
        self.players.keys().copied()
    }

    pub fn history(&self, target: u128) -> &[Punishment] {
        self.players
            .get(&target)
            .map_or(&[], |r| r.items.as_slice())
    }

    pub fn name(&self, target: u128) -> Option<&str> {
        self.players.get(&target).map(|r| r.name.as_str())
    }

    /// The punished player of a name, ignoring case; the latest punished when several had it.
    pub fn find_name(&self, name: &str) -> Option<(u128, &str)> {
        self.players
            .iter()
            .filter(|(_, r)| r.name.eq_ignore_ascii_case(name))
            .max_by_key(|(_, r)| r.items.last().map(|p| p.id))
            .map(|(id, r)| (*id, r.name.as_str()))
    }

    fn active(&self, target: u128, kind: Kind, now: u64) -> impl Iterator<Item = &Punishment> {
        self.history(target)
            .iter()
            .filter(move |p| p.kind == kind && p.is_active(now))
    }

    /// The active punishment of a kind that lasts longest.
    pub fn longest(&self, target: u128, kind: Kind, now: u64) -> Option<&Punishment> {
        self.active(target, kind, now)
            .max_by_key(|p| p.until.unwrap_or(u64::MAX))
    }

    /// Every active punishment of a kind, the latest last.
    pub fn all_active(&self, target: u128, kind: Kind, now: u64) -> Vec<&Punishment> {
        self.active(target, kind, now).collect()
    }

    /// The timeout or chat ban that keeps a player silent longest.
    pub fn silence(&self, target: u128, now: u64) -> Option<&Punishment> {
        [Kind::Mute, Kind::Timeout]
            .into_iter()
            .filter_map(|k| self.longest(target, k, now))
            .max_by_key(|p| p.until.unwrap_or(u64::MAX))
    }

    pub fn warnings(&self, target: u128, now: u64) -> usize {
        self.active(target, Kind::Warning, now).count()
    }

    pub fn untold(&self, target: u128) -> Vec<&Punishment> {
        self.history(target).iter().filter(|p| p.untold).collect()
    }

    /// The bans in force, the latest first.
    pub fn bans(&self, now: u64) -> Vec<&Punishment> {
        let mut bans: Vec<&Punishment> = self
            .players
            .keys()
            .filter_map(|&id| self.longest(id, Kind::Ban, now))
            .collect();
        bans.sort_by_key(|p| std::cmp::Reverse(p.id));
        bans
    }
}

/// UUIDs as their hyphenated text.
pub mod uuid_text {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn format(id: u128) -> String {
        let h = format!("{id:032x}");
        let part = |a: usize, b: usize| h.get(a..b).unwrap_or_default();
        format!(
            "{}-{}-{}-{}-{}",
            part(0, 8),
            part(8, 12),
            part(12, 16),
            part(16, 20),
            part(20, 32)
        )
    }

    pub fn parse(text: &str) -> Option<u128> {
        let hex: String = text.chars().filter(|&c| c != '-').collect();
        let valid = hex.len() == 32 && hex.chars().all(|c| c.is_ascii_hexdigit());
        valid.then(|| u128::from_str_radix(&hex, 16).ok()).flatten()
    }

    pub fn serialize<S: Serializer>(id: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format(*id))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
        let text = String::deserialize(d)?;
        parse(&text).ok_or_else(|| D::Error::custom("not a UUID"))
    }

    pub mod option {
        use serde::{Deserialize, Deserializer, Serializer, de::Error};

        #[allow(clippy::ref_option, reason = "the shape serde calls")]
        pub fn serialize<S: Serializer>(id: &Option<u128>, s: S) -> Result<S::Ok, S::Error> {
            match id {
                Some(id) => super::serialize(id, s),
                None => s.serialize_none(),
            }
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u128>, D::Error> {
            let text = Option::<String>::deserialize(d)?;
            text.map(|t| super::parse(&t).ok_or_else(|| D::Error::custom("not a UUID")))
                .transpose()
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn punishment(id: u64, kind: Kind, target: u128, until: Option<u64>) -> Punishment {
        Punishment {
            id,
            kind,
            target,
            name: format!("P{target}"),
            by: Actor {
                id: None,
                name: "Console".to_owned(),
            },
            reason: "test".to_owned(),
            at: 1000,
            until,
            lifted: None,
            untold: false,
            locale: None,
        }
    }

    fn book(items: &[Punishment]) -> Book {
        let mut book = Book::default();
        for p in items {
            assert!(book.apply(&Entry::Punish(p.clone())));
        }
        book
    }

    fn lift(id: u64) -> Entry {
        Entry::Lift {
            id,
            lift: Lift {
                by: Actor {
                    id: Some(7),
                    name: "Mod".to_owned(),
                },
                at: 2000,
            },
        }
    }

    #[test]
    fn punishments_end_on_time_or_when_lifted() {
        let mut book = book(&[
            punishment(1, Kind::Ban, 1, Some(5000)),
            punishment(2, Kind::Mute, 1, None),
        ]);
        assert!(book.longest(1, Kind::Ban, 4999).is_some());
        assert!(book.longest(1, Kind::Ban, 5000).is_none());
        assert!(book.silence(1, u64::MAX - 1).is_some());
        assert!(book.apply(&lift(2)));
        assert!(book.silence(1, 0).is_none());
        assert_eq!(book.history(1).len(), 2);
    }

    #[test]
    fn a_kick_is_never_active() {
        let book = book(&[punishment(1, Kind::Kick, 1, None)]);
        assert!(book.history(1).iter().all(|p| !p.is_active(0)));
    }

    #[test]
    fn the_longest_silence_counts() {
        let book = book(&[
            punishment(1, Kind::Timeout, 1, Some(9000)),
            punishment(2, Kind::Mute, 1, Some(5000)),
        ]);
        assert_eq!(book.silence(1, 0).map(|p| p.id), Some(1));
        assert_eq!(
            book.longest(1, Kind::Timeout, 0)
                .and_then(|p| p.seconds_left(1500)),
            Some(8)
        );
    }

    #[test]
    fn refuses_entries_that_do_not_fit() {
        let mut book = book(&[punishment(3, Kind::Warning, 1, None)]);
        assert!(!book.apply(&Entry::Punish(punishment(3, Kind::Ban, 2, None))));
        assert!(!book.apply(&lift(9)));
        assert_eq!(book.next_id(), 4);
    }

    #[test]
    fn finds_players_by_their_latest_name() {
        let mut book = book(&[punishment(1, Kind::Ban, 1, None)]);
        assert!(book.apply(&Entry::Name {
            target: 1,
            name: "Renamed".to_owned()
        }));
        assert_eq!(book.find_name("renamed"), Some((1, "Renamed")));
        assert_eq!(book.find_name("P1"), None);
    }

    #[test]
    fn lists_the_bans_in_force() {
        let book = book(&[
            punishment(1, Kind::Ban, 1, Some(10)),
            punishment(2, Kind::Ban, 2, None),
            punishment(3, Kind::Mute, 3, None),
        ]);
        let ids: Vec<u64> = book.bans(100).iter().map(|p| p.id).collect();
        assert_eq!(ids, [2]);
    }
}
