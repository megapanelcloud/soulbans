//! Changing single settings in the text of `config.toml`. Comments and whatever else the file
//! holds stay as they are.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use super::duration::{self, Length};
use super::rules::Escalation;

/// The most choices a row of the menu shows.
pub const MAX_CHOICES: usize = 21;

/// The most reasons the menu shows, next to "no reason".
const MAX_REASONS: usize = 20;

/// The longest reason, in characters.
const MAX_REASON: usize = 200;

/// A new value of one setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    Toggle(bool),
    Text(String),
    List(Vec<String>),
}

/// Why a value is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wrong {
    Duration,
    /// A timeout longer than `timeout-max`.
    Timeout,
    /// A command with a space in it.
    Command,
    /// A line that is no warning step: the line.
    Step(String),
    /// A step whose timeout is longer than `timeout-max`: the line.
    LongStep(String),
    TooMany(usize),
    Reason,
}

/// A warning step as the file writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepText {
    pub warnings: usize,
    pub action: Escalation,
    pub duration: String,
}

const ACTIONS: [(Escalation, &str); 4] = [
    (Escalation::Kick, "kick"),
    (Escalation::Timeout, "timeout"),
    (Escalation::Mute, "mute"),
    (Escalation::Ban, "ban"),
];

pub fn action_word(action: Escalation) -> &'static str {
    ACTIONS
        .iter()
        .find(|(a, _)| *a == action)
        .map_or("kick", |(_, w)| w)
}

/// `3 timeout 1h`, as the form writes a step.
pub fn step_line(step: &StepText) -> String {
    let line = format!("{} {}", step.warnings, action_word(step.action));
    match step.action {
        Escalation::Kick => line,
        _ => format!("{line} {}", step.duration),
    }
}

/// Reads a step line; a timeout may not last longer than `timeout_max` seconds.
pub fn read_step(line: &str, timeout_max: u64) -> Option<StepText> {
    let mut words = line.split_whitespace();
    let warnings = words.next()?.parse().ok().filter(|&n| n > 0)?;
    let word = words.next()?.to_lowercase();
    let action = ACTIONS.iter().find(|(_, w)| *w == word)?.0;
    let duration = words.next().unwrap_or_default().to_lowercase();
    if words.next().is_some() {
        return None;
    }
    let fits = match action {
        Escalation::Kick => duration.is_empty(),
        Escalation::Timeout => duration::parse_seconds(&duration).is_some_and(|s| s <= timeout_max),
        Escalation::Mute | Escalation::Ban => duration::parse(&duration).is_some(),
    };
    fits.then_some(StepText {
        warnings,
        action,
        duration,
    })
}

/// The words of a muted command: without `/` and without spaces.
pub fn command_word(line: &str) -> Option<String> {
    let word = line.trim().trim_start_matches('/');
    (!word.is_empty() && !word.contains(char::is_whitespace)).then(|| word.to_owned())
}

/// The durations of a menu row. `permanent` is allowed for bans and chat bans, `max` limits
/// timeouts.
pub fn check_choices(lines: &[String], permanent: bool, max: Option<u64>) -> Result<(), Wrong> {
    if lines.len() > MAX_CHOICES {
        return Err(Wrong::TooMany(MAX_CHOICES));
    }
    for line in lines {
        match duration::parse(line) {
            Some(Length::Permanent) if permanent => {}
            Some(Length::For(seconds)) if max.is_none_or(|max| seconds <= max) => {}
            Some(Length::For(_)) => return Err(Wrong::Timeout),
            _ => return Err(Wrong::Duration),
        }
    }
    Ok(())
}

pub fn check_reasons(lines: &[String]) -> Result<(), Wrong> {
    if lines.len() > MAX_REASONS {
        return Err(Wrong::TooMany(MAX_REASONS));
    }
    let fine = |r: &String| {
        !r.trim().is_empty()
            && r.chars().count() <= MAX_REASON
            && !r.chars().any(|c| c.is_control() || c == '§')
    };
    lines.iter().all(fine).then_some(()).ok_or(Wrong::Reason)
}

/// The file with a value of `key` (`menu.bans` is `bans` of `[menu]`) set.
pub fn set(text: &str, key: &str, setting: &Setting) -> Result<String, String> {
    let mut doc = read(text)?;
    let new = match setting {
        Setting::Toggle(on) => value(*on),
        Setting::Text(text) => value(text),
        Setting::List(lines) => value(toml_edit::Array::from_iter(lines.iter())),
    };
    match key.split_once('.') {
        Some((table, key)) => {
            let table = doc
                .entry(table)
                .or_insert_with(|| Item::Table(Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| format!("{table} is not a table"))?;
            put(table.entry(key).or_insert(Item::None), new);
        }
        None => put(doc.entry(key).or_insert(Item::None), new),
    }
    Ok(doc.to_string())
}

/// Puts a value in place of another one and keeps the comments around it.
fn put(at: &mut Item, mut new: Item) {
    if let (Some(old), Some(new)) = (at.as_value(), new.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    *at = new;
}

fn read(text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())
}

/// The file with these warning steps. The comments above the blocks stay.
pub fn set_steps(text: &str, steps: &[StepText]) -> Result<String, String> {
    let mut doc = read(text)?;
    let old: Vec<Table> = match doc.get("escalation") {
        Some(Item::ArrayOfTables(tables)) => tables.iter().cloned().collect(),
        _ => Vec::new(),
    };
    let comment = old
        .first()
        .and_then(|t| t.decor().prefix())
        .and_then(|p| p.as_str())
        .map(str::to_owned);
    let mut tables = ArrayOfTables::new();
    for (index, step) in steps.iter().enumerate() {
        let mut table = Table::new();
        let warnings = i64::try_from(step.warnings).map_err(|e| e.to_string())?;
        table.insert("warnings", value(warnings));
        table.insert("action", value(action_word(step.action)));
        if step.action != Escalation::Kick {
            table.insert("duration", value(&step.duration));
        }
        match old.get(index) {
            Some(before) => {
                *table.decor_mut() = before.decor().clone();
                table.set_position(before.position());
            }
            // Behind the last of the old blocks.
            None => {
                table.decor_mut().set_prefix("\n");
                table.set_position(old.last().and_then(Table::position));
            }
        }
        tables.push(table);
    }
    doc.remove("escalation");
    if tables.is_empty() {
        keep_comment(&mut doc, comment);
    } else {
        doc.insert("escalation", Item::ArrayOfTables(tables));
    }
    Ok(doc.to_string())
}

/// Moves the comment above the removed steps to what follows them.
fn keep_comment(doc: &mut DocumentMut, comment: Option<String>) {
    let Some(comment) = comment else {
        return;
    };
    match doc.get_mut("menu").and_then(Item::as_table_mut) {
        Some(menu) => {
            let after = menu.decor().prefix().and_then(|p| p.as_str()).unwrap_or("");
            let joined = format!("{comment}{after}");
            menu.decor_mut().set_prefix(joined);
        }
        None => {
            let after = doc.trailing().as_str().unwrap_or("").to_owned();
            doc.set_trailing(format!("{after}{comment}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;

    fn comments(text: &str) -> Vec<&str> {
        text.lines()
            .filter(|l| l.trim_start().starts_with('#'))
            .collect()
    }

    fn step(warnings: usize, action: Escalation, duration: &str) -> StepText {
        StepText {
            warnings,
            action,
            duration: duration.to_owned(),
        }
    }

    #[test]
    fn a_change_keeps_every_comment_and_the_rest() {
        let shipped = config::DEFAULT;
        let text = set(shipped, "timeout-max", &Setting::Text("2d".into())).unwrap();
        let text = set(&text, "sounds", &Setting::Toggle(false)).unwrap();
        let reasons = Setting::List(vec!["Spam".into(), "Say \"no\"".into()]);
        let text = set(&text, "menu.reasons", &reasons).unwrap();
        assert_eq!(comments(&text), comments(shipped));
        let (settings, problems) = config::read(&text).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(settings.timeout_max, 172_800);
        assert!(!settings.sounds && settings.titles);
        assert_eq!(settings.reasons, ["Spam", "Say \"no\""]);
        assert_eq!(settings.escalation.len(), 2);
    }

    #[test]
    fn a_setting_that_is_missing_is_added() {
        let text = set("# mine\n", "menu.bans", &Setting::List(vec!["1d".into()])).unwrap();
        let text = set(&text, "titles", &Setting::Toggle(false)).unwrap();
        let (settings, problems) = config::read(&text).unwrap();
        assert!(problems.is_empty(), "{text} {problems:?}");
        assert_eq!(settings.bans, [Length::For(86_400)]);
        assert!(!settings.titles && text.contains("# mine"), "{text}");
    }

    #[test]
    fn warning_steps_can_be_changed_added_and_removed() {
        let shipped = config::DEFAULT;
        let steps = [
            step(2, Escalation::Kick, ""),
            step(4, Escalation::Mute, "perm"),
            step(6, Escalation::Ban, "7d"),
        ];
        let text = set_steps(shipped, &steps).unwrap();
        assert_eq!(comments(&text), comments(shipped), "{text}");
        let (settings, problems) = config::read(&text).unwrap();
        assert!(problems.is_empty(), "{text} {problems:?}");
        assert_eq!(settings.escalation.len(), 3);
        assert_eq!(settings.escalation[2].warnings, 6);
        assert_eq!(settings.reasons.len(), 6, "{text}");

        let none = set_steps(&text, &[]).unwrap();
        assert_eq!(comments(&none), comments(shipped), "{none}");
        assert!(config::read(&none).unwrap().0.escalation.is_empty());
        let again = set_steps(&none, &steps[..1]).unwrap();
        let (settings, problems) = config::read(&again).unwrap();
        assert!(problems.is_empty(), "{again} {problems:?}");
        assert_eq!((settings.escalation.len(), settings.bans.len()), (1, 4));
    }

    #[test]
    fn a_step_line_is_read_back() {
        let read = |line| read_step(line, 604_800);
        for line in ["2 kick", "3 timeout 1h", "5 ban perm", "4 mute 1d12h"] {
            assert_eq!(step_line(&read(line).unwrap()), line);
        }
        for bad in [
            "",
            "0 kick",
            "x ban 1d",
            "2 kick 1d",
            "3 timeout perm",
            "3 timeout 8d",
            "5 ban",
            "5 op 1d",
            "5 ban 1d x",
        ] {
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    #[test]
    fn choices_and_reasons_are_checked() {
        let of = |lines: &[&str]| lines.iter().map(|&s| s.to_owned()).collect::<Vec<_>>();
        assert_eq!(check_choices(&of(&["1d", "perm"]), true, None), Ok(()));
        assert_eq!(
            check_choices(&of(&["perm"]), false, Some(60)),
            Err(Wrong::Duration)
        );
        assert_eq!(
            check_choices(&of(&["2m"]), false, Some(60)),
            Err(Wrong::Timeout)
        );
        assert_eq!(check_reasons(&of(&["Spam"])), Ok(()));
        assert_eq!(check_reasons(&of(&[" "])), Err(Wrong::Reason));
        assert_eq!(command_word("/msg").as_deref(), Some("msg"));
        assert_eq!(command_word("a b"), None);
    }
}
