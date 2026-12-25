//! Telling the staff: everybody online with `soulbans.notify`, the moderator and the log.

use soulshale_plugin::{Player, Uuid, warn};

use super::{Target, may};
use crate::core::{Core, now};
use crate::feedback::Cue;
use crate::logic::book::{Actor, Kind, Punishment};

/// Who reads a notification; the console always.
fn staff(moderator: Option<u128>) -> Vec<Option<Uuid>> {
    let online = Player::online().unwrap_or_else(|e| {
        warn!("the staff cannot be told: {e}");
        Vec::new()
    });
    let players = online.iter().map(Player::uuid);
    players
        .filter(|&p| moderator == Some(p.to_u128()) || may(Some(p), "notify"))
        .map(Some)
        .chain([None])
        .collect()
}

/// `quiet`: the console, whose lines are the server log, is not told: the caller writes its own
/// line, without the reason.
pub fn punished(core: &Core, p: &Punishment, quiet: bool) {
    let key = format!("notify.{}", p.kind.word());
    let count = core.book().warnings(p.target, now()).to_string();
    let readers = staff(p.by.id).into_iter();
    for reader in readers.filter(|reader| !(quiet && reader.is_none())) {
        let moderator = core.moderator(reader, p.by.id, &p.by.name);
        let length = core.length(reader, p);
        let reason = core.reason_or_none(reader, &p.reason);
        let values = [
            ("moderator", moderator.as_str()),
            ("player", &p.name),
            ("length", &length),
            ("reason", &reason),
            ("count", &count),
        ];
        core.say(reader, &key, &values);
    }
    core.cue(p.by.id.map(Uuid::from_u128), Cue::Done);
}

pub fn lifted(core: &Core, by: &Actor, target: &Target, kind: Kind, ids: &[u64]) {
    let key = format!("notify.lift.{}", kind.word());
    let id = ids.first().map(u64::to_string).unwrap_or_default();
    for reader in staff(by.id) {
        let moderator = core.moderator(reader, by.id, &by.name);
        let values = [
            ("moderator", moderator.as_str()),
            ("player", &target.name),
            ("id", &id),
        ];
        core.say(reader, &key, &values);
    }
    core.cue(by.id.map(Uuid::from_u128), Cue::Done);
}
