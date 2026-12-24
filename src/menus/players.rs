//! The first screen: who.

use soulshale_plugin::{Player, Result, Uuid};

use super::draw::{Canvas, INFO, Icon, LIST, SUBJECT};
use super::{Button, Filter, Screen};
use crate::actions::{self, Target};
use crate::core::now;
use crate::logic::book::Kind;

/// The players a filter lists, by name.
fn listed(canvas: &Canvas<'_>, filter: Filter) -> Result<Vec<Target>> {
    let at = now();
    let mut all: Vec<Target> = match filter {
        Filter::Online => Player::online()?
            .into_iter()
            .filter_map(|p| {
                let name = p.name().ok()?;
                Some(Target {
                    uuid: p.uuid(),
                    name,
                })
            })
            .collect(),
        Filter::Banned | Filter::Silenced if !may_list(canvas.viewer, filter) => Vec::new(),
        Filter::Banned | Filter::Silenced => {
            let book = canvas.core.book();
            let kinds: &[Kind] = if filter == Filter::Banned {
                &[Kind::Ban]
            } else {
                &[Kind::Mute, Kind::Timeout]
            };
            book.players()
                .filter(|&id| kinds.iter().any(|&k| book.longest(id, k, at).is_some()))
                .map(|id| Target {
                    uuid: Uuid::from_u128(id),
                    name: book.name(id).unwrap_or_default().to_owned(),
                })
                .collect()
        }
    };
    all.sort_by_key(|t| t.name.to_lowercase());
    Ok(all)
}

/// The ban list and who is silenced are records: the menu shows them with the same rights as
/// the commands.
pub fn may_list(viewer: Uuid, filter: Filter) -> bool {
    let right = match filter {
        Filter::Online => return true,
        Filter::Banned => "banlist",
        Filter::Silenced => "history",
    };
    actions::may(Some(viewer), right)
}

/// What a moderator should know about a player at a glance.
pub fn status(canvas: &Canvas<'_>, player: Uuid) -> Vec<String> {
    let at = now();
    let (banned, silence, warnings) = {
        let book = canvas.core.book();
        let id = player.to_u128();
        (
            book.longest(id, Kind::Ban, at).map(|p| p.seconds_left(at)),
            book.silence(id, at).map(|p| p.seconds_left(at)),
            book.warnings(id, at),
        )
    };
    let history = actions::may(Some(canvas.viewer), "history");
    let banned = banned.filter(|_| history || may_list(canvas.viewer, Filter::Banned));
    let silence = silence.filter(|_| history);
    let warnings = if history { warnings } else { 0 };
    let mut lines = Vec::new();
    for (left, key) in [
        (banned, "menu.status.banned"),
        (silence, "menu.status.silenced"),
    ] {
        if let Some(left) = left {
            let mut line = canvas.markup(key, &[]);
            if let Some(seconds) = left {
                let left = canvas.core.span(Some(canvas.viewer), seconds);
                line = format!(
                    "{line} <dark_gray>({})",
                    crate::logic::template::escape(&left)
                );
            }
            lines.push(line);
        }
    }
    if warnings > 0 {
        let count = warnings.to_string();
        lines.push(canvas.markup("menu.status.warnings", &[("count", &count)]));
    }
    lines
}

pub fn head<'a>(canvas: &Canvas<'_>, who: &Target) -> Icon<'a> {
    let name = canvas.markup("menu.head", &[("player", &who.name)]);
    let mut icon = Icon::new("minecraft:player_head", name);
    icon.head = Some(who.uuid);
    icon.lore = status(canvas, who.uuid);
    icon
}

/// The tabs below the list, the shown one marked.
fn tabs(canvas: &mut Canvas<'_>, shown: Filter) -> Result<()> {
    let tabs = [
        (39, Filter::Online, "minecraft:lime_dye", "menu.online"),
        (40, Filter::Banned, "minecraft:red_dye", "menu.banned"),
        (
            41,
            Filter::Silenced,
            "minecraft:orange_dye",
            "menu.silenced",
        ),
    ];
    let viewer = canvas.viewer;
    for (slot, filter, kind, key) in tabs.into_iter().filter(|t| may_list(viewer, t.1)) {
        let mut icon = Icon::new(kind, canvas.markup(key, &[]));
        icon.glint = filter == shown;
        let hint = if icon.glint {
            "menu.tab.shown"
        } else {
            "menu.tab.click"
        };
        icon.lore.push(canvas.markup(hint, &[]));
        let to = Screen::Players { filter, page: 0 };
        canvas.put(slot, &icon, Some(Button::Go(to)))?;
    }
    Ok(())
}

pub fn draw(canvas: &mut Canvas<'_>, filter: Filter, page: usize) -> Result<String> {
    let all = listed(canvas, filter)?;
    let count = all.len();
    let pages = count.div_ceil(LIST).max(1);
    let page = page.min(pages - 1);
    let (title, empty) = match filter {
        Filter::Online => ("menu.players", "menu.empty.online"),
        Filter::Banned => ("menu.banned", "menu.empty.banned"),
        Filter::Silenced => ("menu.silenced", "menu.empty.silenced"),
    };
    if all.is_empty() {
        let icon = Icon::new("minecraft:paper", canvas.markup(empty, &[]));
        canvas.put(SUBJECT, &icon, None)?;
    }
    for (slot, who) in (0..).zip(all.into_iter().skip(page * LIST).take(LIST)) {
        let mut icon = head(canvas, &who);
        icon.hint(canvas.markup("menu.click-player", &[]));
        canvas.put(slot, &icon, Some(Button::Go(Screen::Player(who))))?;
    }
    canvas.turns(page, pages, |page| Screen::Players { filter, page })?;
    tabs(canvas, filter)?;
    let mut counter = canvas.counter(page, pages, count);
    counter.lore.push(canvas.markup("menu.offline-hint", &[]));
    canvas.put(INFO, &counter, None)?;
    Ok(canvas.markup(title, &[]))
}
