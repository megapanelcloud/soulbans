//! The moderation menu (`/punish`): pick a player, a punishment, how long and why; look at the
//! history and lift. Every screen has six rows, so one menu changes in place.

mod draw;
mod history;
mod lift;
mod players;
mod target;

use std::collections::HashMap;
use std::sync::Arc;

use soulshale_plugin::{Ctx, ItemStack, Menu, Result, Text, Uuid, error};

use crate::actions::{self, Request, Target};
use crate::core::{Core, lock};
use crate::feedback::Cue;
use crate::logic::book::Kind;
use crate::logic::duration::Length;

/// The slots of a menu.
pub const SIZE: u32 = 54;

/// Which players the first screen lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Online,
    Banned,
    Silenced,
}

/// A punishment being put together.
#[derive(Clone, Debug)]
pub struct Draft {
    pub target: Target,
    pub kind: Kind,
    pub length: Option<Length>,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub enum Screen {
    Players {
        filter: Filter,
        page: usize,
    },
    Player(Target),
    Length(Draft),
    Reason(Draft),
    Confirm(Draft),
    History {
        target: Target,
        page: usize,
    },
    /// Asks before lifting; `from` is where to go back to.
    Lift {
        target: Target,
        kind: Kind,
        id: Option<u64>,
        from: Box<Screen>,
    },
}

/// What a click on a slot does.
#[derive(Clone, Debug)]
pub enum Button {
    Go(Screen),
    Punish(Draft),
    /// Lift a kind; of warnings one by id, without one the latest.
    Lift(Target, Kind, Option<u64>),
    Close,
}

#[derive(Debug)]
pub struct Session {
    pub container: u32,
    pub screen: Screen,
    pub buttons: HashMap<u8, Button>,
}

/// A screen ready to be shown.
pub struct Page {
    pub title: Text,
    pub items: Vec<ItemStack>,
    pub buttons: HashMap<u8, Button>,
}

/// Opens the menu for a moderator, or changes the open one. Runs on the moderator's owner.
pub fn show(core: &Arc<Core>, ctx: &Ctx<'_>, viewer: Uuid, screen: Screen) -> Result<()> {
    let page = draw::page(core, viewer, &screen)?;
    let key = viewer.to_u128();
    let open = lock(&core.menus).get(&key).map(|s| s.container);
    if let Some(container) = open {
        let menu = ctx.player(viewer).menu();
        menu.set_contents(0, &page.items)?;
        menu.set_title(&page.title)?;
        lock(&core.menus).insert(
            key,
            Session {
                container,
                screen,
                buttons: page.buttons,
            },
        );
        return Ok(());
    }
    let mut menu = Menu::chest(SIZE / 9, page.title);
    for (slot, item) in (0..).zip(page.items) {
        if !item.is_empty() {
            menu = menu.set(slot, item);
        }
    }
    let container = ctx.player(viewer).open(&menu)?;
    let session = Session {
        container,
        screen,
        buttons: page.buttons,
    };
    lock(&core.menus).insert(key, session);
    Ok(())
}

pub fn click(core: &Arc<Core>, ctx: &Ctx<'_>, viewer: Uuid, slot: u8) -> Result<()> {
    let found = lock(&core.menus)
        .get(&viewer.to_u128())
        .map(|s| (s.buttons.get(&slot).cloned(), s.screen.clone()));
    let Some((Some(button), screen)) = found else {
        return Ok(());
    };
    // Rights may have changed since the menu was opened.
    if !actions::may(Some(viewer), "menu") {
        return ctx.player(viewer).menu().close();
    }
    match button {
        Button::Go(next) => {
            core.cue(Some(viewer), Cue::Click);
            show(core, ctx, viewer, next)
        }
        Button::Close => ctx.player(viewer).menu().close(),
        Button::Punish(draft) => punish(core, ctx, viewer, draft),
        Button::Lift(target, kind, id) => {
            let by = actions::actor(Some(viewer));
            if let Err(why) = actions::lift(core, &by, &target, kind, id) {
                core.refuse(Some(viewer), why, &target.name);
            }
            // Back to where it was asked for, with what is true now.
            let back = match screen {
                Screen::Lift { from, .. } => *from,
                other => other,
            };
            show(core, ctx, viewer, back)
        }
    }
}

fn punish(core: &Arc<Core>, ctx: &Ctx<'_>, viewer: Uuid, draft: Draft) -> Result<()> {
    let by = actions::actor(Some(viewer));
    let back = draft.target.clone();
    let request = Request {
        target: draft.target,
        kind: draft.kind,
        length: draft.length,
        reason: draft.reason,
    };
    if let Err(why) = actions::punish(core, &by, &request) {
        core.refuse(Some(viewer), why, &back.name);
    }
    show(core, ctx, viewer, Screen::Player(back))
}

/// Forgets the session of the menu that closed.
pub fn closed(core: &Core, viewer: Uuid, container: u32) {
    let mut menus = lock(&core.menus);
    let key = viewer.to_u128();
    if menus.get(&key).is_some_and(|s| s.container == container) {
        menus.remove(&key);
    }
}

/// Closes every menu as the plugin stops: nobody would guard its slots any more.
pub fn close_all(core: &Core, ctx: &Ctx<'_>) {
    let viewers: Vec<u128> = lock(&core.menus).keys().copied().collect();
    for viewer in viewers {
        if let Err(e) = ctx.player(Uuid::from_u128(viewer)).menu().close() {
            error!("a moderation menu cannot be closed: {e}");
        }
    }
    lock(&core.menus).clear();
}
