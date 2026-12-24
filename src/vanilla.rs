//! The server's ban list is a copy of this plugin's bans, so that they hold when the plugin is
//! not loaded. What others put there (`/minecraft:ban` on the console, an edited file, another
//! plugin) is taken over into the records and then replaced by the copy.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use soulshale_plugin::abi::server::{AccessEntry, access_list};
use soulshale_plugin::{OfflinePlayer, Owner, Result, Uuid, error, info, raw, scheduler, warn};

use crate::core::{Core, now};
use crate::logic::book::{Actor, Entry, Kind, Lift, Punishment};
use crate::logic::mirror::{self, Import};
use crate::logic::vanilla::{Listed, read};

/// Ticks a fresh ban waits before it is copied: its own ban screen has to arrive first, since
/// the server kicks with its own text when its list gets the player.
const SETTLE: u64 = 20;

/// How long an online player is left to that screen, in milliseconds.
const KICK_TIME: u64 = 5000;

fn listed() -> Result<Vec<Listed>> {
    let entries = raw::strings(|out| raw::server::ban_entries(access_list::BAN, out))?;
    let read_entry = |json: &String| {
        let listed = read(json);
        if listed.is_none() {
            warn!("an entry of the server's ban list cannot be read and stays there");
        }
        listed
    };
    Ok(entries.iter().filter_map(read_entry).collect())
}

/// Brings records and list in step. `skip_fresh`: leave a player alone who is being kicked.
/// Nothing is taken over or written while the records are damaged.
pub fn sync(core: &Arc<Core>, skip_fresh: bool) {
    if core.in_lockdown() || core.syncing.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Err(e) = bring_in_step(core, skip_fresh) {
        error!("the server's ban list cannot be read: {e}");
    }
    core.syncing.store(false, Ordering::Release);
}

/// Syncs once a fresh ban has had its time.
pub fn sync_soon(core: &Arc<Core>) {
    let core = Arc::clone(core);
    if let Err(e) = scheduler::run_on(Owner::Background, SETTLE, move |_| {
        sync(&core, true);
        Ok(())
    }) {
        error!("the server's ban list cannot be updated: {e}");
    }
}

fn bring_in_step(core: &Arc<Core>, skip_fresh: bool) -> Result<()> {
    let listed = listed()?;
    let taken = mirror::imports(&core.book(), &listed, now());
    if !taken.is_empty() {
        import(core, &taken);
        // On disk before the list's entries are replaced: a crash loses no ban.
        if !core.flush() {
            return Ok(());
        }
    }
    let (add, remove) = {
        let book = core.book();
        let difference = mirror::difference(&book, &listed, now());
        let add: Vec<Punishment> = difference.add.into_iter().cloned().collect();
        (add, difference.remove)
    };
    for uuid in remove {
        pardon(uuid);
    }
    let online = |uuid| skip_fresh && crate::actions::is_online(Uuid::from_u128(uuid));
    for ban in add {
        if now().saturating_sub(ban.at) < KICK_TIME && online(ban.target) {
            continue;
        }
        if let Err(e) = copy(&ban) {
            warn!(
                "the ban of {} cannot be put on the server's list: {e}",
                ban.name
            );
        }
    }
    Ok(())
}

/// Puts a ban on the server's list, over an older entry of the player.
fn copy(ban: &Punishment) -> Result<()> {
    let reason = mirror::mark(ban);
    let entry = AccessEntry {
        size: soulshale_plugin::record_size::<AccessEntry>(),
        list: access_list::BAN,
        player: Uuid::from_u128(ban.target),
        name: soulshale_plugin::abi::Str::new(&ban.name),
        reason: soulshale_plugin::abi::Str::new(&reason),
    };
    raw::server::access_set(&entry, true)
}

fn pardon(uuid: u128) {
    if let Err(e) = OfflinePlayer::of(Uuid::from_u128(uuid)).pardon() {
        warn!("an entry cannot be taken off the server's ban list: {e}");
    }
}

/// Takes the copy of a ban that just ran out off the list, so that the server's own check does
/// not turn the player away until the next sync.
pub fn release(core: &Arc<Core>, player: Uuid) {
    let target = player.to_u128();
    let had_bans = core
        .book()
        .history(target)
        .iter()
        .any(|p| p.kind == Kind::Ban);
    if core.in_lockdown() || !had_bans {
        return;
    }
    if !OfflinePlayer::of(player).is_banned().unwrap_or(false) {
        return;
    }
    let listed = match listed() {
        Ok(listed) => listed,
        Err(e) => {
            warn!("the server's ban list cannot be read: {e}");
            return;
        }
    };
    let over = mirror::difference(&core.book(), &listed, now())
        .remove
        .contains(&target);
    if over {
        pardon(target);
    }
}

/// Records the listed bans in one step; one in force that lasts as long stays as it is.
fn import(core: &Arc<Core>, taken: &[Import]) {
    core.change(|change| {
        for Import { ban, lost } in taken {
            let at = now();
            let end = |until: Option<u64>| until.unwrap_or(u64::MAX);
            let by = Actor {
                id: None,
                name: ban.source.clone(),
            };
            if let Some(p) = change.book.longest(ban.uuid, Kind::Ban, at) {
                if end(p.until) >= end(ban.until) {
                    continue;
                }
                let id = p.id;
                let lift = Lift { by: by.clone(), at };
                change.record(&Entry::Lift { id, lift });
            }
            if *lost {
                warn!(
                    "the server's list has a ban of {} that is not in the records (were they \
                     lost or restored from an older copy?), it is taken over again",
                    ban.name
                );
            } else {
                info!(
                    "the ban of {} is taken over from the server's list",
                    ban.name
                );
            }
            let id = change.book.next_id();
            change.record(&Entry::Punish(Punishment {
                id,
                kind: Kind::Ban,
                target: ban.uuid,
                name: ban.name.clone(),
                by,
                reason: crate::actions::clean_reason(&ban.reason),
                at,
                until: ban.until,
                lifted: None,
                untold: false,
                locale: None,
            }));
        }
    });
}
