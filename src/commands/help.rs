//! `/soulbans` and `/soulbans help`: the commands the reader may use.

use soulshale_plugin::{Ctx, Invocation, Result};

use super::{sender, trusted};
use crate::SoulBans;
use crate::actions;
use crate::logic::template;
use crate::messages;

/// Text, right and what a click types.
const ENTRIES: [(&str, &str, &str); 16] = [
    ("help.ban", "ban", "/ban "),
    ("help.unban", "unban", "/unban "),
    ("help.kick", "kick", "/kick "),
    ("help.timeout", "timeout", "/timeout "),
    ("help.untimeout", "untimeout", "/untimeout "),
    ("help.mute", "mute", "/mute "),
    ("help.unmute", "unmute", "/unmute "),
    ("help.warn", "warn", "/warn "),
    ("help.unwarn", "unwarn", "/unwarn "),
    ("help.history", "history", "/history "),
    ("help.banlist", "banlist", "/banlist"),
    ("help.punish", "menu", "/punish"),
    ("help.editor", "menu", "/soulbans editor"),
    ("help.reload", "admin", "/soulbans reload"),
    ("help.recover", "admin", "/soulbans recover"),
    ("help.deletehistory", "admin", "/soulbans deletehistory "),
];

pub fn help(this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let core = &this.core;
    let allowed: Vec<_> = ENTRIES
        .iter()
        .filter(|(_, right, _)| actions::may(who, right))
        .collect();
    if allowed.is_empty() {
        core.say(who, "error.no-permission", &[]);
        return Ok(0);
    }
    core.say(who, "help.title", &[]);
    for (key, _, command) in &allowed {
        let line = core.markup(who, key, &[]);
        messages::send(who, &template::click("suggest_command", command, &line));
    }
    messages::send(who, &core.markup(who, "help.durations", &[]));
    Ok(i32::try_from(allowed.len()).unwrap_or(i32::MAX))
}
