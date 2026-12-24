//! `soulbans.exempt`: asked of the server while a player is here, remembered for later.

use std::path::Path;
use std::sync::{Arc, Mutex};

use soulshale_plugin::services::Groups;
use soulshale_plugin::{ErrorCode, Player, Uuid, error, scheduler, warn};

use crate::actions::is_online;
use crate::core::{Core, lock};
use crate::logic::protection::{Marks, Protection, protection};
use crate::storage::journal::Journal;

/// What was last seen, and where it is kept.
pub struct Staff {
    marks: Mutex<Marks>,
    file: Journal,
}

impl Staff {
    pub fn open(dir: &Path) -> Staff {
        let file = Journal::of_protection(dir);
        let path = file.path().display().to_string();
        let marks = match file.read() {
            Ok(bytes) => {
                let (marks, bad) = Marks::read(&bytes);
                if bad > 0 {
                    warn!("{path}: {bad} lines cannot be read and are skipped");
                }
                // The next line must not end up on a cut off one.
                if !bytes.is_empty() && !bytes.ends_with(b"\n") {
                    file.queue("\n");
                }
                marks
            }
            Err(e) => {
                error!("{path} cannot be read, who was protected is not known: {e}");
                Marks::default()
            }
        };
        Staff {
            marks: Mutex::new(marks),
            file,
        }
    }

    pub fn write(&self) {
        if let Err(e) = self.file.flush() {
            error!("{} cannot be written: {e}", self.file.path().display());
        }
    }
}

/// Whether the permission plugin has the player's rights at hand. Without them it says no to
/// everything, after a reload of it for example, and that is not to be remembered.
fn loaded(player: Uuid) -> bool {
    match Groups::of(player, "") {
        Ok(groups) => !groups.is_empty(),
        // No plugin with groups: whoever answers, answers.
        Err(e) => e.code() == ErrorCode::NotFound,
    }
}

/// The server's answer for the right; none when it cannot say.
fn asked(player: Uuid) -> Option<bool> {
    Player::new(player)
        .has_permission("soulbans.exempt")
        .map_err(|e| warn!("a permission cannot be checked: {e}"))
        .ok()
}

/// Remembers whether a player who is here is protected.
pub fn note(core: &Arc<Core>, player: Uuid) {
    let Some(exempt) = asked(player) else {
        return;
    };
    if !exempt && !loaded(player) {
        return;
    }
    let line = lock(&core.staff.marks).set(player.to_u128(), exempt);
    let Some(line) = line else {
        return;
    };
    core.staff.file.queue(&line);
    let writer = Arc::clone(core);
    if let Err(e) = scheduler::run_async(move || writer.staff.write()) {
        // Also as the server stops.
        warn!("protection is written at once: {e}");
        core.staff.write();
    }
}

pub fn check(core: &Core, player: Uuid) -> Protection {
    let online = is_online(player) && loaded(player);
    let remembered = lock(&core.staff.marks).get(player.to_u128());
    protection(online, asked(player), remembered)
}
