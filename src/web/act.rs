//! Punishing and lifting from the page: the same actions as the menu, with its choices.

use serde::Deserialize;
use serde_json::json;
use soul2web_api::{Request, Response};

use super::person::{online, target};
use super::{Visitor, answer, refused};
use crate::SoulBans;
use crate::actions::{self, Refusal, Target};
use crate::logic::book::Kind;
use crate::logic::web::{chosen_length, chosen_reason, kind};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Punish {
    uuid: String,
    kind: String,
    /// Seconds, 0 for permanent; none for a kick or a warning.
    length: Option<u64>,
    #[serde(default)]
    reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lift {
    uuid: String,
    kind: String,
    /// The warning to take back.
    id: Option<u64>,
}

/// Why nothing was done, as the moderator would read it in the game.
fn no(this: &SoulBans, visitor: Visitor, why: Refusal, who: &Target) -> Response {
    let error = this.core.refusal_in(visitor.locale, why, &who.name);
    answer(200, &json!({ "ok": false, "error": error }))
}

fn yes() -> Response {
    answer(200, &json!({ "ok": true }))
}

/// `POST api/punish`
pub fn punish(this: &SoulBans, visitor: Visitor, request: &Request) -> Response {
    let Ok(asked) = serde_json::from_slice::<Punish>(request.body()) else {
        return refused(400, "request");
    };
    let (Some(who), Some(kind)) = (target(this, &asked.uuid), kind(&asked.kind)) else {
        return refused(404, "unknown");
    };
    let settings = this.core.settings();
    let offered = actions::offered(&settings, visitor.who, kind);
    // The page offers what the menu offers. It may be older than the settings.
    let (Ok(length), Some(reason)) = (
        chosen_length(kind, asked.length, &offered),
        chosen_reason(&asked.reason, &settings.reasons),
    ) else {
        return refused(409, "choice");
    };
    // One the moderator cannot see is away for them; a kick would give it away.
    if kind == Kind::Kick && !online(visitor, who.uuid) {
        return no(this, visitor, Refusal::Offline, &who);
    }
    let by = actions::actor(visitor.who);
    let request = actions::Request {
        target: who.clone(),
        kind,
        length,
        reason: actions::clean_reason(reason),
        agent: false,
    };
    match actions::punish(&this.core, &by, &request) {
        Ok(_) => yes(),
        Err(why) => no(this, visitor, why, &who),
    }
}

/// `POST api/lift`
pub fn lift(this: &SoulBans, visitor: Visitor, request: &Request) -> Response {
    let Ok(asked) = serde_json::from_slice::<Lift>(request.body()) else {
        return refused(400, "request");
    };
    let (Some(who), Some(kind)) = (target(this, &asked.uuid), kind(&asked.kind)) else {
        return refused(404, "unknown");
    };
    // Of a ban, chat ban or timeout all end; only a single warning is named.
    let id = asked.id.filter(|_| kind == Kind::Warning);
    let by = actions::actor(visitor.who);
    match actions::lift(&this.core, &by, &who, kind, id) {
        Ok(_) => yes(),
        Err(why) => no(this, visitor, why, &who),
    }
}
