//! The moderation page in Soul2Web: what `/punish` does, in the browser, and the settings.
//! Without Soul2Web nobody calls any of this. The handlers run on Soul2Web's threads, never on
//! the game's, and go through the same `actions` as the commands and the menu.

mod act;
mod check;
mod form;
mod lists;
pub mod lookup;
mod person;
mod settings;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use soul2web_api::prelude::*;
use soulshale_plugin::{Concurrent, Ctx, Load, OfflinePlayer, Result, Uuid};

use crate::SoulBans;
use crate::actions;
use crate::logic::lookups::Lookups;
use crate::logic::web::{Denied, gate, is_json};

/// The right of `/punish`: who has it may open the page.
const RIGHT: &str = "soulbans.menu";

/// What the page keeps between requests. Its locks are never held across a call into the
/// server.
#[derive(Default)]
pub struct State {
    /// The names of accounts looked up, which the server does not know otherwise.
    found: Mutex<HashMap<u128, String>>,
    /// The questions to the account service, shared with the threads that ask.
    lookups: Arc<Mutex<Lookups>>,
    /// Held while `config.toml` is read, changed and written.
    editing: Mutex<()>,
}

impl State {
    /// The count of name lookups, for one that runs on a thread of its own.
    pub fn lookups(&self) -> Arc<Mutex<Lookups>> {
        Arc::clone(&self.lookups)
    }
}

/// Who asks.
#[derive(Clone, Copy)]
pub struct Visitor {
    /// None: the console.
    pub who: Option<Uuid>,
    /// The language of the page.
    pub locale: &'static str,
}

/// The language of a page, as `lang/` names it.
fn locale_of(request: &Request) -> &'static str {
    match request.query("lang").as_deref() {
        Some("de") => "de_de",
        _ => "en_us",
    }
}

/// The user of a request who may see the page, checked anew every time.
fn visitor(user: Option<&User>, locale: &'static str) -> std::result::Result<Visitor, Denied> {
    let user = user.ok_or(Denied::Rights)?;
    let uuid = user.uuid;
    let in_game = uuid.is_some_and(|uuid| matches!(OfflinePlayer::of(uuid).online(), Ok(Some(_))));
    let id = uuid.map(Uuid::to_u128);
    let who = gate(id, in_game, || actions::may(uuid, "menu"))?;
    Ok(Visitor {
        who: who.map(Uuid::from_u128),
        locale,
    })
}

/// A JSON answer that no cache keeps.
fn answer(status: u16, body: &Value) -> Response {
    Response::json(body.to_string())
        .status(status)
        .header("cache-control", "no-store")
}

/// A request that cannot be met: the page says why in its own words.
fn refused(status: u16, code: &str) -> Response {
    answer(status, &json!({ "code": code }))
}

fn route(this: &SoulBans, _: &Ctx<'_>, request: &Request) -> Result<Response> {
    let visitor = match visitor(request.user(), locale_of(request)) {
        Ok(visitor) => visitor,
        Err(Denied::Away) => return Ok(refused(403, "away")),
        Err(Denied::Rights) => return Ok(refused(403, "rights")),
    };
    Ok(match (request.method(), request.path()) {
        ("GET", "/api/list") => lists::list(this, visitor, request)?,
        ("GET", "/api/find") => lists::find(this, visitor, request),
        ("GET", "/api/player") => person::detail(this, visitor, request),
        ("POST", "/api/punish" | "/api/lift") if !is_json(request.header("content-type")) => {
            refused(415, "request")
        }
        ("POST", "/api/punish") => act::punish(this, visitor, request),
        ("POST", "/api/lift") => act::lift(this, visitor, request),
        _ => Response::not_found(),
    })
}

pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    load.web("soulbans", "SoulBans")
        .description(
            Label::from("Punish players, read histories, lift punishments")
                .de("Spieler bestrafen, Verläufe lesen, Strafen aufheben"),
        )
        .permission(RIGHT)
        .settings(settings::show, settings::save)
        .file("index.html", include_bytes!("../../web/index.html"))
        .file("app.css", include_bytes!("../../web/app.css"))
        .file("texts.js", include_bytes!("../../web/texts.js"))
        .file("app.js", include_bytes!("../../web/app.js"))
        .http(route)
        .max_body(4096)
        // `/soulbans editor`.
        .needs_soul2web("0.2.0")
        .register()
}
