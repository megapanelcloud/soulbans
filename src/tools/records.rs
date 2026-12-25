//! What is recorded: the bans in force, who is silenced and one player's history.

use soulshale_plugin::calls::Data;
use soulshale_plugin::data;

use super::punish::find;
use super::{Done, No, Request, count};
use crate::actions;
use crate::core::{Core, now};
use crate::logic::book::{Kind, Punishment, uuid_text};
use crate::logic::time;
use crate::logic::tools::{self, Id};

/// The fields of an entry besides its texts, in JSON.
const FIELDS: usize = 260;

/// The longest name kept in an answer.
const MAX_NAME: usize = 64;

fn state(p: &Punishment, at: u64) -> &'static str {
    if p.lifted.is_some() {
        "lifted"
    } else if p.kind == Kind::Kick {
        "done"
    } else if p.is_active(at) {
        "active"
    } else {
        "ended"
    }
}

/// One punishment, and the bytes it takes in an answer.
fn entry(p: &Punishment, at: u64) -> (Data, usize) {
    let short = |text: &str| text.chars().take(MAX_NAME).collect::<String>();
    let (player, by) = (short(&p.name), short(&p.by.name));
    // Records of another server or plugin may hold more than one line.
    let reason = actions::clean_reason(&p.reason);
    let lifted_by = p.lifted.as_ref().map(|lift| short(&lift.by.name));
    let until = match p.until {
        Some(until) => Some(time::date(until)),
        None => (p.kind != Kind::Kick).then(|| "permanent".to_owned()),
    };
    let texts = [&player, &by, &reason];
    let size = FIELDS
        + texts.into_iter().map(|t| tools::written(t)).sum::<usize>()
        + lifted_by.as_deref().map_or(0, tools::written);
    let data = data!({
        "id": i64::try_from(p.id).unwrap_or(i64::MAX),
        "kind": p.kind.word(),
        "player": player,
        "uuid": uuid_text::format(p.target),
        "reason": reason,
        "by": by,
        "at": time::date(p.at),
        "until": until,
        "state": state(p, at),
        "lifted_by": lifted_by,
    });
    (data, size)
}

/// The entries asked for that fit into an answer, and where to go on.
fn paged(all: &[Punishment], request: &Request<'_>) -> Result<(Vec<Data>, Option<i64>), No> {
    let asked = tools::page(all.len(), request.whole("from")?, request.whole("limit")?);
    let at = now();
    let page = all.get(asked.clone()).unwrap_or_default();
    let (mut entries, sizes): (Vec<Data>, Vec<usize>) = page.iter().map(|p| entry(p, at)).unzip();
    entries.truncate(tools::fitting(sizes));
    let end = asked.start + entries.len();
    Ok((entries, (end < all.len()).then(|| count(end))))
}

/// The punishments that keep a player out or silent now, the latest first.
fn in_force(core: &Core, id: Id) -> Vec<Punishment> {
    let at = now();
    let book = core.book();
    let mut found: Vec<&Punishment> = match id {
        Id::Bans => book.bans(at),
        _ => book
            .players()
            .filter_map(|player| book.silence(player, at))
            .collect(),
    };
    found.sort_by_key(|p| std::cmp::Reverse(p.id));
    found.into_iter().cloned().collect()
}

fn history(core: &Core, request: &Request<'_>) -> Done {
    let typed = request.text("player")?;
    let target = find(core, &typed)
        .ok_or_else(|| No::Refused("not-found", "No player is known by that.".to_owned()))?;
    let id = target.uuid.to_u128();
    let (mut all, warnings) = {
        let book = core.book();
        (book.history(id).to_vec(), book.warnings(id, now()))
    };
    all.reverse();
    let (entries, next) = paged(&all, request)?;
    Ok(data!({
        "player": target.name,
        "uuid": uuid_text::format(id),
        "warnings": count(warnings),
        "total": count(all.len()),
        "entries": entries,
        "next": next,
    }))
}

pub(super) fn read(core: &Core, id: Id, request: &Request<'_>) -> Done {
    if id == Id::History {
        return history(core, request);
    }
    let all = in_force(core, id);
    let (entries, next) = paged(&all, request)?;
    Ok(data!({ "total": count(all.len()), "entries": entries, "next": next }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::tests::punishment;

    #[test]
    fn an_entry_tells_state_and_end_and_counts_its_size() {
        let mut ban = punishment(3, Kind::Ban, 7, None);
        ban.reason = "two\nlines \"q\"".to_owned();
        let (data, size) = entry(&ban, 5000);
        assert_eq!(data.get::<String>("state").unwrap(), "active");
        assert_eq!(data.get::<String>("until").unwrap(), "permanent");
        assert_eq!(data.get::<String>("reason").unwrap(), "twolines \"q\"");
        assert!(size > FIELDS);
        let over = punishment(4, Kind::Ban, 7, Some(2000));
        assert_eq!(
            entry(&over, 5000).0.get::<String>("state").unwrap(),
            "ended"
        );
        let kick = punishment(5, Kind::Kick, 7, None);
        assert_eq!(state(&kick, 5000), "done");
    }
}
