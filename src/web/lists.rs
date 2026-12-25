//! The list of players and the search for one by name.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use soul2web_api::{Request, Response};
use soulshale_plugin::{Player, Result, Uuid};

use super::{Visitor, answer, refused};
use crate::SoulBans;
use crate::actions::view::{self, Standing};
use crate::actions::{Filter, Target};
use crate::commands::{MAX_NAME, known, looked_up};
use crate::core::{Core, lock};
use crate::logic::book::uuid_text;
use crate::logic::web::{matches, page, ready, shown_online};

/// Shortest time between two questions to the account service by one user.
const LOOKUP_GAP: Duration = Duration::from_secs(3);

/// Looked up names kept; more start over.
const MAX_FOUND: usize = 500;

/// What a moderator should know at a glance, in the words of the reader.
pub fn standing(core: &Core, visitor: Visitor, player: Uuid) -> Map<String, Value> {
    let Standing {
        banned,
        silenced,
        warnings,
    } = view::standing(core, visitor.who, player);
    let left = |left: Option<u64>| match left {
        Some(seconds) => core.span_in(Some(visitor.locale), seconds),
        None => core.word_in(Some(visitor.locale), "length.permanent"),
    };
    fields([
        ("banned", json!(banned.map(left))),
        ("silenced", json!(silenced.map(left))),
        ("warnings", json!(warnings)),
    ])
}

/// The fields of an object, in the order given.
pub fn fields<const N: usize>(pairs: [(&str, Value); N]) -> Map<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
}

fn filter_of(word: Option<&str>) -> Filter {
    match word {
        Some("banned") => Filter::Banned,
        Some("silenced") => Filter::Silenced,
        _ => Filter::Online,
    }
}

/// `GET api/list?list=online&q=&page=1`
pub fn list(this: &SoulBans, visitor: Visitor, request: &Request) -> Result<Response> {
    let core = &this.core;
    let filter = filter_of(request.query("list").as_deref());
    if !view::may_list(visitor.who, filter) {
        return Ok(refused(403, "rights"));
    }
    let online: HashSet<u128> = Player::online()?
        .iter()
        .map(|p| p.uuid().to_u128())
        .collect();
    let hidden = view::hidden_from(visitor.who);
    let shown = |t: &Target| {
        let id = t.uuid.to_u128();
        shown_online(id, online.contains(&id), &hidden)
    };
    let search = request.query("q").unwrap_or_default();
    let mut all = view::listed(core, visitor.who, filter)?;
    all.retain(|t| matches(&t.name, &search) && (filter != Filter::Online || shown(t)));
    let number = request.query("page").and_then(|p| p.parse().ok());
    let (entries, number, pages) = page(&all, number.unwrap_or(1));
    let players: Vec<Value> = entries
        .iter()
        .map(|t| {
            let mut entry = standing(core, visitor, t.uuid);
            entry.extend(fields([
                ("uuid", json!(uuid_text::format(t.uuid.to_u128()))),
                ("name", json!(t.name)),
                ("online", json!(shown(t))),
            ]));
            Value::Object(entry)
        })
        .collect();
    let me = visitor.who.and_then(|who| Player::new(who).name().ok());
    Ok(answer(
        200,
        &json!({
            "me": me,
            "banned": view::may_list(visitor.who, Filter::Banned),
            "silenced": view::may_list(visitor.who, Filter::Silenced),
            "total": all.len(),
            "page": number,
            "pages": pages,
            "players": players,
        }),
    ))
}

/// Whether this user may make the server ask the account service now.
fn may_look_up(this: &SoulBans, visitor: Visitor) -> bool {
    let key = visitor.who.map_or(0, Uuid::to_u128);
    let mut looked = lock(&this.web.looked);
    let at = Instant::now();
    looked.retain(|_, last| !ready(Some(*last), at, LOOKUP_GAP));
    let free = ready(looked.get(&key).copied(), at, LOOKUP_GAP);
    if free {
        looked.insert(key, at);
    }
    free
}

/// `GET api/find?name=`: the player of a name, as `/punish <player>` finds it.
pub fn find(this: &SoulBans, visitor: Visitor, request: &Request) -> Response {
    let name: String = request
        .query("name")
        .unwrap_or_default()
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect();
    if name.is_empty() {
        return refused(400, "name");
    }
    let target = match known(&this.core, &name) {
        Some(target) => target,
        None if !may_look_up(this, visitor) => return refused(429, "wait"),
        None => match looked_up(&name) {
            Some(target) => target,
            None => return refused(404, "unknown"),
        },
    };
    let id = target.uuid.to_u128();
    let mut found = lock(&this.web.found);
    if found.len() >= MAX_FOUND {
        found.clear();
    }
    found.insert(id, target.name.clone());
    drop(found);
    answer(
        200,
        &json!({ "uuid": uuid_text::format(id), "name": target.name }),
    )
}
