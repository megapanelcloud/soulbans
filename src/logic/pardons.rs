//! Bans being lifted: a read of the server's ban list from before its entry was gone must not
//! bring one back.

use std::collections::HashMap;

/// Per player, when its entry was gone; none while the lift is under way.
#[derive(Debug, Default)]
pub struct Pardons(HashMap<u128, Option<u64>>);

impl Pardons {
    pub fn begin(&mut self, player: u128) {
        self.0.insert(player, None);
    }

    /// The entry is off the list at `now` (milliseconds).
    pub fn done(&mut self, player: u128, now: u64) {
        self.0.insert(player, Some(now));
    }

    /// Nothing was lifted.
    pub fn cancel(&mut self, player: u128) {
        self.0.remove(&player);
    }

    /// Whether what a read at `read_at` saw for the player may be of a ban lifted since.
    pub fn stale(&self, player: u128, read_at: u64) -> bool {
        match self.0.get(&player) {
            Some(Some(gone)) => *gone >= read_at,
            Some(None) => true,
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_from_before_the_entry_was_gone_is_stale() {
        let mut pardons = Pardons::default();
        assert!(!pardons.stale(1, 100));
        pardons.begin(1);
        assert!(pardons.stale(1, 100) && !pardons.stale(2, 100));
        pardons.done(1, 200);
        assert!(pardons.stale(1, 150));
        // A ban given after that is read after it.
        assert!(!pardons.stale(1, 201));
        pardons.begin(1);
        pardons.cancel(1);
        assert!(!pardons.stale(1, 150));
    }
}
