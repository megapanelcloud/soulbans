//! The question before a punishment is lifted.

use soulshale_plugin::Result;

use super::draw::Canvas;
use super::{Button, Screen, players};
use crate::actions::{self, Target};
use crate::logic::book::Kind;

/// Bottom middle: nothing that leads here is on it, so a double click lifts nothing.
const CONFIRM: u8 = 49;

/// The button that leads to the question.
pub fn ask(target: &Target, kind: Kind, id: Option<u64>, from: Screen) -> Button {
    Button::Go(Screen::Lift {
        target: target.clone(),
        kind,
        id,
        from: Box::new(from),
    })
}

pub fn draw(
    canvas: &mut Canvas<'_>,
    target: &Target,
    kind: Kind,
    id: Option<u64>,
    from: &Screen,
) -> Result<String> {
    let head = players::head(canvas, target);
    canvas.put(13, &head, None)?;
    let lift = Button::Lift(target.clone(), kind, id);
    let key = format!("menu.action.un{}", actions::node(kind));
    canvas.button(CONFIRM, "minecraft:lime_concrete", &key, lift)?;
    let back = Button::Go(from.clone());
    canvas.button(45, "minecraft:arrow", "menu.back", back)?;
    let action = canvas
        .core
        .word(Some(canvas.viewer), &format!("kind.{}", kind.word()));
    let values = [("action", action.as_str()), ("player", &target.name)];
    Ok(canvas.markup("menu.ask-lift", &values))
}
