//! What a player is told on joining, and what is remembered of its client.

use std::sync::Arc;

use soulshale_plugin::event::{PlayerClientOptions, PlayerJoin};
use soulshale_plugin::{Concurrent, Load, Player, Priority, Result, Uuid};

use super::login;
use crate::SoulBans;
use crate::actions;
use crate::core::{Core, now};
use crate::logic::book::Entry;

/// Ticks until the client has told its language.
const SETTLE: u64 = 40;

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    // Sent as the player joins and on every change.
    load.on::<PlayerClientOptions>().handle(|this, _, e| {
        this.core.set_locale(e.player().to_u128(), e.locale());
        Ok(())
    })?;
    load.on::<PlayerJoin>()
        .priority(Priority::HIGHEST)
        .handle(|this, _, e| {
            let player = e.player();
            // Banned between the login and now.
            if let Some(screen) = login::refusal(&this.core, player, e.name()) {
                return Player::new(player).kick(screen);
            }
            login::note_name(&this.core, player, e.name());
            let core = Arc::clone(&this.core);
            soulshale_plugin::scheduler::run_on(
                soulshale_plugin::Owner::of_entity(player),
                SETTLE,
                move |_| {
                    greet(&core, player);
                    Ok(())
                },
            )?;
            Ok(())
        })?;
    Ok(())
}

fn greet(core: &Arc<Core>, player: Uuid) {
    let reader = Some(player);
    if core.in_lockdown() && actions::may(reader, "admin") {
        core.say(reader, "admin.lockdown", &[]);
    }
    let untold: Vec<(u64, String)> = core
        .book()
        .untold(player.to_u128())
        .iter()
        .filter(|p| p.is_active(now()))
        .map(|p| (p.id, p.reason.clone()))
        .collect();
    for (id, reason) in untold {
        let reason = core.reason_or_none(reader, &reason);
        core.say(reader, "you.warned-away", &[("reason", &reason)]);
        core.change(|change| change.record(&Entry::Told { id }));
    }
    super::silence::remind(core, player);
}
