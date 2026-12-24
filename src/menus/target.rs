//! The screens about one player: what to do, how long, why, and the confirmation.

use soulshale_plugin::Result;

use super::draw::{CANCEL, CONFIRM, Canvas, INFO, Icon, SUBJECT};
use super::{Button, Draft, Filter, Screen, players};
use crate::actions::{self, Target};
use crate::core::now;
use crate::logic::book::Kind;
use crate::logic::duration::Length;
use crate::logic::template::escape;

/// The punishments, mildest last but for the kick, each with its lift in the row below.
const PUNISHMENTS: [(u8, Kind, &str); 5] = [
    (20, Kind::Ban, "minecraft:iron_door"),
    (21, Kind::Mute, "minecraft:name_tag"),
    (22, Kind::Timeout, "minecraft:clock"),
    (23, Kind::Warning, "minecraft:yellow_dye"),
    (24, Kind::Kick, "minecraft:rabbit_foot"),
];

/// From a punishment to what lifts it.
const BELOW: u8 = 9;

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

fn timed(kind: Kind) -> bool {
    matches!(kind, Kind::Ban | Kind::Timeout | Kind::Mute)
}

fn draft(who: &Target, kind: Kind) -> Draft {
    Draft {
        target: who.clone(),
        kind,
        length: None,
        reason: String::new(),
    }
}

/// The screen that starts a punishment.
fn start(who: &Target, kind: Kind) -> Screen {
    if timed(kind) {
        Screen::Length(draft(who, kind))
    } else {
        Screen::Reason(draft(who, kind))
    }
}

/// Why a punishment cannot be given now, where the reader may know it. The action itself
/// refuses all the same.
fn locked(canvas: &Canvas<'_>, who: &Target, kind: Kind, online: bool) -> Option<&'static str> {
    if canvas.viewer.to_u128() == who.uuid.to_u128() {
        return Some("menu.locked.self");
    }
    if kind == Kind::Kick {
        return (!online).then_some("menu.locked.offline");
    }
    let listed = kind == Kind::Ban && players::may_list(canvas.viewer, Filter::Banned);
    let told = listed || actions::may(Some(canvas.viewer), "history");
    let id = who.uuid.to_u128();
    let in_force = timed(kind) && canvas.core.book().longest(id, kind, now()).is_some();
    (told && in_force).then_some("menu.locked.already")
}

fn punishments(canvas: &mut Canvas<'_>, who: &Target, online: bool) -> Result<()> {
    for (slot, kind, item) in PUNISHMENTS {
        if !actions::may(Some(canvas.viewer), actions::node(kind)) {
            continue;
        }
        if let Some(why) = locked(canvas, who, kind, online) {
            let word = canvas
                .core
                .word(Some(canvas.viewer), &format!("kind.{}", kind.word()));
            let name = canvas.markup("menu.locked.name", &[("action", &word)]);
            let mut icon = Icon::new("minecraft:gray_dye", name);
            icon.lore.push(canvas.markup(why, &[]));
            canvas.put(slot, &icon, None)?;
            continue;
        }
        let mut icon = Icon::new(item, title_of(canvas, kind));
        let about = format!("menu.about.{}", actions::node(kind));
        icon.lore.push(canvas.markup(&about, &[]));
        let hint = if timed(kind) {
            "menu.hint.length"
        } else {
            "menu.hint.reason"
        };
        icon.hint(canvas.markup(hint, &[]));
        canvas.put(slot, &icon, Some(Button::Go(start(who, kind))))?;
    }
    Ok(())
}

pub fn player(canvas: &mut Canvas<'_>, who: &Target) -> Result<String> {
    let online = actions::is_online(who.uuid);
    let mut head = players::head(canvas, who);
    let presence = if online {
        "menu.presence.online"
    } else {
        "menu.presence.offline"
    };
    head.lore.insert(0, canvas.markup(presence, &[]));
    canvas.put(SUBJECT, &head, None)?;
    punishments(canvas, who, online)?;
    lifts(canvas, who)?;
    if actions::may(Some(canvas.viewer), "history") {
        let name = canvas.markup("menu.action.history", &[]);
        let mut icon = Icon::new("minecraft:book", name);
        icon.lore.push(canvas.markup("menu.about.history", &[]));
        icon.hint(canvas.markup("menu.hint.read", &[]));
        let history = Screen::History {
            target: who.clone(),
            page: 0,
        };
        canvas.put(INFO, &icon, Some(Button::Go(history)))?;
    }
    canvas.back(Screen::Players {
        filter: Filter::Online,
        page: 0,
    })?;
    Ok(canvas.markup("menu.player", &[("player", &who.name)]))
}

/// Buttons for what is in force and the reader may lift.
fn lifts(canvas: &mut Canvas<'_>, who: &Target) -> Result<()> {
    let id = who.uuid.to_u128();
    for (slot, kind, _) in PUNISHMENTS {
        let in_force = canvas.core.book().longest(id, kind, now()).is_some();
        let right = format!("un{}", actions::node(kind));
        if in_force && actions::may(Some(canvas.viewer), &right) {
            let name = canvas.markup(&format!("menu.action.{right}"), &[]);
            let mut icon = Icon::new("minecraft:lime_dye", name);
            icon.lore.push(canvas.markup("menu.about.lift", &[]));
            icon.hint(canvas.markup("menu.entry.lift", &[]));
            let from = Screen::Player(who.clone());
            let lift = super::lift::ask(who, kind, None, from);
            canvas.put(slot + BELOW, &icon, Some(lift))?;
        }
    }
    Ok(())
}

/// Says up to when the reader can go, where there is a limit.
fn limit(canvas: &mut Canvas<'_>, kind: Kind) -> Result<()> {
    let settings = canvas.core.settings();
    let own = (!actions::may(Some(canvas.viewer), "unlimited")).then_some(settings.moderator_max);
    let (max, more) = match kind {
        Kind::Timeout if own.is_none_or(|own| own >= settings.timeout_max) => {
            (Some(settings.timeout_max), "menu.limit.timeout")
        }
        _ => (own, "menu.limit.more"),
    };
    let Some(max) = max else {
        return Ok(());
    };
    let span = canvas.core.span(Some(canvas.viewer), max);
    let name = canvas.markup("menu.limit", &[("max", &span)]);
    let mut icon = Icon::new("minecraft:oak_sign", name);
    icon.lore.push(canvas.markup(more, &[]));
    canvas.put(INFO, &icon, None)
}

/// A length as a button and a summary call it.
fn length_word(canvas: &Canvas<'_>, length: Length) -> String {
    match length {
        Length::For(seconds) => canvas.core.span(Some(canvas.viewer), seconds),
        Length::Permanent => canvas.core.word(Some(canvas.viewer), "length.permanent"),
    }
}

pub fn lengths(canvas: &mut Canvas<'_>, draft: &Draft) -> Result<String> {
    let settings = canvas.core.settings();
    // Only what the reader may give.
    let allowed = actions::offered(&settings, Some(canvas.viewer), draft.kind);
    if allowed.is_empty() {
        let icon = Icon::new("minecraft:paper", canvas.markup("menu.length.none", &[]));
        canvas.put(SUBJECT, &icon, None)?;
    }
    for (index, length) in allowed.into_iter().enumerate() {
        let item = match length {
            Length::For(_) => "minecraft:clock",
            Length::Permanent => "minecraft:bedrock",
        };
        let name = match length {
            Length::For(_) => {
                canvas.markup("menu.length", &[("length", &length_word(canvas, length))])
            }
            Length::Permanent => canvas.markup("menu.length.permanent", &[]),
        };
        let mut icon = Icon::new(item, name);
        icon.lore.push(canvas.markup("menu.hint.reason", &[]));
        let next = Screen::Reason(Draft {
            length: Some(length),
            ..draft.clone()
        });
        canvas.put(choice_slot(index), &icon, Some(Button::Go(next)))?;
    }
    limit(canvas, draft.kind)?;
    canvas.back(Screen::Player(draft.target.clone()))?;
    Ok(title(canvas, "menu.ask-length", draft))
}

pub fn reasons(canvas: &mut Canvas<'_>, draft: &Draft) -> Result<String> {
    let settings = canvas.core.settings();
    let none = String::new();
    let all = settings.reasons.iter().take(20).chain([&none]);
    for (index, reason) in all.enumerate() {
        let item = if reason.is_empty() {
            "minecraft:map"
        } else {
            "minecraft:paper"
        };
        let text = canvas.core.reason_or_none(Some(canvas.viewer), reason);
        let name = canvas.markup("menu.reason", &[("reason", &text)]);
        let mut icon = Icon::new(item, name);
        icon.lore.push(canvas.markup("menu.hint.check", &[]));
        let next = Screen::Confirm(Draft {
            reason: actions::clean_reason(reason),
            ..draft.clone()
        });
        canvas.put(choice_slot(index), &icon, Some(Button::Go(next)))?;
    }
    canvas.back(if timed(draft.kind) {
        Screen::Length(draft.clone())
    } else {
        Screen::Player(draft.target.clone())
    })?;
    Ok(title(canvas, "menu.ask-reason", draft))
}

pub fn confirm(canvas: &mut Canvas<'_>, draft: &Draft) -> Result<String> {
    let viewer = Some(canvas.viewer);
    let mut head = players::head(canvas, &draft.target);
    head.lore.clear();
    if let Some(length) = draft.length {
        let text = length_word(canvas, length);
        head.lore
            .push(canvas.markup("menu.summary.length", &[("length", &text)]));
    }
    let reason = canvas.core.reason_or_none(viewer, &draft.reason);
    head.lore
        .push(canvas.markup("menu.summary.reason", &[("reason", &reason)]));
    head.name = format!(
        "{} <white>{}",
        title_of(canvas, draft.kind),
        escape(&draft.target.name)
    );
    canvas.put(SUBJECT, &head, None)?;
    let mut yes = Icon::new(
        "minecraft:lime_concrete",
        canvas.markup("menu.confirm", &[]),
    );
    yes.lore.push(canvas.markup("menu.confirm.hint", &[]));
    // No choice of the screen before is on this slot: a double click confirms nothing.
    canvas.put(CONFIRM, &yes, Some(Button::Punish(draft.clone())))?;
    let cancel = Button::Go(Screen::Player(draft.target.clone()));
    canvas.button(CANCEL, "minecraft:red_concrete", "menu.cancel", cancel)?;
    canvas.back(Screen::Reason(draft.clone()))?;
    Ok(title(canvas, "menu.ask-confirm", draft))
}
