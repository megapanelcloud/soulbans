//! Banned players never enter the world. Asked twice: on the login thread before the server's
//! own checks, and again as the player logs in, for a ban given in between.

use std::sync::Arc;

use soulshale_plugin::event::{Event as _, LoginEvent, PlayerLogin, PlayerPreLogin};
use soulshale_plugin::{Concurrent, Load, Priority, Result, Text, Uuid, warn};

use crate::SoulBans;
use crate::actions;
use crate::core::{Core, now};
use crate::logic::book::{Entry, Kind};

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    load.on::<PlayerPreLogin>()
        .priority(Priority::LOWEST)
        .handle(|this, _, e| {
            check(&this.core, e);
            Ok(())
        })?;
    load.on::<PlayerLogin>()
        .priority(Priority::HIGHEST)
        .handle(|this, _, e| {
            check(&this.core, e);
            Ok(())
        })?;
    Ok(())
}

fn check(core: &Arc<Core>, e: &mut LoginEvent<'_>) {
    if let Some(screen) = refusal(core, e.player(), e.name()) {
        e.set_message(&screen);
        e.cancel();
    }
}

/// What a player reads who may not join.
pub fn refusal(core: &Arc<Core>, player: Uuid, name: &str) -> Option<Text> {
    if core.in_lockdown() && !actions::may(Some(player), "admin") {
        return Some(core.text(Some(player), "screen.lockdown", &[]));
    }
    let ban = core
        .book()
        .longest(player.to_u128(), Kind::Ban, now())
        .cloned();
    let Some(ban) = ban else {
        crate::vanilla::release(core, player);
        return None;
    };
    note_name(core, player, name);
    let screen = core.ban_screen(&ban).unwrap_or_else(|e| {
        warn!("the ban screen cannot be built: {e}");
        Text::plain("You are banned from this server")
    });
    Some(screen)
}

/// Keeps the name of a punished player current, so that moderators find it.
pub fn note_name(core: &Arc<Core>, player: Uuid, name: &str) {
    let target = player.to_u128();
    let renamed = core.book().name(target).is_some_and(|old| old != name);
    if renamed {
        let name = name.to_owned();
        core.change(|change| change.record(&Entry::Name { target, name }));
    }
}
