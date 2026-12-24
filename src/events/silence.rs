//! Timeouts and chat bans: chat, the commands that talk, signs, books and item names.

use std::sync::Arc;

use soulshale_plugin::event::{
    AnvilPrepare, Event as _, PlayerChat, PlayerCommand, PlayerEditBook, SignChange,
};
use soulshale_plugin::{Concurrent, Ctx, Load, Priority, Result, Uuid, abi, raw};

use crate::SoulBans;
use crate::core::{Core, now};
use crate::feedback::Cue;
use crate::logic::book::Kind;
use crate::logic::rules;

/// Tells a silenced player why nothing happens; whether it is silenced.
pub fn remind(core: &Arc<Core>, player: Uuid) -> bool {
    let at = now();
    let Some(silence) = core.book().silence(player.to_u128(), at).cloned() else {
        return false;
    };
    let reader = Some(player);
    let reason = core.reason_or_none(reader, &silence.reason);
    let left = silence.seconds_left(at).map(|s| core.span(reader, s));
    let key = match (silence.kind, &left) {
        (Kind::Timeout, _) => "you.silent.timeout",
        (_, Some(_)) => "you.silent.mute",
        (_, None) => "you.silent.mute.permanent",
    };
    let left = left.unwrap_or_default();
    core.say(reader, key, &[("reason", &reason), ("left", &left)]);
    core.cue(reader, Cue::Refused);
    true
}

/// Whether the anvil's result carries a name its first input did not have. Repairing a named
/// item and taking a name off say nothing new.
fn names_anew(ctx: &Ctx<'_>, player: Uuid, result: abi::ItemStack) -> bool {
    let name = |item| raw::items::component(item, "minecraft:custom_name").ok();
    let Some(new) = name(result) else {
        return false;
    };
    // An input that cannot be read had no name to keep.
    let slots = ctx.player(player).menu().contents().unwrap_or_default();
    let old = slots.first().and_then(|item| name(item.handle()));
    old != Some(new)
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    // First of all handlers, so that bridges and chat plugins see the message cancelled.
    load.on::<PlayerChat>()
        .priority(Priority::LOWEST)
        .handle(|this, _, e| {
            if remind(&this.core, e.player()) {
                e.cancel();
            }
            Ok(())
        })?;
    load.on::<PlayerCommand>()
        .priority(Priority::LOWEST)
        .handle(|this, _, e| {
            let commands = &this.core.settings().muted_commands;
            if rules::is_chat_command(e.text(), commands) && remind(&this.core, e.player()) {
                e.cancel();
            }
            Ok(())
        })?;
    load.on::<SignChange>()
        .priority(Priority::LOWEST)
        .handle(|this, _, e| {
            // Emptying a sign says nothing.
            let writes = e.lines().iter().any(|l| !l.trim().is_empty());
            if writes && this.core.settings().muted_signs && remind(&this.core, e.player()) {
                e.cancel();
            }
            Ok(())
        })?;
    load.on::<PlayerEditBook>()
        .priority(Priority::LOWEST)
        .handle(|this, _, e| {
            if this.core.settings().muted_books && remind(&this.core, e.player()) {
                e.cancel();
            }
            Ok(())
        })?;
    load.on::<AnvilPrepare>().handle(|this, ctx, e| {
        let player = e.player();
        if this.core.settings().muted_anvils
            && this.core.book().silence(player.to_u128(), now()).is_some()
            && names_anew(ctx, player, e.result().handle())
        {
            // Without a result there is nothing to take. No message: this runs per key typed.
            raw::items::set_count(e.result().handle(), 0)?;
        }
        Ok(())
    })?;
    Ok(())
}
