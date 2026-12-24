//! The look of every screen and its items. A screen is either framed, for one player and one
//! question, or a list. Back, the pages and close keep their slots.

use std::collections::HashMap;
use std::sync::Arc;

use soulshale_plugin::{ItemMeta, ItemStack, Profile, Result, Text, Uuid};

use super::{Button, Page, SIZE, Screen, history, lift, players, target};
use crate::core::Core;

pub const BACK: u8 = 45;
pub const PREVIOUS: u8 = 48;
/// What the screen wants to say about itself, or its one button of its own.
pub const INFO: u8 = 49;
pub const NEXT: u8 = 50;
pub const CLOSE: u8 = 53;
/// Who a question is about.
pub const SUBJECT: u8 = 13;
/// No button that leads to a question is on these two: a double click answers nothing.
pub const CANCEL: u8 = 38;
pub const CONFIRM: u8 = 42;
/// Entries on one page of a list: the four rows above the tabs.
pub const LIST: usize = 36;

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
    /// Marks what is shown now or still in force.
    pub glint: bool,
}

impl<'a> Icon<'a> {
    pub fn new(kind: &'a str, name: String) -> Icon<'a> {
        Icon {
            kind,
            name,
            lore: Vec::new(),
            head: None,
            glint: false,
        }
    }

    /// Puts what a click does below the rest, after an empty line.
    pub fn hint(&mut self, hint: String) {
        if !self.lore.is_empty() {
            self.lore.push(String::new());
        }
        self.lore.push(hint);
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
        if self.glint {
            meta = meta.glint(true);
        }
        ItemStack::of(self.kind, 1)?.with(&meta)
    }
}

impl Canvas<'_> {
    /// The markup of a message for the reader.
    pub fn markup(&self, key: &str, values: &[(&str, &str)]) -> String {
        self.core.markup(Some(self.viewer), key, values)
    }

    fn place(&mut self, slot: u8, item: ItemStack) {
        if let Some(place) = self.items.get_mut(usize::from(slot)) {
            *place = item;
        }
    }

    pub fn put(&mut self, slot: u8, icon: &Icon<'_>, button: Option<Button>) -> Result<()> {
        self.place(slot, icon.stack()?);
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

    pub fn back(&mut self, to: Screen) -> Result<()> {
        self.button(BACK, "minecraft:arrow", "menu.back", Button::Go(to))
    }

    /// The arrows of a list, only where there is a page to turn to.
    pub fn turns(&mut self, page: usize, pages: usize, to: impl Fn(usize) -> Screen) -> Result<()> {
        if page > 0 {
            let button = Button::Go(to(page - 1));
            self.button(PREVIOUS, "minecraft:arrow", "menu.previous", button)?;
        }
        if page + 1 < pages {
            let button = Button::Go(to(page + 1));
            self.button(NEXT, "minecraft:arrow", "menu.next", button)?;
        }
        Ok(())
    }

    /// `Page 1 of 3`, with what is listed.
    pub fn counter(&self, page: usize, pages: usize, count: usize) -> Icon<'static> {
        let (page, pages) = ((page + 1).to_string(), pages.to_string());
        let values = [("page", page.as_str()), ("pages", &pages)];
        let mut icon = Icon::new("minecraft:oak_sign", self.markup("menu.page", &values));
        let count = count.to_string();
        icon.lore
            .push(self.markup("menu.listed", &[("count", &count)]));
        icon
    }

    /// Fills the panes around the content of a screen.
    fn panes(&mut self, list: bool) -> Result<()> {
        let meta = ItemMeta::new().hide_tooltip();
        for slot in 0..u8::try_from(SIZE).unwrap_or(u8::MAX) {
            let (row, column) = (slot / 9, slot % 9);
            let pane = match (list, row) {
                (true, 4) => "minecraft:gray_stained_glass_pane",
                (true, 5) | (false, 0 | 5) => "minecraft:black_stained_glass_pane",
                (false, _) if column == 0 || column == 8 => "minecraft:black_stained_glass_pane",
                _ => continue,
            };
            self.place(slot, ItemStack::of(pane, 1)?.with(&meta)?);
        }
        Ok(())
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
    canvas.panes(matches!(
        screen,
        Screen::Players { .. } | Screen::History { .. }
    ))?;
    canvas.button(CLOSE, "minecraft:barrier", "menu.close", Button::Close)?;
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
