//! One entry of the server's `banned-players.json`.

use serde::Deserialize;

use super::book::uuid_text;
use super::time::parse_list_date;

#[derive(Deserialize)]
struct Line {
    uuid: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    expires: String,
    #[serde(default)]
    reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub uuid: u128,
    pub name: String,
    pub source: String,
    /// The end in milliseconds since 1970; none: for good.
    pub until: Option<u64>,
    pub reason: String,
}

pub fn read(json: &str) -> Option<Listed> {
    let line: Line = serde_json::from_str(json).ok()?;
    Some(Listed {
        uuid: uuid_text::parse(&line.uuid)?,
        name: line.name,
        source: line.source,
        // `forever`, or a date the server itself would not end either.
        until: parse_list_date(&line.expires),
        reason: line.reason.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_entry_of_the_ban_list() {
        let json = r#"{"uuid":"00000000-0000-0000-0000-00000000000a","name":"Steve",
            "created":"2026-12-23 10:00:00 +0000","source":"Server","expires":"forever"}"#;
        let listed = read(json).unwrap();
        assert_eq!((listed.uuid, listed.until), (10, None));
        assert_eq!(listed.reason, "");
    }

    #[test]
    fn keeps_the_end_of_a_temporary_entry() {
        let json = r#"{"uuid":"00000000-0000-0000-0000-00000000000a",
            "expires":"1970-01-01 00:00:05 +0000","reason":"x"}"#;
        assert_eq!(read(json).unwrap().until, Some(5000));
        assert_eq!(read("{}"), None);
    }
}
