//! The commands. `/ban`, `/kick`, `/pardon` and `/banlist` take the place of the server's.

mod admin;
mod delete;
mod help;
mod lift;
mod punish;
mod records;

use std::sync::Arc;

use soulshale_plugin::{
    ArgType, Command, Concurrent, Error, Invocation, Load, OfflinePlayer, PermissionDefault,
    Player, Result, Sender, Uuid, scheduler, warn,
};

use crate::SoulBans;
use crate::actions::Target;
use crate::core::Core;
use crate::logic::book::uuid_text;

pub type Node = Command<SoulBans, Concurrent>;

/// The rights, for operators unless a permission plugin says otherwise.
const RIGHTS: [&str; 16] = [
    "ban",
    "unban",
    "kick",
    "timeout",
    "untimeout",
    "mute",
    "unmute",
    "warn",
    "unwarn",
    "history",
    "banlist",
    "menu",
    "notify",
    "unlimited",
    "exempt",
    "admin",
];

/// Longest player name looked up.
pub const MAX_NAME: usize = 48;

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    for right in RIGHTS {
        load.permission(&format!("soulbans.{right}"), PermissionDefault::Op)?;
    }
    punish::register(load)?;
    lift::register(load)?;
    records::register(load)?;
    admin::register(load)
}

/// The player behind a command; `None` for the console and command blocks.
pub fn sender(inv: &Invocation<'_>) -> Option<Uuid> {
    match inv.sender() {
        Sender::Player(uuid) => Some(uuid),
        _ => None,
    }
}

/// Command blocks and data packs do not moderate.
pub fn trusted(inv: &Invocation<'_>) -> bool {
    matches!(inv.sender(), Sender::Player(_) | Sender::Console)
}

fn online_names() -> Result<Vec<String>> {
    Ok(Player::online()?
        .iter()
        .filter_map(|p| p.name().ok())
        .collect())
}

/// A `<player>` argument suggesting the players online.
pub fn player_argument() -> Node {
    Node::argument("player", ArgType::Word).suggests(|_, _, _| online_names())
}

/// A player this server knows by name: online, joined before, or punished.
pub fn known(core: &Core, name: &str) -> Option<Target> {
    if let Ok(player) = Player::find(name)
        && let Ok(name) = player.name()
    {
        let uuid = player.uuid();
        return Some(Target { uuid, name });
    }
    if let Ok((player, name)) = OfflinePlayer::find(name) {
        let uuid = player.uuid;
        return Some(Target { uuid, name });
    }
    core.book().find_name(name).map(|(id, name)| Target {
        uuid: Uuid::from_u128(id),
        name: name.to_owned(),
    })
}

/// The account of a name the server never saw. Waits for the account service.
pub fn looked_up(name: &str) -> Result<Target> {
    #[derive(serde::Deserialize)]
    struct Profile {
        id: String,
        name: String,
    }
    let json = OfflinePlayer::lookup(name, 0)?;
    let unreadable = || Error::msg("the profile cannot be read");
    let profile: Profile = serde_json::from_str(&json).map_err(|_| unreadable())?;
    let uuid = Uuid::from_u128(uuid_text::parse(&profile.id).ok_or_else(unreadable)?);
    Ok(Target {
        uuid,
        name: profile.name,
    })
}

/// Runs `f` for the player of a name; a name the server never saw is looked up in the
/// background first.
pub fn with_target(
    core: &Arc<Core>,
    who: Option<Uuid>,
    name: &str,
    f: impl FnOnce(&Arc<Core>, Target) + Send + 'static,
) -> Result<i32> {
    let name: String = name.chars().take(MAX_NAME).collect();
    if let Some(target) = known(core, &name) {
        f(core, target);
        return Ok(1);
    }
    let core = Arc::clone(core);
    scheduler::run_async(move || match looked_up(&name) {
        Ok(target) => f(&core, target),
        Err(_) => {
            warn!("no account of the name {name} was found");
            core.say(who, "error.unknown-player", &[("player", &name)]);
        }
    })?;
    Ok(1)
}
