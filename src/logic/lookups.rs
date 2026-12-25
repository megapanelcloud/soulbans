//! How often the web page may make the server ask the account service.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Lookups that run at once. The plugin's other places for web requests stay free.
const RUNNING: usize = 2;

/// Shortest time between two lookups of one user.
const GAP: Duration = Duration::from_secs(3);

/// Lookups of all users together within [`WINDOW`], so that invented names cannot use up what
/// the server may ask.
const PER_WINDOW: usize = 20;

const WINDOW: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Lookups {
    running: usize,
    /// When each user last started one; the console is 0.
    users: HashMap<u128, Instant>,
    /// When the lookups of the current window started.
    recent: VecDeque<Instant>,
}

impl Lookups {
    /// Whether this user may start one now. If so it counts as running until [`Lookups::end`].
    pub fn start(&mut self, user: u128, now: Instant) -> bool {
        let since = |at: Instant| now.saturating_duration_since(at);
        self.users.retain(|_, at| since(*at) < GAP);
        while self.recent.front().is_some_and(|&at| since(at) >= WINDOW) {
            self.recent.pop_front();
        }
        let free = self.running < RUNNING
            && self.recent.len() < PER_WINDOW
            && !self.users.contains_key(&user);
        if free {
            self.running += 1;
            self.users.insert(user, now);
            self.recent.push_back(now);
        }
        free
    }

    pub fn end(&mut self) {
        self.running = self.running.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_user_waits_and_only_two_run_at_once() {
        let mut lookups = Lookups::default();
        let start = Instant::now();
        assert!(lookups.start(1, start));
        assert!(!lookups.start(1, start + Duration::from_secs(1)));
        assert!(lookups.start(2, start));
        assert!(!lookups.start(3, start), "two are running");
        lookups.end();
        assert!(lookups.start(3, start));
        lookups.end();
        lookups.end();
        assert!(!lookups.start(1, start + Duration::from_secs(2)));
        assert!(lookups.start(1, start + GAP));
    }

    #[test]
    fn all_users_together_are_limited() {
        let mut lookups = Lookups::default();
        let start = Instant::now();
        for user in 0..PER_WINDOW {
            assert!(lookups.start(user as u128, start));
            lookups.end();
        }
        assert!(!lookups.start(99, start + Duration::from_secs(10)));
        assert!(lookups.start(99, start + WINDOW));
    }
}
