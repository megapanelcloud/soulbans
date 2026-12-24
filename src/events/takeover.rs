//! `/ban`, `/kick`, `/pardon` and `/banlist` are this plugin's, typed with or without
//! `minecraft:`. It registers them, but where the server has `commands.bukkit-commands` on (its
//! default) it keeps its own, so the line is handed over as it is run.

use soulshale_plugin::event::{PlayerCommand, ServerCommand};
use soulshale_plugin::{
    Concurrent, Load, OfflinePlayer, Player, Priority, Result, Text, Uuid, warn,
};

use crate::SoulBans;
use crate::actions;
use crate::logic::rules::{Redirect, redirect};

/// A player with the plugin's right, with the server's permission for its command, or an
/// operator: whoever one of the two commands would obey. Anybody else keeps getting the server's
/// answer to an unknown command.
fn concerns(player: Uuid, redirect: &Redirect) -> bool {
    let vanilla = format!("minecraft.command.{}", redirect.command);
    let allowed = Player::new(player)
        .has_permission(&vanilla)
        .unwrap_or_else(|e| {
            warn!("a permission cannot be checked: {e}");
            true
        });
    allowed
        || actions::may(Some(player), redirect.right)
        || OfflinePlayer::of(player).is_op().unwrap_or_else(|e| {
            warn!("the operators cannot be read: {e}");
            true
        })
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    // Last, so that other plugins see the command as it was typed.
    load.on::<PlayerCommand>()
        .priority(Priority::HIGHEST)
        .ignore_cancelled()
        .handle(|_, _, e| {
            if let Some(redirect) = redirect(e.text(), false)
                && concerns(e.player(), &redirect)
            {
                e.set_text(&Text::plain(redirect.line));
            }
            Ok(())
        })?;
    load.on::<ServerCommand>()
        .priority(Priority::HIGHEST)
        .ignore_cancelled()
        .handle(|_, _, e| {
            if let Some(redirect) = redirect(e.command(), true) {
                e.set_command(&Text::plain(redirect.line));
            }
            Ok(())
        })?;
    Ok(())
}
