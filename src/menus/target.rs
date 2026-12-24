//! The screens about one player: what to do, how long, why, and the confirmation.

use soulshale_plugin::Result;

use super::draw::{Canvas, Icon};
use super::{Button, Draft, Filter, Screen, players};
use crate::actions::{self, Target};
use crate::core::now;
use crate::logic::book::Kind;
use crate::logic::duration::{Length, short};
use crate::logic::template::escape;

/// The slot of a choice: three rows of seven.
fn choice_slot(index: usize) -> u8 {
    let (row, column) = (index / 7 + 1, index % 7 + 1);
    u8::try_from(row * 9 + column).unwrap_or(u8::MAX)
}

fn title_of(canvas: &Canvas<'_>, kind: Kind) -> String {
    let word = actions::node(kind);
    canvas.markup(&format!("menu.action.{word}"), &[])
}

/// A title with the action's name in plain words.
fn title(canvas: &Canvas<'_>, key: &str, draft: &Draft) -> String {
    let action = canvas
        .core
        .word(Some(canvas.viewer), &format!("kind.{}", draft.kind.word()));
    canvas.markup(key, &[("action", &action), ("player", &draft.target.name)])
}

pub fn player(canvas: &mut Canvas<'_>, who: &Target) -> Result<String> {
    let head = players::head(canvas, who);
    canvas.put(4, &head, None)?;
    let draft = |kind| Draft {
        target: who.clone(),
        kind,
        length: None,
        reason: String::new(),
    };
    let timed = |kind| Button::Go(Screen::Length(draft(kind)));
    let plain = |kind| Button::Go(Screen::Reason(draft(kind)));
    let punishments = [
        (19, Kind::Ban, "minecraft:iron_door", timed(Kind::Ban)),
        (21, Kind::Kick, "minecraft:rabbit_foot", plain(Kind::Kick)),
        (23, Kind::Timeout, "minecraft:clock", timed(Kind::Timeout)),
        (25, Kind::Mute, "minecraft:name_tag", timed(Kind::Mute)),
        (
            30,
            Kind::Warning,
            "minecraft:yellow_dye",
            plain(Kind::Warning),
        ),
    ];
    let viewer = Some(canvas.viewer);
    for (slot, kind, item, button) in punishments {
        if actions::may(viewer, actions::node(kind)) {
            let icon = Icon::new(item, title_of(canvas, kind));
            canvas.put(slot, &icon, Some(button))?;
        }
    }
    if actions::may(viewer, "history") {
        let history = Screen::History {
            target: who.clone(),
            page: 0,
        };
        canvas.button(
            32,
            "minecraft:book",
            "menu.action.history",
            Button::Go(history),
        )?;
    }
    lifts(canvas, who)?;
    let back = Screen::Players {
        filter: Filter::Online,
        page: 0,
    };
    canvas.button(45, "minecraft:arrow", "menu.back", Button::Go(back))?;
    canvas.button(53, "minecraft:barrier", "menu.close", Button::Close)?;
    Ok(canvas.markup("menu.player", &[("player", &who.name)]))
}

/// Buttons for what is in force and the reader may lift.
fn lifts(canvas: &mut Canvas<'_>, who: &Target) -> Result<()> {
    let kinds = [
        (37, Kind::Ban),
        (39, Kind::Mute),
        (41, Kind::Timeout),
        (43, Kind::Warning),
    ];
    let id = who.uuid.to_u128();
    for (slot, kind) in kinds {
        let in_force = canvas.core.book().longest(id, kind, now()).is_some();
        let right = format!("un{}", actions::node(kind));
        if in_force && actions::may(Some(canvas.viewer), &right) {
            let key = format!("menu.action.{right}");
            let from = Screen::Player(who.clone());
            let lift = super::lift::ask(who, kind, None, from);
            canvas.button(slot, "minecraft:lime_dye", &key, lift)?;
        }
    }
    Ok(())
}

pub fn lengths(canvas: &mut Canvas<'_>, draft: &Draft) -> Result<String> {
    let settings = canvas.core.settings();
    let choices = match draft.kind {
        Kind::Timeout => &settings.timeouts,
        Kind::Mute => &settings.mutes,
        _ => &settings.bans,
    };
    let limit = (!actions::may(Some(canvas.viewer), "unlimited")).then_some(settings.moderator_max);
    // Only what the reader may give.
    let allowed = choices
        .iter()
        .filter(|&&l| crate::logic::rules::check_length(l, limit).is_ok());
    for (index, &length) in allowed.enumerate() {
        let text = match length {
            Length::For(seconds) => short(seconds),
            Length::Permanent => canvas.core.word(Some(canvas.viewer), "length.permanent"),
        };
        let icon = Icon::new(
            "minecraft:clock",
            canvas.markup("menu.length", &[("length", &text)]),
        );
        let next = Draft {
            length: Some(length),
            ..draft.clone()
        };
        canvas.put(
            choice_slot(index),
            &icon,
            Some(Button::Go(Screen::Reason(next))),
        )?;
    }
    back_to_player(canvas, &draft.target)?;
    Ok(title(canvas, "menu.ask-length", draft))
}

pub fn reasons(canvas: &mut Canvas<'_>, draft: &Draft) -> Result<String> {
    let settings = canvas.core.settings();
    let none = String::new();
    let all = settings.reasons.iter().take(20).chain([&none]);
    for (index, reason) in all.enumerate() {
        let text = canvas.core.reason_or_none(Some(canvas.viewer), reason);
        let icon = Icon::new(
            "minecraft:paper",
            canvas.markup("menu.reason", &[("reason", &text)]),
        );
        let next = Draft {
            reason: actions::clean_reason(reason),
            ..draft.clone()
        };
        canvas.put(
            choice_slot(index),
            &icon,
            Some(Button::Go(Screen::Confirm(next))),
        )?;
    }
    back_to_player(canvas, &draft.target)?;
    Ok(title(canvas, "menu.ask-reason", draft))
}

pub fn confirm(canvas: &mut Canvas<'_>, draft: &Draft) -> Result<String> {
    let viewer = Some(canvas.viewer);
    let mut head = players::head(canvas, &draft.target);
    head.lore.clear();
    if let Some(length) = draft.length {
        let text = match length {
            Length::For(seconds) => short(seconds),
            Length::Permanent => canvas.core.word(viewer, "length.permanent"),
        };
        head.lore
            .push(canvas.markup("menu.summary.length", &[("length", &text)]));
    }
    let reason = canvas.core.reason_or_none(viewer, &draft.reason);
    head.lore
        .push(canvas.markup("menu.summary.reason", &[("reason", &reason)]));
    head.name = format!(
        "{} <yellow>{}",
        title_of(canvas, draft.kind),
        escape(&draft.target.name)
    );
    canvas.put(13, &head, None)?;
    let punish = Button::Punish(draft.clone());
    // No choice of the screen before is on this slot: a double click confirms nothing.
    canvas.button(40, "minecraft:lime_concrete", "menu.confirm", punish)?;
    back_to_player(canvas, &draft.target)?;
    Ok(title(canvas, "menu.ask-confirm", draft))
}

fn back_to_player(canvas: &mut Canvas<'_>, who: &Target) -> Result<()> {
    let back = Button::Go(Screen::Player(who.clone()));
    canvas.button(45, "minecraft:arrow", "menu.back", back)
}
