//! Ending a punishment early.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use soulshale_plugin::{OfflinePlayer, warn};

use super::{Refusal, Target, is_online, may, node, notify};
use crate::core::{Core, lock, now};
use crate::feedback::Cue;
use crate::logic::book::{Actor, Entry, Kind, Lift};
use crate::logic::rules::{may_lift, own_lift};

/// Lifts the punishments of a kind in force. Of warnings the one with `id`, without one the
/// latest. Returns the ids lifted.
pub fn lift(
    core: &Arc<Core>,
    by: &Actor,
    target: &Target,
    kind: Kind,
    id: Option<u64>,
) -> Result<Vec<u64>, Refusal> {
    let who = by.id.map(soulshale_plugin::Uuid::from_u128);
    if !may(who, &format!("un{}", node(kind))) {
        return Err(Refusal::NoPermission);
    }
    let uuid = target.uuid.to_u128();
    if own_lift(by.id, uuid, may(who, "admin")) {
        return Err(Refusal::OwnLift);
    }
    // What a moderator could not give they cannot take back. Warnings last as long as the
    // settings say, not as long as somebody chose.
    let limit =
        (kind != Kind::Warning && !may(who, "unlimited")).then(|| core.settings().moderator_max);
    if kind == Kind::Ban {
        crate::vanilla::take_over(core, target.uuid);
    }
    let at = now();
    if kind == Kind::Ban {
        lock(&core.pardons).begin(uuid);
    }
    let lifted = core.change(|change| {
        if core.stopping.load(Ordering::Acquire) {
            return Err(Refusal::Stopping);
        }
        let mut active = change.book.all_active(uuid, kind, at);
        active.retain(|p| id.is_none_or(|id| p.id == id));
        if kind == Kind::Warning {
            active = active.into_iter().next_back().into_iter().collect();
        }
        if !active.iter().all(|p| may_lift(p.at, p.until, limit)) {
            return Err(Refusal::LiftLength(limit.unwrap_or_default()));
        }
        let ids: Vec<u64> = active.iter().map(|p| p.id).collect();
        for &id in &ids {
            let lift = Lift { by: by.clone(), at };
            change.record(&Entry::Lift { id, lift });
        }
        Ok(ids)
    });
    if kind == Kind::Ban {
        if lifted.as_ref().is_ok_and(|ids| !ids.is_empty()) {
            pardon(target);
            lock(&core.pardons).done(uuid, now());
        } else {
            lock(&core.pardons).cancel(uuid);
        }
    }
    let lifted = lifted?;
    if lifted.is_empty() {
        return Err(Refusal::Nothing);
    }
    if matches!(kind, Kind::Mute | Kind::Timeout) && is_online(target.uuid) {
        let key = format!("you.lifted.{}", kind.word());
        core.say(Some(target.uuid), &key, &[]);
        core.cue(Some(target.uuid), Cue::Lifted);
    }
    notify::lifted(core, by, target, kind, &lifted);
    Ok(lifted)
}

/// The server's own list must not keep banned whom this plugin let go.
fn pardon(target: &Target) {
    let player = OfflinePlayer::of(target.uuid);
    let done = player
        .is_banned()
        .and_then(|banned| if banned { player.pardon() } else { Ok(()) });
    if let Err(e) = done {
        warn!(
            "{} cannot be taken off the server's ban list: {e}",
            target.name
        );
    }
}
