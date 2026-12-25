//! The account of a name the server never saw. The server refuses that wait in a web request,
//! and its background tasks are few and shared by all plugins: a thread of its own asks, and
//! the request waits for it for a while.

use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use soulshale_plugin::{ErrorCode, warn};

use crate::SoulBans;
use crate::actions::Target;
use crate::commands::looked_up;
use crate::core::lock;
use crate::logic::lookups::Lookups;

/// Longest wait. The server gives the service five seconds, Soul2Web a request ten.
const DEADLINE: Duration = Duration::from_secs(7);

/// How often a waiting request looks whether the server is stopping.
const STEP: Duration = Duration::from_millis(100);

pub enum Failed {
    /// No account has this name.
    Unknown,
    /// Too many lookups, here or on the whole server.
    Busy,
    /// The service did not answer; the log says more.
    NoAnswer,
}

/// Counts a lookup as running until its thread is done, even when nobody waits any longer.
struct Running(Arc<Mutex<Lookups>>, u128);

impl Drop for Running {
    fn drop(&mut self) {
        lock(&self.0).end(self.1);
    }
}

/// Asks the account service for `name` on behalf of `user` (the console is 0).
pub fn account(this: &SoulBans, user: u128, name: &str) -> Result<Target, Failed> {
    if !lock(&this.web.lookups).start(user, Instant::now()) {
        return Err(Failed::Busy);
    }
    let running = Running(Arc::clone(&this.web.lookups), user);
    let (send, receive) = mpsc::channel();
    let asked = name.to_owned();
    let spawned = thread::Builder::new()
        .name("soulbans-lookup".to_owned())
        .spawn(move || {
            let _running = running;
            // Nobody may be waiting any longer.
            let _ = send.send(looked_up(&asked));
        });
    if let Err(e) = spawned {
        warn!("a name cannot be looked up: {e}");
        return Err(Failed::NoAnswer);
    }
    let asked_at = Instant::now();
    loop {
        match receive.recv_timeout(STEP) {
            Ok(Ok(target)) => return Ok(target),
            Ok(Err(e)) => {
                return Err(match e.code() {
                    ErrorCode::NotFound | ErrorCode::InvalidArgument => Failed::Unknown,
                    ErrorCode::Limit => {
                        warn!("the account of {name} was not looked up: {e}");
                        Failed::Busy
                    }
                    _ => {
                        warn!("the account of {name} cannot be looked up: {e}");
                        Failed::NoAnswer
                    }
                });
            }
            Err(RecvTimeoutError::Timeout)
                if asked_at.elapsed() < DEADLINE && !this.core.stopping.load(Ordering::Acquire) => {
            }
            Err(_) => {
                warn!("the account of {name} cannot be looked up: no answer in time");
                return Err(Failed::NoAnswer);
            }
        }
    }
}
