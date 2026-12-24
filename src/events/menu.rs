//! Clicks, drags and closing of the moderation menu.

use soulshale_plugin::abi::events::{click, menu_flag};
use soulshale_plugin::event::{Event as _, InventoryClick, InventoryClose, InventoryDrag};
use soulshale_plugin::{Concurrent, Load, LockedSlots, Result};

use crate::SoulBans;
use crate::core::lock;
use crate::menus::{self, SIZE};

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    load.on::<InventoryClick>().handle(|this, ctx, e| {
        let ours = e.flags() & menu_flag::PLUGIN != 0
            && lock(&this.core.menus).contains_key(&e.player().to_u128());
        if !ours {
            return Ok(());
        }
        let refused = e.is_cancelled();
        LockedSlots::top(SIZE).guard_click(e);
        let plain = matches!(e.click(), click::PICKUP | click::QUICK_MOVE);
        let slot = u8::try_from(e.slot()).ok().filter(|&s| u32::from(s) < SIZE);
        match slot {
            Some(slot) if plain && !refused => menus::click(&this.core, ctx, e.player(), slot),
            _ => Ok(()),
        }
    })?;
    load.on::<InventoryDrag>().handle(|this, _, e| {
        if lock(&this.core.menus).contains_key(&e.player().to_u128()) {
            LockedSlots::top(SIZE).guard_drag(e);
        }
        Ok(())
    })?;
    // Nested: a menu this plugin closes or replaces ends its session as any other.
    load.on::<InventoryClose>().nested().handle(|this, _, e| {
        menus::closed(&this.core, e.player(), e.container());
        Ok(())
    })?;
    Ok(())
}
