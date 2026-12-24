//! `/unban`, `/pardon`, `/untimeout`, `/unmute`, `/unwarn`.

use soulshale_plugin::{ArgType, Concurrent, Ctx, Invocation, Load, Result};

use super::{Node, player_argument, sender, trusted, with_target};
use crate::SoulBans;
use crate::actions;
use crate::core::now;
use crate::logic::book::Kind;

const COMMANDS: [(&str, Kind); 6] = [
    ("unban", Kind::Ban),
    ("pardon", Kind::Ban),
    ("untimeout", Kind::Timeout),
    ("unmute", Kind::Mute),
    ("unchatban", Kind::Mute),
    ("unwarn", Kind::Warning),
];

fn run(this: &SoulBans, inv: &Invocation<'_>, kind: Kind) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let id = inv.int("id").and_then(|id| u64::try_from(id).ok());
    let name = inv.string("player").unwrap_or_default();
    with_target(&this.core, who, name, move |core, target| {
        let by = actions::actor(who);
        if let Err(why) = actions::lift(core, &by, &target, kind, id) {
            core.refuse(who, why, &target.name);
        }
    })
}

/// The names with something of this kind in force.
fn punished(this: &SoulBans, kind: Kind) -> Vec<String> {
    let book = this.core.book();
    let at = now();
    book.players()
        .filter(|&id| book.longest(id, kind, at).is_some())
        .filter_map(|id| book.name(id).map(str::to_owned))
        .collect()
}

pub fn command(name: &str, kind: Kind) -> Node {
    let action = move |this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>| run(this, inv, kind);
    let mut player = player_argument()
        .suggests(move |this: &SoulBans, _, _| Ok(punished(this, kind)))
        .executes(action);
    if kind == Kind::Warning {
        let id = ArgType::Integer {
            min: Some(1),
            max: None,
        };
        player = player.then(Node::argument("id", id).executes(action));
    }
    Node::literal(name)
        .requires(&format!("soulbans.un{}", actions::node(kind)))
        .then(player)
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    for (name, kind) in COMMANDS {
        load.command(command(name, kind))?;
    }
    Ok(())
}
