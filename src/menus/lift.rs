//! The question before a punishment is lifted.

use soulshale_plugin::Result;

use super::draw::{CANCEL, CONFIRM, Canvas, Icon, SUBJECT};
use super::{Button, Screen, players};
use crate::actions::{self, Target};
use crate::logic::book::Kind;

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
    canvas.put(SUBJECT, &head, None)?;
    let key = format!("menu.action.un{}", actions::node(kind));
    let mut yes = Icon::new("minecraft:lime_concrete", canvas.markup(&key, &[]));
    yes.lore.push(canvas.markup("menu.confirm.hint", &[]));
    let lift = Button::Lift(target.clone(), kind, id);
    canvas.put(CONFIRM, &yes, Some(lift))?;
    let cancel = Button::Go(from.clone());
    canvas.button(CANCEL, "minecraft:red_concrete", "menu.cancel", cancel)?;
    canvas.back(from.clone())?;
    let action = canvas
        .core
        .word(Some(canvas.viewer), &format!("kind.{}", kind.word()));
    let values = [("action", action.as_str()), ("player", &target.name)];
    Ok(canvas.markup("menu.ask-lift", &values))
}
