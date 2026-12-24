//! Items of a screen.

use std::collections::HashMap;
use std::sync::Arc;

use soulshale_plugin::{ItemMeta, ItemStack, Profile, Result, Text, Uuid};

use super::{Button, Page, SIZE, Screen, history, lift, players, target};
use crate::core::Core;

/// A screen being filled for one reader.
pub struct Canvas<'a> {
    pub core: &'a Arc<Core>,
    pub viewer: Uuid,
    items: Vec<ItemStack>,
    buttons: HashMap<u8, Button>,
}

/// What an item looks like.
pub struct Icon<'a> {
    pub kind: &'a str,
    /// MiniMessage.
    pub name: String,
    pub lore: Vec<String>,
    /// Whose head a player head shows.
    pub head: Option<Uuid>,
}

impl<'a> Icon<'a> {
    pub fn new(kind: &'a str, name: String) -> Icon<'a> {
        Icon {
            kind,
            name,
            lore: Vec::new(),
            head: None,
        }
    }

    fn stack(&self) -> Result<ItemStack> {
        // Item names and lore are italic unless they say otherwise.
        let upright = |markup: &str| Text::mini(&format!("<!italic>{markup}"));
        let mut meta = ItemMeta::new()
            .name(upright(&self.name))
            .hide("attribute_modifiers");
        if !self.lore.is_empty() {
            meta = meta.lore(self.lore.iter().map(|l| upright(l)));
        }
        if let Some(head) = self.head {
            meta = meta.profile(&Profile::id(head));
        }
        ItemStack::of(self.kind, 1)?.with(&meta)
    }
}

impl Canvas<'_> {
    /// The markup of a message for the reader.
    pub fn markup(&self, key: &str, values: &[(&str, &str)]) -> String {
        self.core.markup(Some(self.viewer), key, values)
    }

    pub fn put(&mut self, slot: u8, icon: &Icon<'_>, button: Option<Button>) -> Result<()> {
        let Some(place) = self.items.get_mut(usize::from(slot)) else {
            return Ok(());
        };
        *place = icon.stack()?;
        if let Some(button) = button {
            self.buttons.insert(slot, button);
        }
        Ok(())
    }

    /// A button named by a message.
    pub fn button(&mut self, slot: u8, kind: &str, key: &str, button: Button) -> Result<()> {
        let icon = Icon::new(kind, self.markup(key, &[]));
        self.put(slot, &icon, Some(button))
    }
}

pub fn page(core: &Arc<Core>, viewer: Uuid, screen: &Screen) -> Result<Page> {
    let mut canvas = Canvas {
        core,
        viewer,
        items: (0..SIZE)
            .map(|_| ItemStack::from_handle(Default::default()))
            .collect(),
        buttons: HashMap::new(),
    };
    let title = match screen {
        Screen::Players { filter, page } => players::draw(&mut canvas, *filter, *page)?,
        Screen::Player(who) => target::player(&mut canvas, who)?,
        Screen::Length(draft) => target::lengths(&mut canvas, draft)?,
        Screen::Reason(draft) => target::reasons(&mut canvas, draft)?,
        Screen::Confirm(draft) => target::confirm(&mut canvas, draft)?,
        Screen::History { target, page } => history::draw(&mut canvas, target, *page)?,
        Screen::Lift {
            target,
            kind,
            id,
            from,
        } => lift::draw(&mut canvas, target, *kind, *id, from)?,
    };
    Ok(Page {
        title: Text::mini(&title),
        items: canvas.items,
        buttons: canvas.buttons,
    })
}
