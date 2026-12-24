//! The placeholder API. Asked from any thread: only the book in memory is read.

use std::sync::{Arc, Weak};

use soulshale_plugin::Result;
use soulshale_plugin::services::{ServicePriority, register_placeholders};

use crate::core::{Core, now};
use crate::logic::placeholders;

pub fn register(core: &Arc<Core>) -> Result<()> {
    let core: Weak<Core> = Arc::downgrade(core);
    register_placeholders(
        "soulbans",
        ServicePriority::Normal,
        move |player, params| {
            let core = core.upgrade()?;
            let player = player.map(soulshale_plugin::Uuid::to_u128);
            placeholders::value(&core.book(), params, player, now())
        },
    )
}
