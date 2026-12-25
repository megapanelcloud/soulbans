//! `/soulbans`: the editor, reload and recover, and the commands that take the place of the
//! server's.

use std::sync::Arc;

use soulshale_plugin::{Concurrent, Ctx, Invocation, Load, Result, scheduler};

use super::{Node, delete, help, lift, punish, records, sender, trusted};
use crate::SoulBans;
use crate::logic::book::Kind;
use crate::vanilla;

fn reload(this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let core = Arc::clone(&this.core);
    scheduler::run_async(move || {
        for problem in core.reload() {
            soulshale_plugin::warn!("{problem}");
            core.say(who, "admin.problem", &[("problem", &problem)]);
        }
        core.say(who, "admin.reloaded", &[]);
    })?;
    Ok(1)
}

/// A one-time link to SoulBans in the browser, with the rights of who asks.
fn editor(_: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    Ok(i32::from(soul2web_api::send_editor(inv, "/")?))
}

fn recover(this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let core = Arc::clone(&this.core);
    scheduler::run_async(move || match vanilla::recover(&core) {
        Ok(true) => core.say(who, "admin.recovered", &[]),
        Ok(false) => core.say(who, "admin.nothing-to-recover", &[]),
        Err(e) => {
            soulshale_plugin::error!("the records cannot be recovered: {e}");
            core.say(who, "error.failed", &[]);
        }
    })?;
    Ok(1)
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    let admin = |name| Node::literal(name).requires("soulbans.admin");
    load.command(
        Node::literal("soulbans")
            .executes(help::help)
            .then(Node::literal("help").executes(help::help))
            .then(
                Node::literal("editor")
                    .requires("soulbans.menu")
                    .executes(editor),
            )
            .then(admin("reload").executes(reload))
            .then(admin("recover").executes(recover))
            .then(delete::command())
            // Where `events/takeover.rs` sends the server's commands.
            .then(punish::command("ban", Kind::Ban))
            .then(punish::command("kick", Kind::Kick))
            .then(lift::command("pardon", Kind::Ban))
            .then(records::banlist_command()),
    )
}
