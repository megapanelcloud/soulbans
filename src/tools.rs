//! Offers the functions of `logic::tools` to AI agents as `soulbans:tools`, which SoulMCP
//! reads. Without a reader nothing happens. They punish and lift the way the commands do.
//!
//! A function answers with fields, or with `refused` and `text` when nothing has changed. An
//! error means that the call itself was wrong.

mod punish;
mod records;

use std::collections::BTreeMap;

use soulshale_plugin::calls::{Call, Data};
use soulshale_plugin::{Concurrent, Ctx, Error, ErrorCode, Load, Result, data};

use crate::SoulBans;
use crate::logic::tools::{self, GUIDE, Id, Input, Kind, TOOLS, Tool};

/// The version of the agreement followed.
const VERSION: (u32, u32) = (1, 2);

/// Why a function gives no answer.
enum No {
    /// Nothing has changed; a reason and a sentence for the agent.
    Refused(&'static str, String),
    /// The call was wrong.
    Broken(Error),
}

impl From<Error> for No {
    fn from(error: Error) -> Self {
        No::Broken(error)
    }
}

type Done = std::result::Result<Data, No>;

fn wrong(field: &str, why: &str) -> Error {
    Error::new(
        ErrorCode::InvalidArgument,
        format!("the field {field} {why}"),
    )
}

/// A request, read by what the function's description says of its fields.
struct Request<'a> {
    tool: &'static Tool,
    data: &'a Data,
}

impl Request<'_> {
    fn input(&self, name: &str) -> Result<Input> {
        let found = self.tool.input.iter().find(|input| input.name == name);
        found
            .copied()
            .ok_or_else(|| wrong(name, "is not described"))
    }

    /// A text of at most its length; `None` for one that may be missing and is.
    fn optional(&self, name: &str) -> Result<Option<String>> {
        let input = self.input(name)?;
        let text: Option<String> = self.data.get(name)?;
        match (&text, input.kind) {
            (Some(text), Kind::Text(most)) if text.chars().count() > most => {
                Err(wrong(name, "is too long"))
            }
            (None, _) if input.required => Err(wrong(name, "is missing")),
            _ => Ok(text),
        }
    }

    fn text(&self, name: &str) -> Result<String> {
        Ok(self.optional(name)?.unwrap_or_default())
    }

    /// A whole number in its range; `None` when it is missing.
    fn whole(&self, name: &str) -> Result<Option<u32>> {
        let Kind::Whole(least, most) = self.input(name)?.kind else {
            return Err(wrong(name, "is no number"));
        };
        match self.data.get::<Option<u32>>(name)? {
            Some(value) if !(least..=most).contains(&value) => Err(wrong(name, "is out of range")),
            value => Ok(value),
        }
    }
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// Who calls: the plugin the server vouches for, and the agent it names.
fn caller(call: &Call<'_>) -> String {
    let by = call.data().field("_by");
    let agent = by.and_then(|by| by.get::<String>("agent").ok());
    match agent {
        Some(agent) => format!("{} (agent {})", call.caller(), tools::spoken(&agent)),
        None => call.caller().to_owned(),
    }
}

/// The fields of the request that the server log may hold, as `name=value`.
fn given(data: &Data, tool: &Tool) -> String {
    let with: Vec<String> = tool
        .input
        .iter()
        .filter(|input| tools::in_log(input.name))
        .filter_map(|input| match data.field(input.name)? {
            Data::Text(value) => Some(format!("{}={}", input.name, tools::one_line(value))),
            Data::Int(value) => Some(format!("{}={value}", input.name)),
            _ => None,
        })
        .collect();
    with.join(" ")
}

/// The line that notes a change in the server log.
fn noted(call: &Call<'_>, tool: &Tool) -> String {
    let (who, shown) = (caller(call), given(call.data(), tool));
    format!("{who} used {}: {shown}", tool.name)
}

/// `_by` can limit what a call may do: to say it beforehand only, or to one player, an area or a
/// number of blocks. No function here can keep to that, so none does anything then.
fn unheeded(request: &Data) -> Option<No> {
    let by = request.field("_by")?;
    let asks = |name| !matches!(by.field(name), None | Some(Data::Null));
    if !matches!(
        by.field("preview"),
        None | Some(Data::Null | Data::Bool(false))
    ) {
        return Some(No::Refused("no-preview", "There is no preview.".to_owned()));
    }
    ["player", "area", "blocks"].into_iter().any(asks).then(|| {
        let why = "This function cannot keep to _by.player, _by.area or _by.blocks.";
        No::Refused("not-heeded", why.to_owned())
    })
}

/// What goes back to the caller.
fn reply(done: Done) -> Result<Data> {
    match done {
        Ok(answer) => Ok(answer),
        Err(No::Refused(reason, text)) => Ok(data!({ "refused": reason, "text": text })),
        Err(No::Broken(error)) => Err(error),
    }
}

/// The JSON Schema of one input.
fn schema(input: Input) -> Data {
    let text = input.text;
    match input.kind {
        Kind::Text(most) => data!({
            "type": "string", "maxLength": count(most), "description": text,
        }),
        Kind::Whole(least, most) => data!({
            "type": "integer", "minimum": least, "maximum": most, "description": text,
        }),
    }
}

/// A function as `describe` lists it.
fn listed(tool: &Tool) -> Data {
    let properties: BTreeMap<String, Data> = tool
        .input
        .iter()
        .map(|input| (input.name.to_owned(), schema(*input)))
        .collect();
    let required: Vec<&str> = tool
        .input
        .iter()
        .filter(|input| input.required)
        .map(|input| input.name)
        .collect();
    data!({
        "name": tool.name,
        "text": tool.text,
        "class": tool.class.word(),
        "private": tool.private,
        "foreign": tool.foreign,
        "input": data!({
            "type": "object",
            "properties": Data::Fields(properties),
            "required": required,
            "additionalProperties": false,
        }),
    })
}

fn describe() -> Data {
    let listed: Vec<Data> = TOOLS.iter().map(listed).collect();
    data!({ "guide": GUIDE, "tools": listed })
}

/// Offers the interface; the server withdraws it when the plugin stops or is reloaded.
pub fn register(load: &mut Load<SoulBans, Concurrent>) -> Result<()> {
    let mut offer = load.offer("soulbans:tools", VERSION);
    for tool in TOOLS {
        // None is open: a plugin in a sandbox needs the owner's approval for all of them.
        offer = match tool.id {
            // A name the server never saw is asked of the account service first.
            Id::Punish(kind) => offer.restricted_later(tool.name, move |this, _, call, answer| {
                punish::punish(this, tool, kind, call, answer)
            }),
            Id::Lift(kind) => offer
                .restricted(tool.name, move |this: &SoulBans, _: &Ctx<'_>, call| {
                    punish::lift(this, tool, kind, call)
                }),
            id => offer.restricted(tool.name, move |this: &SoulBans, _: &Ctx<'_>, call| {
                let data = call.data();
                let request = Request { tool, data };
                reply(match unheeded(data) {
                    Some(no) => Err(no),
                    None => records::read(&this.core, id, &request),
                })
            }),
        };
    }
    offer
        .open("describe", |_: &SoulBans, _, _| Ok(describe()))
        .register()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> &'static Tool {
        TOOLS.iter().find(|tool| tool.name == name).unwrap()
    }

    #[test]
    fn requests_are_read_as_described() {
        let data = data!({ "player": "a".repeat(49), "reason": "x", "from": 1, "limit": 101 });
        let request = Request {
            tool: tool("ban"),
            data: &data,
        };
        assert!(request.text("player").is_err());
        assert_eq!(request.optional("duration"), Ok(None));
        assert_eq!(request.text("reason"), Ok("x".to_owned()));
        let request = Request {
            tool: tool("history"),
            data: &data,
        };
        assert_eq!(request.whole("from"), Ok(Some(1)));
        assert!(request.whole("limit").is_err());
        let empty = data!({});
        let request = Request {
            tool: tool("timeout"),
            data: &empty,
        };
        assert!(request.text("duration").is_err());
    }

    #[test]
    fn a_reason_never_reaches_the_log_and_a_name_stays_on_its_line() {
        let data = data!({ "player": "Ann\nx", "duration": "7d", "reason": "private words" });
        assert_eq!(given(&data, tool("ban")), "player=Ann x duration=7d");
    }

    #[test]
    fn what_no_function_can_keep_to_is_refused() {
        let refused = |by: Data| {
            let request = data!({ "player": "Ann", "_by": by });
            match unheeded(&request) {
                Some(No::Refused(reason, _)) => Some(reason),
                _ => None,
            }
        };
        assert_eq!(refused(data!({ "agent": "a", "confirmed": true })), None);
        assert_eq!(refused(data!({ "preview": true })), Some("no-preview"));
        assert_eq!(refused(data!({ "preview": "yes" })), Some("no-preview"));
        assert_eq!(refused(data!({ "player": "Ann" })), Some("not-heeded"));
        assert_eq!(refused(data!({ "blocks": 5 })), Some("not-heeded"));
    }

    #[test]
    fn the_description_lists_every_function_with_its_schema() {
        let described = describe();
        let listed: Vec<Data> = described.get("tools").unwrap();
        assert_eq!(listed.len(), TOOLS.len());
        let timeout = listed
            .iter()
            .find(|tool| tool.get::<String>("name").unwrap() == "timeout")
            .unwrap();
        assert_eq!(timeout.get::<String>("class").unwrap(), "danger");
        let input: Data = timeout.get("input").unwrap();
        let required: Vec<String> = input.get("required").unwrap();
        assert_eq!(required, ["player", "duration"]);
        // The reader takes at most 64 kB.
        assert!(described.encode().unwrap().len() < 64 * 1024);
    }
}
