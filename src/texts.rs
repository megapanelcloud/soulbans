//! The messages of `lang/`, per language, with the shipped ones behind them.

use std::collections::HashMap;

use crate::logic::outdated::{self, Earlier, Table};

/// The shipped languages.
pub const SHIPPED: [(&str, &str); 2] = [
    ("en_us", include_str!("../lang/en_us.json")),
    ("de_de", include_str!("../lang/de_de.json")),
];

/// What earlier releases shipped where this one says something else.
const EARLIER: [(&str, &str); 2] = [
    ("en_us", include_str!("../lang/earlier/en_us.json")),
    ("de_de", include_str!("../lang/earlier/de_de.json")),
];

#[derive(Debug, Default)]
pub struct Texts {
    tables: HashMap<String, Table>,
    /// The language of the settings.
    language: String,
}

fn parse(text: &str) -> Result<Table, String> {
    serde_json::from_str(text).map_err(|e| e.to_string())
}

fn earlier(language: &str) -> Earlier {
    let file = EARLIER.iter().find(|(name, _)| *name == language);
    file.and_then(|(_, text)| serde_json::from_str(text).ok())
        .unwrap_or_default()
}

/// The shipped text of a language file that only holds what some release shipped and is to be
/// brought up to date.
pub fn update(language: &str, content: &str) -> Option<&'static str> {
    let (_, shipped) = SHIPPED.iter().find(|(name, _)| *name == language)?;
    let (file, current) = (parse(content).ok()?, parse(shipped).ok()?);
    outdated::untouched(&file, &current, &earlier(language)).then_some(*shipped)
}

impl Texts {
    /// The shipped texts overlaid with the files of the server (language, content). Returns
    /// what is wrong with a file.
    pub fn new(language: &str, files: &[(String, String)]) -> (Texts, Vec<String>) {
        let mut tables: HashMap<String, Table> = SHIPPED
            .iter()
            .map(|(name, text)| ((*name).to_owned(), parse(text).unwrap_or_default()))
            .collect();
        let mut problems = Vec::new();
        for (name, text) in files {
            match parse(text) {
                Ok(table) => {
                    let language = name.to_lowercase();
                    let old = earlier(&language);
                    let own = table
                        .into_iter()
                        .filter(|(key, text)| !outdated::is_earlier(&old, key, text));
                    tables.entry(language).or_default().extend(own);
                }
                Err(e) => problems.push(format!("lang/{name}.json is not used: {e}")),
            }
        }
        if !tables.contains_key(language) {
            problems.push(format!("language \"{language}\" has no file in lang/"));
        }
        let language = language.to_owned();
        (Texts { tables, language }, problems)
    }

    /// The languages there are, in order.
    pub fn languages(&self) -> Vec<String> {
        let mut names: Vec<String> = self.tables.keys().cloned().collect();
        names.sort();
        names
    }

    /// The pattern of a key for a client language: that language, another of the same family
    /// (`de_at` reads `de_de`), the configured one, English.
    pub fn get<'a>(&'a self, locale: Option<&str>, key: &'a str) -> &'a str {
        let locale = locale.map(str::to_lowercase);
        let family = locale.as_deref().and_then(|l| {
            let prefix = l.split('_').next()?;
            let mut names: Vec<&String> = self
                .tables
                .keys()
                .filter(|n| n.split('_').next() == Some(prefix))
                .collect();
            names.sort();
            // `de_de` before `de_at`: the language's own country speaks for it.
            let own = format!("{prefix}_{prefix}");
            (names.iter().find(|n| ***n == own).or(names.first())).map(|n| n.as_str())
        });
        [
            locale.as_deref(),
            family,
            Some(&self.language),
            Some("en_us"),
        ]
        .into_iter()
        .flatten()
        .find_map(|name| self.tables.get(name)?.get(key))
        .map_or(key, String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_languages_have_the_same_keys() {
        let tables: Vec<Table> = SHIPPED.iter().map(|(_, t)| parse(t).unwrap()).collect();
        let mut first: Vec<&String> = tables[0].keys().collect();
        first.sort();
        for table in &tables[1..] {
            let mut keys: Vec<&String> = table.keys().collect();
            keys.sort();
            assert_eq!(first, keys);
        }
    }

    #[test]
    fn texts_of_an_earlier_release_give_way_to_the_current_ones() {
        for (language, text) in EARLIER {
            let old: HashMap<String, Vec<String>> = serde_json::from_str(text).unwrap();
            let now = parse(SHIPPED.iter().find(|s| s.0 == language).unwrap().1).unwrap();
            for (key, texts) in &old {
                assert!(!texts.contains(&now[key]), "{language} {key}");
            }
        }
        let old = r#"{"menu.players":"Punish: pick a player","menu.back":"<gray>Back</gray>"}"#;
        assert!(update("en_us", old).is_some());
        assert!(update("en_us", r#"{"menu.back":"Return"}"#).is_none());
        let files = vec![("en_us".to_owned(), old.to_owned())];
        let (texts, _) = Texts::new("en_us", &files);
        assert_eq!(texts.get(None, "menu.back"), "<white>Back</white>");
    }

    #[test]
    fn a_player_reads_its_language_or_the_configured_one() {
        let (texts, problems) = Texts::new("en_us", &[]);
        assert!(problems.is_empty());
        assert_eq!(texts.get(Some("de_at"), "kind.ban"), "Bann");
        assert_eq!(texts.get(Some("DE_DE"), "kind.ban"), "Bann");
        assert_eq!(texts.get(Some("fr_fr"), "kind.ban"), "Ban");
        assert_eq!(texts.get(None, "no.such.key"), "no.such.key");
    }

    #[test]
    fn a_server_file_changes_single_texts() {
        let files = vec![
            ("de_de".to_owned(), r#"{"kind.ban":"Sperre"}"#.to_owned()),
            ("fr_fr".to_owned(), "{".to_owned()),
        ];
        let (texts, problems) = Texts::new("de_de", &files);
        assert_eq!(texts.get(None, "kind.ban"), "Sperre");
        assert_eq!(texts.get(None, "kind.kick"), "Kick");
        assert_eq!(problems.len(), 1);
    }
}
