//! What the server tells the plugin.

mod join;
mod login;
mod menu;
mod silence;
mod takeover;

use soulshale_plugin::{Concurrent, Load, Result};

use crate::SoulBans;

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    login::register(load)?;
    join::register(load)?;
    silence::register(load)?;
    takeover::register(load)?;
    menu::register(load)
}
