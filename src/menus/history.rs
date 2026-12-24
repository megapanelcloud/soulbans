//! A player's history, the latest first.

use soulshale_plugin::Result;

use super::Screen;
use super::draw::{Canvas, INFO, Icon, LIST, SUBJECT};
use crate::actions::{self, Target};
use crate::core::now;
use crate::logic::book::{Kind, Punishment};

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
    let date = core.date(viewer, p.at);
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
    icon.glint = p.kind != Kind::Kick && p.is_active(now());
    if lift {
        icon.hint(canvas.markup("menu.entry.lift", &[]));
    }
    icon
}

/// What a list without entries says.
fn clean(canvas: &mut Canvas<'_>) -> Result<()> {
    let name = canvas.markup("menu.history.empty", &[]);
    let mut icon = Icon::new("minecraft:paper", name);
    icon.lore
        .push(canvas.markup("menu.history.empty.hint", &[]));
    canvas.put(SUBJECT, &icon, None)
}

pub fn draw(canvas: &mut Canvas<'_>, target: &Target, page: usize) -> Result<String> {
    canvas.back(Screen::Player(target.clone()))?;
    let title = canvas.markup("menu.history", &[("player", &target.name)]);
    if !actions::may(Some(canvas.viewer), "history") {
        return Ok(title);
    }
    let all: Vec<Punishment> = canvas.core.book().history(target.uuid.to_u128()).to_vec();
    if all.is_empty() {
        clean(canvas)?;
    }
    let pages = all.len().div_ceil(LIST).max(1);
    let page = page.min(pages - 1);
    let at = now();
    let shown = all.iter().rev().skip(page * LIST).take(LIST);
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
    canvas.turns(page, pages, |page| Screen::History {
        target: target.clone(),
        page,
    })?;
    let counter = canvas.counter(page, pages, all.len());
    canvas.put(INFO, &counter, None)?;
    Ok(title)
}
