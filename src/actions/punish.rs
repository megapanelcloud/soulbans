//! Ban, kick, timeout, chat ban and warning.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use soulshale_plugin::{Player, Uuid, warn};

use super::{Refusal, Target, is_online, may, node, notify};
use crate::core::{Core, now};
use crate::feedback::Cue;
use crate::logic::book::{Actor, Book, Entry, Kind, Lift, Punishment};
use crate::logic::duration::Length;
use crate::logic::protection::Protection;
use crate::logic::rules::{self, Escalation, TooLong};
use crate::protection;

#[derive(Clone, Debug)]
pub struct Request {
    pub target: Target,
    pub kind: Kind,
    /// None: none given. Kicks and warnings take none.
    pub length: Option<Length>,
    pub reason: String,
    /// An agent asks, through `soulbans:tools`: every right of the console, but protection and
    /// the pause between warnings apply, and the reason stays out of the server log. A warning
    /// step it sets off is SoulBans' own punishment.
    pub agent: bool,
}

/// The length a request ends up with, when the moderator may give it.
fn length_of(core: &Core, by: &Actor, request: &Request) -> Result<Option<Length>, Refusal> {
    let settings = core.settings();
    let who = by.id.map(Uuid::from_u128);
    let limit = (!may(who, "unlimited")).then_some(settings.moderator_max);
    let length = match request.kind {
        Kind::Kick => return Ok(None),
        Kind::Warning => return Ok(settings.warning_expiry.map(Length::For)),
        Kind::Timeout => {
            let max = limit.map_or(settings.timeout_max, |l| l.min(settings.timeout_max));
            match request.length {
                Some(Length::For(seconds)) if seconds <= max => return Ok(request.length),
                _ => return Err(Refusal::TimeoutLength(max)),
            }
        }
        Kind::Ban | Kind::Mute => request.length.unwrap_or(Length::Permanent),
    };
    match rules::check_length(length, limit) {
        Ok(()) => Ok(Some(length)),
        Err(TooLong::Over(max)) => Err(Refusal::MaxLength(max)),
        Err(TooLong::Permanent) => Err(Refusal::NeedsDuration(limit.unwrap_or_default())),
    }
}

/// Punishes on behalf of a moderator.
pub fn punish(core: &Arc<Core>, by: &Actor, request: &Request) -> Result<Punishment, Refusal> {
    let who = by.id.map(Uuid::from_u128);
    let target = request.target.uuid;
    if !may(who, node(request.kind)) {
        return Err(Refusal::NoPermission);
    }
    if by.id == Some(target.to_u128()) {
        return Err(Refusal::Own);
    }
    // The console is the server's owner: nothing protects from it.
    let protection = match who {
        None if !request.agent => Protection::Free,
        _ => protection::check(core, target),
    };
    if protection == Protection::Protected {
        return Err(Refusal::Exempt);
    }
    let length = length_of(core, by, request)?;
    let punishment = apply(core, by, request, length, false)?;
    if protection == Protection::Unknown {
        core.say(who, "notify.unchecked", &[("player", &request.target.name)]);
    }
    Ok(punishment)
}

/// Seconds until a moderator may warn this player again.
fn warning_wait(core: &Core, waits: bool, book: &Book, target: u128, at: u64) -> Option<u64> {
    let interval = core.settings().warning_interval?;
    let warnings = book.history(target).iter();
    let last = warnings
        .filter(|p| p.kind == Kind::Warning)
        .map(|p| p.at)
        .max();
    rules::wait_left(last, at, interval).filter(|_| waits)
}

/// Records a punishment that is allowed and carries it out.
fn apply(
    core: &Arc<Core>,
    by: &Actor,
    request: &Request,
    length: Option<Length>,
    replace_shorter: bool,
) -> Result<Punishment, Refusal> {
    let target = request.target.uuid;
    let online = is_online(target);
    let kind = request.kind;
    if kind == Kind::Kick && !online {
        return Err(Refusal::Offline);
    }
    let locale = core.locale(target.to_u128());
    let at = now();
    let punishment = core.change(|change| {
        if core.stopping.load(Ordering::Acquire) {
            return Err(Refusal::Stopping);
        }
        // Checked and recorded in one step: two moderators cannot both be first.
        // The console is the server's owner here, too.
        let waits = by.id.is_some() || request.agent;
        if kind == Kind::Warning
            && let Some(left) = warning_wait(core, waits, &change.book, target.to_u128(), at)
        {
            return Err(Refusal::TooSoon(left));
        }
        let in_force = matches!(kind, Kind::Ban | Kind::Mute | Kind::Timeout)
            .then(|| change.book.longest(target.to_u128(), kind, at))
            .flatten();
        let until = match length {
            Some(Length::For(seconds)) => Some(at.saturating_add(seconds.saturating_mul(1000))),
            _ => None,
        };
        if let Some(p) = in_force {
            let (old, id) = (p.until, p.id);
            if !replace_shorter || old.unwrap_or(u64::MAX) >= until.unwrap_or(u64::MAX) {
                return Err(Refusal::Already(id));
            }
            let lift = Lift { by: by.clone(), at };
            change.record(&Entry::Lift { id, lift });
        }
        let punishment = Punishment {
            id: change.book.next_id(),
            kind,
            target: target.to_u128(),
            name: request.target.name.clone(),
            by: by.clone(),
            reason: request.reason.clone(),
            at,
            until,
            lifted: None,
            untold: kind == Kind::Warning && !online,
            locale: locale.clone(),
        };
        change.record(&Entry::Punish(punishment.clone()));
        Ok(punishment)
    })?;
    if online && let Err(e) = carry_out(core, &punishment) {
        warn!(
            "{} is recorded but cannot be shown to the player: {e}",
            kind.word()
        );
    }
    notify::punished(core, &punishment, request.agent);
    if kind == Kind::Ban {
        crate::vanilla::sync_soon(core);
    }
    if kind == Kind::Warning {
        escalate(core, &request.target);
    }
    Ok(punishment)
}

/// What an online target notices.
fn carry_out(core: &Core, p: &Punishment) -> soulshale_plugin::Result<()> {
    let target = Uuid::from_u128(p.target);
    let player = Player::new(target);
    let reason = core.reason_or_none(Some(target), &p.reason);
    match p.kind {
        Kind::Ban => player.kick(core.ban_screen(p)?),
        Kind::Kick => player.kick(core.text(Some(target), "screen.kick", &[("reason", &reason)])),
        Kind::Timeout | Kind::Mute => {
            let key = if p.kind == Kind::Mute {
                "you.mute"
            } else {
                "you.timeout"
            };
            let length = core.length(Some(target), p);
            core.say(
                Some(target),
                key,
                &[("reason", &reason), ("length", &length)],
            );
            let title = format!("title.{}", p.kind.word());
            core.headline(target, &title, &reason);
            core.cue(Some(target), Cue::Punished);
            Ok(())
        }
        Kind::Warning => {
            let count = core.book().warnings(p.target, now()).to_string();
            core.say(
                Some(target),
                "you.warned",
                &[("reason", &reason), ("count", &count)],
            );
            core.headline(target, "title.warning", &reason);
            core.cue(Some(target), Cue::Punished);
            Ok(())
        }
    }
}

/// The automatic punishment a player's warnings have reached. The warning itself was allowed,
/// so neither the moderator's rights nor limits apply to it.
fn escalate(core: &Arc<Core>, target: &Target) {
    let settings = core.settings();
    let count = core.book().warnings(target.uuid.to_u128(), now());
    let Some(step) = rules::step(&settings.escalation, count) else {
        return;
    };
    let kind = match step.action {
        Escalation::Kick => Kind::Kick,
        Escalation::Timeout => Kind::Timeout,
        Escalation::Mute => Kind::Mute,
        Escalation::Ban => Kind::Ban,
    };
    let pattern = core.word(None, "reason.warnings");
    let request = Request {
        target: target.clone(),
        kind,
        length: Some(step.length),
        reason: pattern.replace("{count}", &count.to_string()),
        agent: false,
    };
    let by = Actor {
        id: None,
        name: "SoulBans".to_owned(),
    };
    let length = (kind != Kind::Kick).then_some(step.length);
    // A punishment of that kind that lasts as long, or a kick of an absent player, is fine.
    match apply(core, &by, &request, length, true) {
        Ok(_) | Err(Refusal::Already(_) | Refusal::Offline) => {}
        Err(why) => warn!("the step at {count} warnings failed: {why:?}"),
    }
}
