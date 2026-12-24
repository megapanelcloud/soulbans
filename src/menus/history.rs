//! A player's history, the latest first.

use soulshale_plugin::Result;

use super::draw::{Canvas, Icon};
use super::{Button, Screen};
use crate::actions::{self, Target};
use crate::core::now;
use crate::logic::book::{Kind, Punishment};
use crate::logic::time;

const PAGE: usize = 45;

fn item(kind: Kind) -> &'static str {
    match kind {
        Kind::Ban => "minecraft:iron_door",
        Kind::Kick => "minecraft:rabbit_foot",
        Kind::Timeout => "minecraft:clock",
        Kind::Mute => "minecraft:name_tag",
        Kind::Warning => "minecraft:yellow_dye",
    }
}

fn entry<'a>(canvas: &Canvas<'_>, p: &Punishment, lift: bool) -> Icon<'a> {
    let viewer = Some(canvas.viewer);
    let core = canvas.core;
    let kind = core.word(viewer, &format!("kind.{}", p.kind.word()));
    let id = p.id.to_string();
    let mut icon = Icon::new(
        item(p.kind),
        canvas.markup("menu.entry", &[("id", &id), ("kind", &kind)]),
    );
    let date = time::date(p.at);
    let moderator = core.moderator(viewer, p.by.id, &p.by.name);
    let reason = core.reason_or_none(viewer, &p.reason);
    let length = core.length(viewer, p);
    let state = core.state(viewer, p);
    icon.lore.push(canvas.markup(
        "menu.entry.by",
        &[("date", &date), ("moderator", &moderator)],
    ));
    if !matches!(p.kind, Kind::Kick) {
        icon.lore
            .push(canvas.markup("menu.summary.length", &[("length", &length)]));
    }
    icon.lore
        .push(canvas.markup("menu.summary.reason", &[("reason", &reason)]));
    icon.lore
        .push(canvas.markup("menu.entry.state", &[("state", &state)]));
    if lift {
        icon.lore.push(canvas.markup("menu.entry.lift", &[]));
    }
    icon
}

pub fn draw(canvas: &mut Canvas<'_>, target: &Target, page: usize) -> Result<String> {
    let back = Button::Go(Screen::Player(target.clone()));
    canvas.button(45, "minecraft:arrow", "menu.back", back)?;
    let title = canvas.markup("menu.history", &[("player", &target.name)]);
    if !actions::may(Some(canvas.viewer), "history") {
        return Ok(title);
    }
    let all: Vec<Punishment> = canvas.core.book().history(target.uuid.to_u128()).to_vec();
    let pages = all.len().div_ceil(PAGE).max(1);
    let page = page.min(pages - 1);
    let at = now();
    let shown = all.iter().rev().skip(page * PAGE).take(PAGE);
    for (slot, p) in (0..).zip(shown) {
        let right = format!("un{}", actions::node(p.kind));
        let lift = p.is_active(at) && actions::may(Some(canvas.viewer), &right);
        let icon = entry(canvas, p, lift);
        // Lifting a ban, mute or timeout ends all of that kind; a warning only itself.
        let id = (p.kind == Kind::Warning).then_some(p.id);
        let from = Screen::History {
            target: target.clone(),
            page,
        };
        let button = lift.then(|| super::lift::ask(target, p.kind, id, from));
        canvas.put(slot, &icon, button)?;
    }
    let go = |page| {
        Button::Go(Screen::History {
            target: target.clone(),
            page,
        })
    };
    // The back button keeps its slot; the pages turn in the middle.
    if page > 0 {
        canvas.button(48, "minecraft:arrow", "menu.previous", go(page - 1))?;
    }
    if page + 1 < pages {
        canvas.button(50, "minecraft:arrow", "menu.next", go(page + 1))?;
    }
    canvas.button(53, "minecraft:barrier", "menu.close", Button::Close)?;
    Ok(title)
}
