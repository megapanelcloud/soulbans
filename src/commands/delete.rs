//! `/soulbans deletehistory <player> [confirm]`, for requests to delete somebody's data.

use std::sync::Arc;

use soulshale_plugin::{Ctx, Invocation, Result, Uuid, error, info, scheduler};

use super::{Node, player_argument, sender, trusted, with_target};
use crate::SoulBans;
use crate::actions::{self, Target};
use crate::core::{Core, lock, now};
use crate::logic::template;
use crate::messages;

/// Says what would be deleted and how to do it.
fn preview(core: &Core, who: Option<Uuid>, target: &Target) {
    let found = core.forgettable(target.uuid.to_u128());
    let (count, active) = (found.removed.to_string(), found.kept.to_string());
    let values = [
        ("player", target.name.as_str()),
        ("count", &count),
        ("active", &active),
    ];
    // A click types the confirming command; sending it stays the moderator's step.
    let prefix = core.markup(who, "prefix", &[]);
    let words = core.markup(who, "delete.preview", &values);
    let command = format!("/soulbans deletehistory {} confirm", target.name);
    let line = template::click("suggest_command", &command, &words);
    messages::send(who, &(prefix + &line));
}

fn delete(core: &Arc<Core>, who: Option<Uuid>, target: &Target) {
    let uuid = target.uuid.to_u128();
    // An entry of an ended ban must not outlive its record, or it is taken over again.
    crate::vanilla::release(core, target.uuid);
    let result = core.forget(uuid);
    // A look at the server's list from before must not either.
    lock(&core.pardons).done(uuid, now());
    match result {
        Ok(Some(done)) => {
            let (count, active) = (done.removed.to_string(), done.kept.to_string());
            // No name of the player: it is to be forgotten.
            let moderator = actions::actor(who).name;
            info!("{moderator} deleted a player's history, entries: {count}");
            let values = [
                ("player", target.name.as_str()),
                ("count", &count),
                ("active", &active),
            ];
            core.say(who, "delete.done", &values);
        }
        Ok(None) => core.say(who, "delete.lockdown", &[]),
        Err(e) => {
            error!("a history cannot be deleted: {e}");
            core.say(who, "error.failed", &[]);
        }
    }
}

fn run(this: &SoulBans, inv: &Invocation<'_>, confirmed: bool) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let name = inv.string("player").unwrap_or_default();
    with_target(&this.core, who, name, move |core, target| {
        if !confirmed {
            return preview(core, who, &target);
        }
        let worker = Arc::clone(core);
        if let Err(e) = scheduler::run_async(move || delete(&worker, who, &target)) {
            error!("a history cannot be deleted: {e}");
            core.say(who, "error.failed", &[]);
        }
    })
}

pub fn command() -> Node {
    let ask = |this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>| run(this, inv, false);
    let confirm = |this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>| run(this, inv, true);
    let player = player_argument()
        .executes(ask)
        .then(Node::literal("confirm").executes(confirm));
    Node::literal("deletehistory")
        .requires("soulbans.admin")
        .then(player)
}
