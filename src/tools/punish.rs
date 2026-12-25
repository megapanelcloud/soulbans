//! Punishing and lifting, through the same `actions` as the commands. A change has no player
//! behind it: the calling plugin is the moderator. It may give any length, as the console may,
//! but protected players stay protected and the pause between warnings applies.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

use soulshale_plugin::calls::{Answer, Call, Data};
use soulshale_plugin::{OfflinePlayer, Player, Result, Uuid, data, info, warn};

use super::{Done, No, Request, noted, reply, unheeded, wrong};
use crate::SoulBans;
use crate::actions::{self, Refusal, Target};
use crate::commands::known;
use crate::core::Core;
use crate::logic::book::{Actor, Kind, Punishment, uuid_text};
use crate::logic::duration::{self, Length};
use crate::logic::time;
use crate::logic::tools::Tool;
use crate::web::lookup::{self, Failed};

/// Under whose number the account service is asked, apart from players and the console.
const AGENTS: u128 = u128::MAX;

fn refused(reason: &'static str, text: &str) -> No {
    No::Refused(reason, text.to_owned())
}

/// Why nothing was done, in words for an agent.
fn refusal(why: Refusal) -> No {
    let (reason, text) = match why {
        Refusal::Exempt => (
            "exempt",
            "This player is protected by soulbans.exempt.".into(),
        ),
        Refusal::Already(id) => (
            "already",
            format!("Punishment #{id} of this kind is in force. Lift it first to change it."),
        ),
        Refusal::Nothing => (
            "nothing",
            "Nothing of this kind is in force for this player.".into(),
        ),
        Refusal::Offline => ("offline", "This player is not online.".into()),
        Refusal::TimeoutLength(max) => (
            "too-long",
            format!("A timeout lasts at most {}.", duration::short(max)),
        ),
        Refusal::TooSoon(left) => (
            "too-soon",
            format!(
                "This player was just warned; the next warning is possible in {}.",
                duration::short(left)
            ),
        ),
        Refusal::Stopping => ("stopping", "SoulBans is stopping.".into()),
        // Rights and limits of a moderator: no call has them.
        _ => ("not-allowed", "This is not allowed.".to_owned()),
    };
    No::Refused(reason, text)
}

/// The player by name or UUID, as far as this server or SoulBans knows them.
pub(super) fn find(core: &Core, typed: &str) -> Option<Target> {
    let Some(id) = uuid_text::parse(typed) else {
        return known(core, typed);
    };
    let uuid = Uuid::from_u128(id);
    let name = Player::new(uuid)
        .name()
        .ok()
        .or_else(|| core.book().name(id).map(str::to_owned))
        .or_else(|| OfflinePlayer::of(uuid).name().ok().flatten())?;
    Some(Target { uuid, name })
}

/// What a call asks to be done to whom.
struct Order {
    typed: String,
    kind: Kind,
    length: Option<Length>,
    reason: String,
    by: Actor,
}

fn order(call: &Call<'_>, tool: &'static Tool, kind: Kind) -> std::result::Result<Order, No> {
    let data = call.data();
    if let Some(no) = unheeded(data) {
        return Err(no);
    }
    let request = Request { tool, data };
    let typed = request.text("player")?;
    let timed = tool.input.iter().any(|input| input.name == "duration");
    let written = if timed {
        request.optional("duration")?
    } else {
        None
    };
    let length = match written {
        Some(text) => Some(duration::parse(text.trim()).ok_or_else(|| {
            wrong(
                "duration",
                "is no duration such as \"30m\", \"7d\" or \"perm\"",
            )
        })?),
        None => None,
    };
    Ok(Order {
        typed,
        kind,
        length,
        reason: actions::clean_reason(&request.text("reason")?),
        by: Actor {
            id: None,
            name: call.caller().to_owned(),
        },
    })
}

fn done(p: &Punishment) -> Data {
    let until = match p.until {
        Some(until) => Some(time::date(until)),
        None => (p.kind != Kind::Kick).then(|| "permanent".to_owned()),
    };
    data!({
        "player": p.name.clone(),
        "uuid": uuid_text::format(p.target),
        "id": i64::try_from(p.id).unwrap_or(i64::MAX),
        "kind": p.kind.word(),
        "until": until,
    })
}

/// Carries out an order for a player who has been found, and notes it.
fn give(core: &Arc<Core>, order: Order, target: Target, note: &str) -> Done {
    let request = actions::Request {
        target,
        kind: order.kind,
        length: order.length,
        reason: order.reason,
        agent: true,
    };
    let punishment = actions::punish(core, &order.by, &request).map_err(refusal)?;
    info!("{note}");
    Ok(done(&punishment))
}

fn send(answer: Answer, done: Done) -> Result<()> {
    answer.send(reply(done))
}

pub(super) fn punish(
    this: &SoulBans,
    tool: &'static Tool,
    kind: Kind,
    call: &Call<'_>,
    answer: Answer,
) -> Result<()> {
    let order = match order(call, tool, kind) {
        Ok(order) => order,
        Err(no) => return send(answer, Err(no)),
    };
    let note = noted(call, tool);
    if let Some(target) = find(&this.core, &order.typed) {
        return send(answer, give(&this.core, order, target, &note));
    }
    // Only a name can be looked up, and whoever can be kicked is known.
    if kind == Kind::Kick || uuid_text::parse(&order.typed).is_some() {
        let no = refused("not-found", "No player is known by that.");
        return send(answer, Err(no));
    }
    let (core, lookups) = (Arc::clone(&this.core), this.web.lookups());
    let spawned = thread::Builder::new()
        .name("soulbans-agent".to_owned())
        .spawn(move || {
            let found = lookup::account(&core, &lookups, AGENTS, &order.typed);
            let done = match found {
                _ if core.stopping.load(Ordering::Acquire) => Err(refusal(Refusal::Stopping)),
                Ok(target) => give(&core, order, target, &note),
                Err(Failed::Unknown) => Err(refused("not-found", "No account has this name.")),
                Err(Failed::Busy) => Err(refused(
                    "wait",
                    "Names are looked up too often; try again in a few seconds.",
                )),
                Err(Failed::NoAnswer) => {
                    Err(refused("service", "The account service did not answer."))
                }
            };
            if let Err(e) = send(answer, done) {
                warn!("an answer cannot be sent: {e}");
            }
        });
    // Without the thread the answer is dropped, and the caller learns that nobody knows.
    if let Err(e) = spawned {
        warn!("a name cannot be looked up: {e}");
    }
    Ok(())
}

fn lifted(this: &SoulBans, tool: &'static Tool, kind: Kind, call: &Call<'_>) -> Done {
    let data = call.data();
    if let Some(no) = unheeded(data) {
        return Err(no);
    }
    let request = Request { tool, data };
    let id = match kind {
        Kind::Warning => request.whole("id")?.map(u64::from),
        _ => None,
    };
    let target = find(&this.core, &request.text("player")?)
        .ok_or_else(|| refused("not-found", "No player is known by that."))?;
    let by = Actor {
        id: None,
        name: call.caller().to_owned(),
    };
    let ids = actions::lift(&this.core, &by, &target, kind, id).map_err(refusal)?;
    info!("{}", noted(call, tool));
    let ids: Vec<i64> = ids
        .into_iter()
        .map(|id| i64::try_from(id).unwrap_or(i64::MAX))
        .collect();
    Ok(data!({
        "player": target.name,
        "uuid": uuid_text::format(target.uuid.to_u128()),
        "lifted": ids,
    }))
}

pub(super) fn lift(
    this: &SoulBans,
    tool: &'static Tool,
    kind: Kind,
    call: &Call<'_>,
) -> Result<Data> {
    reply(lifted(this, tool, kind, call))
}
