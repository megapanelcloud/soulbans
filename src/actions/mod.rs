//! What moderators do, the same for commands, the menu and the warning steps: check the right,
//! record, then act on the target and tell the staff.

mod lift;
mod notify;
mod punish;
pub mod view;

use soulshale_plugin::{Player, Uuid, warn};

use crate::config::Settings;
use crate::feedback::Cue;
use crate::logic::book::{Actor, Kind};
use crate::logic::duration::Length;

pub use lift::lift;
pub use punish::{Request, punish};
pub use view::Filter;

/// The name of the console and of punishments without a moderator of their own.
pub const CONSOLE: &str = "Console";

/// The longest reason kept, in characters.
const MAX_REASON: usize = 200;

#[derive(Clone, Debug)]
pub struct Target {
    pub uuid: Uuid,
    pub name: String,
}

/// Why nothing was done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoPermission,
    Own,
    OwnLift,
    Exempt,
    MaxLength(u64),
    NeedsDuration(u64),
    TimeoutLength(u64),
    /// Longer than the moderator could give it.
    LiftLength(u64),
    /// The id of the punishment in force.
    Already(u64),
    Nothing,
    Offline,
    /// Seconds until the player may be warned again.
    TooSoon(u64),
    /// The plugin is stopping: nothing is recorded any more.
    Stopping,
}

/// The node of the right to punish this way; `un` in front lifts it.
pub fn node(kind: Kind) -> &'static str {
    match kind {
        Kind::Warning => "warn",
        other => other.word(),
    }
}

/// The console may everything; a player what its permissions say. Fails closed.
pub fn may(who: Option<Uuid>, right: &str) -> bool {
    who.is_none_or(|who| {
        Player::new(who)
            .has_permission(&format!("soulbans.{right}"))
            .unwrap_or_else(|e| {
                warn!("a permission cannot be checked: {e}");
                false
            })
    })
}

pub fn is_online(player: Uuid) -> bool {
    Player::online().is_ok_and(|all| all.iter().any(|p| p.uuid().to_u128() == player.to_u128()))
}

/// A reason as it is kept: one line, no legacy colour codes, not too long.
pub fn clean_reason(text: &str) -> String {
    let kept = text.chars().filter(|&c| !c.is_control() && c != '§');
    let kept: String = kept.take(MAX_REASON).collect();
    kept.trim().to_owned()
}

/// The moderator behind a sender.
pub fn actor(who: Option<Uuid>) -> Actor {
    let name = match who {
        Some(uuid) => Player::new(uuid).name().unwrap_or_default(),
        None => CONSOLE.to_owned(),
    };
    Actor {
        id: who.map(Uuid::to_u128),
        name,
    }
}

/// What a refusal's text takes besides `{player}`.
enum Value {
    Number(&'static str, u64),
    /// In seconds.
    Time(&'static str, u64),
}

impl Refusal {
    /// The message key and the values of its slots; `span` writes seconds.
    fn filled(
        self,
        player: &str,
        span: impl Fn(u64) -> String,
    ) -> (&'static str, Vec<(&'static str, String)>) {
        let (key, value) = self.message();
        let value = value.map(|value| match value {
            Value::Number(name, n) => (name, n.to_string()),
            Value::Time(name, seconds) => (name, span(seconds)),
        });
        let mut values = vec![("player", player.to_owned())];
        values.extend(value);
        (key, values)
    }

    /// The message key and its value.
    fn message(self) -> (&'static str, Option<Value>) {
        let max = |seconds| Some(Value::Time("max", seconds));
        match self {
            Refusal::NoPermission => ("error.no-permission", None),
            Refusal::Own => ("error.self", None),
            Refusal::OwnLift => ("error.self-lift", None),
            Refusal::Exempt => ("error.exempt", None),
            Refusal::MaxLength(s) => ("error.max-length", max(s)),
            Refusal::NeedsDuration(s) => ("error.permanent", max(s)),
            Refusal::TimeoutLength(s) => ("error.timeout-length", max(s)),
            Refusal::LiftLength(s) => ("error.lift-length", max(s)),
            Refusal::Already(id) => ("error.already", Some(Value::Number("id", id))),
            Refusal::Nothing => ("error.nothing", None),
            Refusal::Offline => ("error.offline", None),
            Refusal::TooSoon(left) => ("error.too-soon", Some(Value::Time("left", left))),
            Refusal::Stopping => ("error.failed", None),
        }
    }
}

/// The lengths a moderator may choose for a kind, as the settings offer them.
pub fn offered(settings: &Settings, who: Option<Uuid>, kind: Kind) -> Vec<Length> {
    let choices = match kind {
        Kind::Timeout => &settings.timeouts,
        Kind::Mute => &settings.mutes,
        _ => &settings.bans,
    };
    let limit = (!may(who, "unlimited")).then_some(settings.moderator_max);
    let allowed = |l: &Length| crate::logic::rules::check_length(*l, limit).is_ok();
    choices.iter().copied().filter(allowed).collect()
}

impl crate::core::Core {
    /// Tells a moderator why nothing was done.
    pub fn refuse(&self, reader: Option<Uuid>, why: Refusal, player: &str) {
        let (key, values) = why.filled(player, |seconds| self.span(reader, seconds));
        let values: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
        self.say(reader, key, &values);
        self.cue(reader, Cue::Refused);
    }

    /// Why nothing was done, as plain words of a language: for the web page.
    pub fn refusal_in(&self, locale: &str, why: Refusal, player: &str) -> String {
        let (key, values) = why.filled(player, |seconds| self.span_in(Some(locale), seconds));
        let values: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
        crate::logic::template::plain(&crate::logic::template::fill(
            &self.word_in(Some(locale), key),
            &values,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_is_one_short_line() {
        assert_eq!(clean_reason("  §cbad\nwords  "), "cbadwords");
        assert_eq!(clean_reason(&"x".repeat(500)).len(), MAX_REASON);
    }
}
