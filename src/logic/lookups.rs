//! How often the web page may make the server ask the account service.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Lookups that run at once. The plugin's other places for web requests stay free.
const RUNNING: usize = 2;

/// Shortest time between two lookups of one user.
const GAP: Duration = Duration::from_secs(3);

/// Lookups of one user within [`WINDOW`], so that one cannot lock the others out.
const PER_USER: usize = 8;

/// Lookups of all users together within [`WINDOW`], so that invented names cannot use up what
/// the server may ask.
const PER_WINDOW: usize = 20;

const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Lookups {
    /// Who has one running; the console is 0.
    running: Vec<u128>,
    /// Who started the lookups of the current window, and when.
    recent: VecDeque<(u128, Instant)>,
}

impl Lookups {
    /// Whether this user may start one now. If so it counts as running until [`Lookups::end`].
    pub fn start(&mut self, user: u128, now: Instant) -> bool {
        let since = |at: Instant| now.saturating_duration_since(at);
        while self
            .recent
            .front()
            .is_some_and(|&(_, at)| since(at) >= WINDOW)
        {
            self.recent.pop_front();
        }
        let own = || self.recent.iter().filter(|(by, _)| *by == user);
        let free = self.running.len() < RUNNING
            && !self.running.contains(&user)
            && self.recent.len() < PER_WINDOW
            && own().count() < PER_USER
            && own().all(|&(_, at)| since(at) >= GAP);
        if free {
            self.running.push(user);
            self.recent.push_back((user, now));
        }
        free
    }

    pub fn end(&mut self, user: u128) {
        self.running.retain(|by| *by != user);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_waits_and_only_two_run_at_once() {
        let mut lookups = Lookups::default();
        let start = Instant::now();
        let later = start + GAP;
        assert!(lookups.start(1, start));
        assert!(!lookups.start(1, later), "one of the same user is running");
        assert!(lookups.start(2, start));
        assert!(!lookups.start(3, start), "two are running");
        lookups.end(2);
        assert!(lookups.start(3, start));
        lookups.end(1);
        lookups.end(3);
        assert!(!lookups.start(1, start + Duration::from_secs(2)));
        assert!(lookups.start(1, later));
    }

    #[test]
    fn one_user_cannot_lock_out_the_others() {
        let mut lookups = Lookups::default();
        let start = Instant::now();
        for turn in 0..PER_USER as u32 {
            assert!(lookups.start(1, start + GAP * turn));
            lookups.end(1);
        }
        assert!(!lookups.start(1, start + GAP * 9));
        assert!(lookups.start(2, start + GAP * 9));
        lookups.end(2);
        assert!(lookups.start(1, start + WINDOW));
    }

    #[test]
    fn all_users_together_are_limited() {
        let mut lookups = Lookups::default();
        let start = Instant::now();
        for user in 0..PER_WINDOW {
            assert!(lookups.start(user as u128, start));
            lookups.end(user as u128);
        }
        assert!(!lookups.start(99, start + Duration::from_secs(10)));
        assert!(lookups.start(99, start + WINDOW));
    }
}
