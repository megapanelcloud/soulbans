//! What moderators do, the same for commands, the menu and the warning steps: check the right,
//! record, then act on the target and tell the staff.

mod lift;
mod notify;
mod punish;

use soulshale_plugin::{Player, Uuid, warn};

use crate::logic::book::{Actor, Kind};

pub use lift::lift;
pub use punish::{Request, punish};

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

impl Refusal {
    /// The message key and the values it takes besides `{player}`.
    pub fn message(self) -> (&'static str, Vec<(&'static str, String)>) {
        use crate::logic::duration::short;
        match self {
            Refusal::NoPermission => ("error.no-permission", Vec::new()),
            Refusal::Own => ("error.self", Vec::new()),
            Refusal::OwnLift => ("error.self-lift", Vec::new()),
            Refusal::Exempt => ("error.exempt", Vec::new()),
            Refusal::MaxLength(max) => ("error.max-length", vec![("max", short(max))]),
            Refusal::NeedsDuration(max) => ("error.permanent", vec![("max", short(max))]),
            Refusal::TimeoutLength(max) => ("error.timeout-length", vec![("max", short(max))]),
            Refusal::LiftLength(max) => ("error.lift-length", vec![("max", short(max))]),
            Refusal::Already(id) => ("error.already", vec![("id", id.to_string())]),
            Refusal::Nothing => ("error.nothing", Vec::new()),
            Refusal::Offline => ("error.offline", Vec::new()),
            Refusal::TooSoon(left) => ("error.too-soon", vec![("left", short(left))]),
        }
    }
}

impl crate::core::Core {
    /// Tells a moderator why nothing was done.
    pub fn refuse(&self, reader: Option<Uuid>, why: Refusal, player: &str) {
        let (key, values) = why.message();
        let mut values: Vec<(&str, &str)> = values.iter().map(|(n, v)| (*n, v.as_str())).collect();
        values.push(("player", player));
        self.say(reader, key, &values);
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
