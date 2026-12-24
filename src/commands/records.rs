//! `/history`, `/banlist` and `/punish`.

use std::sync::Arc;

use soulshale_plugin::{
    ArgType, Command, Concurrent, Ctx, Invocation, Load, Owner, Result, Uuid, scheduler,
};

use super::{Node, player_argument, sender, trusted, with_target};
use crate::SoulBans;
use crate::actions::Target;
use crate::core::{Core, now};
use crate::logic::book::{Kind, Punishment};
use crate::logic::template;
use crate::menus::{self, Filter, Screen};
use crate::messages;

/// Lines of one page in chat.
const LINES: usize = 8;

fn page_argument() -> Node {
    let pages = ArgType::Integer {
        min: Some(1),
        max: None,
    };
    Node::argument("page", pages)
}

fn page_of(inv: &Invocation<'_>) -> usize {
    inv.int("page")
        .and_then(|p| usize::try_from(p).ok())
        .unwrap_or(1)
}

/// Sends a title and one page of lines, the latest first.
fn list(
    core: &Core,
    reader: Option<Uuid>,
    entries: &[Punishment],
    page: usize,
    (title, line): (&str, &str),
    player: &str,
) {
    let pages = entries.len().div_ceil(LINES).max(1);
    let page = page.clamp(1, pages);
    let numbers = [
        page.to_string(),
        pages.to_string(),
        entries.len().to_string(),
    ];
    let [number, total, count] = &numbers;
    let values = [
        ("player", player),
        ("page", number),
        ("pages", total),
        ("count", count),
    ];
    core.say(reader, title, &values);
    for p in entries.iter().skip((page - 1) * LINES).take(LINES) {
        // A kick is over as it happens: it has no length and no state.
        match p.kind {
            Kind::Kick if line == "history.line" => send_line(core, reader, p, "history.line.kick"),
            _ => send_line(core, reader, p, line),
        }
    }
    if reader.is_some() && pages > 1 {
        turn(core, reader, page, pages, player);
    }
}

/// The clickable way to the pages before and after; without a player it is the ban list.
fn turn(core: &Core, reader: Option<Uuid>, page: usize, pages: usize, player: &str) {
    let command = |to: usize| match player {
        "" => format!("/soulbans banlist {to}"),
        name => format!("/history {name} {to}"),
    };
    let link = |key, to| {
        let words = core.markup(reader, key, &[]);
        template::click("run_command", &command(to), &words)
    };
    let previous = (page > 1).then(|| link("chat.previous", page - 1));
    let next = (page < pages).then(|| link("chat.next", page + 1));
    let links: Vec<String> = previous.into_iter().chain(next).collect();
    messages::send(reader, &links.join("   "));
}

fn send_line(core: &Core, reader: Option<Uuid>, p: &Punishment, key: &str) {
    let id = p.id.to_string();
    let kind = core.word(reader, &format!("kind.{}", p.kind.word()));
    let date = core.date(reader, p.at);
    let moderator = core.moderator(reader, p.by.id, &p.by.name);
    let length = core.length(reader, p);
    let reason = core.reason_or_none(reader, &p.reason);
    let state = core.state(reader, p);
    let values = [
        ("id", id.as_str()),
        ("kind", &kind),
        ("date", &date),
        ("moderator", &moderator),
        ("length", &length),
        ("reason", &reason),
        ("state", &state),
        ("player", &p.name),
    ];
    messages::send(reader, &core.markup(reader, key, &values));
}

fn show_history(core: &Arc<Core>, reader: Option<Uuid>, target: &Target, page: usize) {
    let mut entries = core.book().history(target.uuid.to_u128()).to_vec();
    entries.reverse();
    if entries.is_empty() {
        core.say(reader, "history.empty", &[("player", &target.name)]);
        return;
    }
    let keys = ("history.title", "history.line");
    list(core, reader, &entries, page, keys, &target.name);
}

fn history(this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let page = page_of(inv);
    let name = inv.string("player").unwrap_or_default();
    with_target(&this.core, who, name, move |core, target| {
        show_history(core, who, &target, page);
    })
}

fn banlist(this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    if !trusted(inv) {
        return Ok(0);
    }
    let who = sender(inv);
    let bans: Vec<Punishment> = this.core.book().bans(now()).into_iter().cloned().collect();
    if bans.is_empty() {
        this.core.say(who, "banlist.empty", &[]);
        return Ok(0);
    }
    let keys = ("banlist.title", "banlist.line");
    list(&this.core, who, &bans, page_of(inv), keys, "");
    Ok(i32::try_from(bans.len()).unwrap_or(i32::MAX))
}

/// Opens the menu right after the command, where the moderator is.
fn open(core: &Arc<Core>, viewer: Uuid, screen: Screen) -> Result<()> {
    let core = Arc::clone(core);
    scheduler::run_on(Owner::of_entity(viewer), 0, move |ctx| {
        menus::show(&core, ctx, viewer, screen)
    })?;
    Ok(())
}

fn punish(this: &SoulBans, _: &Ctx<'_>, inv: &Invocation<'_>) -> Result<i32> {
    let Some(viewer) = sender(inv) else {
        this.core.say(None, "error.players-only", &[]);
        return Ok(0);
    };
    let Some(name) = inv.string("player") else {
        let screen = Screen::Players {
            filter: Filter::Online,
            page: 0,
        };
        open(&this.core, viewer, screen)?;
        return Ok(1);
    };
    with_target(&this.core, Some(viewer), name, move |core, target| {
        if let Err(e) = open(core, viewer, Screen::Player(target)) {
            soulshale_plugin::error!("the menu cannot be opened: {e}");
        }
    })
}

pub fn banlist_command() -> Node {
    Command::literal("banlist")
        .requires("soulbans.banlist")
        .executes(banlist)
        .then(page_argument().executes(banlist))
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    load.command(
        Command::literal("history")
            .requires("soulbans.history")
            .then(
                player_argument()
                    .executes(history)
                    .then(page_argument().executes(history)),
            ),
    )?;
    load.command(banlist_command())?;
    load.command(
        Command::literal("punish")
            .requires("soulbans.menu")
            .executes(punish)
            .then(player_argument().executes(punish)),
    )
}
