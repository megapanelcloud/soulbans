//! One player: who it is, what can be done and what is recorded.

use serde_json::{Value, json};
use soul2web_api::{Request, Response};
use soulshale_plugin::{OfflinePlayer, Player, Uuid};

use super::lists::{fields, standing};
use super::settings::may_change;
use super::{Visitor, answer, refused};
use crate::SoulBans;
use crate::actions::view::{self, Locked, PUNISHMENTS};
use crate::actions::{self, Target};
use crate::core::{lock, now};
use crate::logic::book::{Kind, Punishment, uuid_text};
use crate::logic::duration::Length;
use crate::logic::web::{page, shown_online};

/// The player of a UUID, with a name the server knows it by. Never a name a browser sent.
pub fn target(this: &SoulBans, uuid: &str) -> Option<Target> {
    let id = uuid_text::parse(uuid)?;
    let uuid = Uuid::from_u128(id);
    let name = Player::new(uuid)
        .name()
        .ok()
        .or_else(|| this.core.book().name(id).map(str::to_owned))
        .or_else(|| OfflinePlayer::of(uuid).name().ok().flatten())
        .or_else(|| lock(&this.web.found).get(&id).cloned())?;
    Some(Target { uuid, name })
}

/// Whether the reader may see the player as online.
pub fn online(visitor: Visitor, player: Uuid) -> bool {
    let id = player.to_u128();
    let hidden = view::hidden_from(visitor.who);
    shown_online(id, actions::is_online(player), &hidden)
}

/// The punishments the reader has the right for, each with its durations and why it is locked.
fn offers(this: &SoulBans, visitor: Visitor, who: &Target, online: bool) -> Vec<Value> {
    let core = &this.core;
    let locale = Some(visitor.locale);
    let settings = core.settings();
    PUNISHMENTS
        .into_iter()
        .filter(|&kind| actions::may(visitor.who, actions::node(kind)))
        .map(|kind| {
            let locked = view::locked(core, visitor.who, who, kind, online).map(|why| match why {
                Locked::Own => "self",
                Locked::Offline => "offline",
                Locked::Already => "already",
            });
            let timed = !matches!(kind, Kind::Kick | Kind::Warning);
            let durations: Vec<Value> = if timed {
                actions::offered(&settings, visitor.who, kind)
                    .into_iter()
                    .map(|length| match length {
                        Length::For(s) => json!({ "value": s, "label": core.span_in(locale, s) }),
                        Length::Permanent => json!({
                            "value": 0,
                            "label": core.word_in(locale, "length.permanent"),
                        }),
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let limit = view::limit(core, visitor.who, kind)
                .filter(|_| timed)
                .map(|limit| {
                    json!({
                        "label": core.span_in(locale, limit.seconds),
                        "anyone": limit.for_anyone,
                    })
                });
            json!({
                "kind": kind.word(),
                "label": core.word_in(locale, &format!("kind.{}", kind.word())),
                "locked": locked,
                "durations": durations,
                "limit": limit,
            })
        })
        .collect()
}

fn entry(this: &SoulBans, visitor: Visitor, p: &Punishment) -> Value {
    let core = &this.core;
    let locale = Some(visitor.locale);
    let length = (p.kind != Kind::Kick).then(|| core.length_in(locale, p));
    json!({
        "id": p.id,
        "kind": p.kind.word(),
        "label": core.word_in(locale, &format!("kind.{}", p.kind.word())),
        "at": p.at,
        "length": length,
        "reason": core.reason_or_none_in(locale, &p.reason),
        "moderator": core.moderator_in(locale, p.by.id, &p.by.name),
        "state": core.state_in(locale, p),
        "active": p.is_active(now()),
        "lift": view::liftable(visitor.who, p),
    })
}

/// A page of the history, the latest first; none without the right to read it.
fn history(this: &SoulBans, visitor: Visitor, who: &Target, number: usize) -> Value {
    if !actions::may(visitor.who, "history") {
        return Value::Null;
    }
    let mut all: Vec<Punishment> = this.core.book().history(who.uuid.to_u128()).to_vec();
    all.reverse();
    let (entries, number, pages) = page(&all, number);
    let entries: Vec<Value> = entries.iter().map(|p| entry(this, visitor, p)).collect();
    json!({
        "total": all.len(),
        "page": number,
        "pages": pages,
        "entries": entries,
    })
}

/// `GET api/player?uuid=&page=1`
pub fn detail(this: &SoulBans, visitor: Visitor, request: &Request) -> Response {
    let Some(who) = target(this, &request.query("uuid").unwrap_or_default()) else {
        return refused(404, "unknown");
    };
    let core = &this.core;
    let online = online(visitor, who.uuid);
    let lifts: Vec<Value> = view::lifts(core, visitor.who, &who)
        .into_iter()
        .map(|kind| {
            let word = core.word_in(Some(visitor.locale), &format!("kind.{}", kind.word()));
            json!({ "kind": kind.word(), "label": word })
        })
        .collect();
    let number = request.query("page").and_then(|p| p.parse().ok());
    let mut body = standing(core, visitor, who.uuid);
    body.extend(fields([
        ("settings", json!(may_change(visitor))),
        ("uuid", json!(uuid_text::format(who.uuid.to_u128()))),
        ("name", json!(who.name)),
        ("online", json!(online)),
        ("actions", json!(offers(this, visitor, &who, online))),
        ("reasons", json!(core.settings().reasons)),
        ("lifts", json!(lifts)),
        ("history", history(this, visitor, &who, number.unwrap_or(1))),
    ]));
    answer(200, &Value::Object(body))
}
