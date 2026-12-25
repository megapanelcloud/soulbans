//! `/ban`, `/kick`, `/timeout`, `/mute`, `/warn`.

use soulshale_plugin::{ArgType, Concurrent, Ctx, Invocation, Load, Result, Sender, Uuid};

use super::{Node, player_argument, sender, trusted, with_target};
use crate::SoulBans;
use crate::actions::{self, Request, Target};
use crate::core::Core;
use crate::logic::book::Kind;
use crate::logic::duration::{self, Length};

const COMMANDS: [(&str, Kind); 6] = [
    ("ban", Kind::Ban),
    ("kick", Kind::Kick),
    ("timeout", Kind::Timeout),
    ("mute", Kind::Mute),
    ("chatban", Kind::Mute),
    ("warn", Kind::Warning),
];

fn timed(kind: Kind) -> bool {
    matches!(kind, Kind::Ban | Kind::Timeout | Kind::Mute)
}

/// `[duration] [reason]` of the rest of the line. A first word that starts with a number and is
/// no duration is an error, not a reason: a mistyped `7dd` must not ban for good. `perm` before
/// such a reason says that it is one.
fn details(kind: Kind, text: &str) -> std::result::Result<(Option<Length>, String), String> {
    let text = text.trim();
    if !timed(kind) {
        return Ok((None, actions::clean_reason(text)));
    }
    let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    if let Some(length) = duration::parse(first) {
        return Ok((Some(length), actions::clean_reason(rest)));
    }
    if duration::starts_with_number(first) {
        return Err(first.to_owned());
    }
    Ok((None, actions::clean_reason(text)))
}

fn run(this: &SoulBans, inv: &Invocation<'_>, kind: Kind) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who: Option<Uuid> = sender(inv);
    let text = inv.string("details").unwrap_or_default();
    let (length, reason) = match details(kind, text) {
        Ok(details) => details,
        Err(value) => {
            this.core.say(who, "error.duration", &[("value", &value)]);
            return Ok(0);
        }
    };
    let name = inv.string("player").unwrap_or_default();
    with_target(&this.core, who, name, move |core, target: Target| {
        let request = Request {
            target,
            kind,
            length,
            reason,
            agent: false,
        };
        let by = actions::actor(who);
        if let Err(why) = actions::punish(core, &by, &request) {
            core.refuse(who, why, &request.target.name);
        }
    })
}

pub fn command(name: &str, kind: Kind) -> Node {
    let action = move |this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>| run(this, inv, kind);
    let mut details = Node::argument("details", ArgType::GreedyString).executes(action);
    if timed(kind) {
        details = details.suggests(move |this: &SoulBans, _, request| {
            let who = match request.sender() {
                Sender::Player(uuid) => Some(uuid),
                _ => None,
            };
            Ok(durations(&this.core, who, kind))
        });
    }
    Node::literal(name)
        .requires(&format!("soulbans.{}", actions::node(kind)))
        .then(player_argument().executes(action).then(details))
}

/// The lengths the sender may give, written so that each is one word.
fn durations(core: &Core, who: Option<Uuid>, kind: Kind) -> Vec<String> {
    let lengths = actions::offered(&core.settings(), who, kind);
    lengths
        .into_iter()
        .map(|l| match l {
            Length::For(seconds) => duration::short(seconds).replace(' ', ""),
            Length::Permanent => "perm".to_owned(),
        })
        .collect()
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    for (name, kind) in COMMANDS {
        load.command(command(name, kind))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duration_comes_before_the_reason() {
        assert_eq!(
            details(Kind::Ban, "7d being rude"),
            Ok((Some(Length::For(604_800)), "being rude".to_owned()))
        );
        assert_eq!(details(Kind::Mute, "spam"), Ok((None, "spam".to_owned())));
        assert_eq!(
            details(Kind::Ban, "perm"),
            Ok((Some(Length::Permanent), String::new()))
        );
        assert_eq!(details(Kind::Ban, ""), Ok((None, String::new())));
    }

    #[test]
    fn a_mistyped_duration_is_no_reason() {
        assert_eq!(details(Kind::Ban, "0d x"), Err("0d".to_owned()));
        assert_eq!(details(Kind::Ban, "1y griefing"), Err("1y".to_owned()));
        assert_eq!(details(Kind::Mute, "7d, spam"), Err("7d,".to_owned()));
        assert_eq!(details(Kind::Ban, "7 days"), Err("7".to_owned()));
        assert_eq!(
            details(Kind::Ban, "30min spam"),
            Ok((Some(Length::For(1800)), "spam".to_owned()))
        );
        assert_eq!(
            details(Kind::Ban, "perm 3 strikes"),
            Ok((Some(Length::Permanent), "3 strikes".to_owned()))
        );
        assert_eq!(
            details(Kind::Warning, "7d late"),
            Ok((None, "7d late".to_owned()))
        );
    }
}
