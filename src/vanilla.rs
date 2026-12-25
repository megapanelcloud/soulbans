//! The server's ban list is a copy of this plugin's bans, so that they hold when the plugin is
//! not loaded. What others put there (`/minecraft:ban` on the console, an edited file, another
//! plugin) is taken over into the records and then replaced by the copy.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use soulshale_plugin::abi::server::{AccessEntry, access_list};
use soulshale_plugin::{OfflinePlayer, Owner, Result, Uuid, error, info, raw, scheduler, warn};

use crate::core::{Core, lock, now};
use crate::logic::book::{Actor, Entry, Kind, Lift, Punishment};
use crate::logic::mirror::{self, Import, News};
use crate::logic::vanilla::{Listed, read};

/// Ticks a fresh ban waits before it is copied: its own ban screen has to arrive first, since
/// the server kicks with its own text when its list gets the player.
const SETTLE: u64 = 20;

/// How long an online player is left to that screen, in milliseconds.
const KICK_TIME: u64 = 5000;

/// The age in milliseconds up to which a ban counts as just given.
const LAST_MOMENT: u64 = 60_000;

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
pub fn sync(core: &Arc<Core>, skip_fresh: bool) {
    if core.syncing.swap(true, Ordering::AcqRel) {
        return;
    }
    if let Err(e) = bring_in_step(core, skip_fresh) {
        error!("the server's ban list cannot be read: {e}");
    }
    core.syncing.store(false, Ordering::Release);
}

/// Copies the bans of the last moment as the plugin stops, also while a longer pass is still
/// under way. Everything else waits for the next start.
pub fn finish(core: &Arc<Core>) {
    let listed = match listed() {
        Ok(listed) => listed,
        Err(e) => {
            error!("the server's ban list cannot be read: {e}");
            return;
        }
    };
    let since = now().saturating_sub(LAST_MOMENT);
    let add: Vec<Punishment> = {
        let book = core.book();
        let lockdown = core.in_lockdown();
        let bans = if lockdown {
            mirror::given_since(&book, &listed, since.max(core.started), now())
        } else {
            mirror::difference(&book, &listed, now()).add
        };
        let last = mirror::last_moment(bans, &listed, since);
        last.into_iter().cloned().collect()
    };
    // The flag that ends a running pass does not end this one.
    mirror::pass(add, &AtomicBool::new(false), |ban| put(&ban));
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
    let read_at = now();
    let listed = listed()?;
    // While the records are damaged nothing is taken over or removed.
    if core.in_lockdown() {
        let add: Vec<Punishment> = {
            let book = core.book();
            let add = mirror::given_since(&book, &listed, core.started, now());
            add.into_iter().cloned().collect()
        };
        write(core, add, &listed, skip_fresh);
        return Ok(());
    }
    let taken = mirror::imports(&core.book(), &listed, now());
    if !taken.is_empty() {
        import(core, &taken, read_at, mirror::LIFT_MARGIN);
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
    mirror::pass(remove, &core.stopping, pardon);
    write(core, add, &listed, skip_fresh);
    Ok(())
}

/// One pass of copies; what does not fit waits for the next one.
fn write(core: &Core, add: Vec<Punishment>, listed: &[Listed], skip_fresh: bool) {
    let entries: HashSet<u128> = listed.iter().map(|l| l.uuid).collect();
    let online = |uuid| skip_fresh && crate::actions::is_online(Uuid::from_u128(uuid));
    let due = add
        .into_iter()
        .filter(|ban| now().saturating_sub(ban.at) >= KICK_TIME || !online(ban.target));
    let due: Vec<Punishment> = due.collect();
    // A ban of this run that is just being copied for the first time is no news.
    let is_news = |ban: &Punishment| {
        let old = ban.at < core.started || now().saturating_sub(ban.at) >= LAST_MOMENT;
        old && !entries.contains(&ban.target)
    };
    let missing = due.iter().filter(|ban| is_news(ban)).count();
    let news = mirror::news(missing, &core.backlog);
    if let News::Count(count) = news {
        let names = due.iter().filter(|ban| is_news(ban)).take(mirror::NAMED);
        let names: Vec<&str> = names.map(|ban| ban.name.as_str()).collect();
        info!(
            "{count} bans in force are not on the server's ban list and are put there, up to \
             200 every five seconds; among them: {}. /banlist shows them all",
            names.join(", ")
        );
    }
    mirror::pass(due, &core.stopping, |ban| {
        // Lifted since the pass began.
        if !core.book().get(ban.id).is_some_and(|p| p.is_active(now())) {
            return;
        }
        if news == News::Names && is_news(&ban) {
            info!(
                "the ban of {0} was not on the server's ban list and is put there; to end it \
                 use /unban {0}",
                ban.name
            );
        }
        put(&ban);
    });
}

fn put(ban: &Punishment) {
    if let Err(e) = copy(ban) {
        warn!(
            "the ban of {} cannot be put on the server's list: {e}",
            ban.name
        );
    }
}

/// Puts a ban on the server's list, over an older entry of the player. The SDK's own `ban` takes
/// the name the server knows, which is none for a player it never saw.
#[expect(unsafe_code)]
fn copy(ban: &Punishment) -> Result<()> {
    let reason = mirror::mark(ban);
    let entry = AccessEntry {
        size: soulshale_plugin::record_size::<AccessEntry>(),
        list: access_list::BAN,
        player: Uuid::from_u128(ban.target),
        name: soulshale_plugin::abi::Str::new(&ban.name),
        reason: soulshale_plugin::abi::Str::new(&reason),
    };
    // SAFETY: every pointer in the record is borrowed for the call.
    unsafe { raw::server::access_set(&entry, true) }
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

/// Takes over what the list holds for one player, so that a lift right after
/// `/minecraft:ban` finds it.
pub fn take_over(core: &Arc<Core>, player: Uuid) {
    if core.in_lockdown() || !OfflinePlayer::of(player).is_banned().unwrap_or(false) {
        return;
    }
    let read_at = now();
    let listed = match listed() {
        Ok(listed) => listed,
        Err(e) => {
            warn!("the server's ban list cannot be read: {e}");
            return;
        }
    };
    let taken = mirror::imports_of(&core.book(), &listed, player.to_u128(), now());
    if !taken.is_empty() {
        // No margin: a ban put there right after a lift is to be found.
        import(core, &taken, read_at, 0);
    }
}

/// [`Core::recover`], with a warning for each ban in force the server's list did not have:
/// what was lost may be that it had been lifted.
pub fn recover(core: &Arc<Core>) -> std::io::Result<bool> {
    // Read first: the next pass puts them there.
    let listed = listed();
    if !core.recover()? {
        return Ok(false);
    }
    match listed {
        Ok(listed) => {
            let bans: Vec<(u64, String)> = {
                let book = core.book();
                let bans = mirror::unlisted(&book, &listed, now());
                bans.iter().map(|p| (p.id, p.name.clone())).collect()
            };
            for (id, name) in bans {
                warn!(
                    "the ban of {name} (#{id}) is in force but was not on the server's ban \
                     list, please check it: if it had been lifted, use /unban {name}"
                );
            }
        }
        Err(e) => warn!("the server's ban list cannot be read, check /banlist: {e}"),
    }
    sync_soon(core);
    Ok(true)
}

/// Records the listed bans in one step; one in force that lasts as long stays as it is, and so
/// does a lift made since `margin` milliseconds before the list was read at `read_at`.
fn import(core: &Arc<Core>, taken: &[Import], read_at: u64, margin: u64) {
    let since = read_at.saturating_sub(margin);
    core.change(|change| {
        for Import { ban, lost } in taken {
            if lock(&core.pardons).stale(ban.uuid, read_at)
                || mirror::outdated(&change.book, ban.uuid, since)
            {
                continue;
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tests::folder;

    #[test]
    fn a_lift_made_after_the_list_was_read_is_not_undone() {
        let dir = folder("stale-list");
        let core = Arc::new(Core::open(dir.clone()));
        let entry = Listed {
            uuid: 5,
            name: "Gina".to_owned(),
            source: "Server".to_owned(),
            until: None,
            reason: "bulk".to_owned(),
        };
        let taken = [Import {
            ban: entry,
            lost: false,
        }];
        import(&core, &taken, now(), 0);
        let read_at = now();
        core.change(|change| {
            let id = change.book.next_id() - 1;
            let by = Actor {
                id: None,
                name: "Console".to_owned(),
            };
            let lift = Lift { by, at: now() };
            assert!(change.record(&Entry::Lift { id, lift }));
        });
        // The pass that read the list before the lift.
        import(&core, &taken, read_at, mirror::LIFT_MARGIN);
        assert!(core.book().longest(5, Kind::Ban, now()).is_none());
        // A later read still has the entry: somebody banned again.
        import(&core, &taken, now() + 60_000, mirror::LIFT_MARGIN);
        assert!(core.book().longest(5, Kind::Ban, now()).is_some());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
