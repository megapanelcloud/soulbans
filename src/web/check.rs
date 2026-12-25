//! The values a form sends back, checked against the file they go into. No calls into the
//! server.

use soul2web_api::Values;

use crate::config::{self, File};
use crate::logic::duration;
use crate::logic::edit::{self, Setting, StepText, Wrong};
use crate::logic::rewrite;

/// The new values, each checked together with the others of the file.
pub struct Changes {
    pub values: Vec<(&'static str, Setting)>,
    pub steps: Option<Vec<StepText>>,
}

const TOGGLES: [&str; 5] = [
    "sounds",
    "titles",
    "muted-signs",
    "muted-books",
    "muted-anvils",
];
const TEXTS: [&str; 5] = [
    "language",
    "moderator-max-duration",
    "timeout-max",
    "warning-expiry",
    "warning-interval",
];
const LISTS: [&str; 5] = [
    "muted-commands",
    "menu.timeouts",
    "menu.mutes",
    "menu.bans",
    "menu.reasons",
];

fn lines(values: &Values, key: &str) -> Option<Vec<String>> {
    values.list(key).map(|lines| {
        let lines = lines.iter().map(|l| l.trim().to_owned());
        lines.filter(|l| !l.is_empty()).collect()
    })
}

/// Whether a text of a duration setting is one.
fn is_duration(key: &str, value: &str) -> bool {
    let word = match key {
        "warning-expiry" => "never",
        "warning-interval" => "off",
        "language" => return true,
        _ => "",
    };
    (!word.is_empty() && value.eq_ignore_ascii_case(word))
        || duration::parse_seconds(value).is_some()
}

/// Checks what changed against the file it goes into.
pub fn check(
    values: &Values,
    file: &File,
) -> std::result::Result<Changes, Vec<(&'static str, Wrong)>> {
    let mut wrong = Vec::new();
    let mut found = Vec::new();
    for key in TOGGLES {
        if let Some(on) = values.bool(key) {
            found.push((key, Setting::Toggle(on)));
        }
    }
    for key in TEXTS {
        if let Some(value) = values.text(key) {
            let value = value.trim();
            if is_duration(key, value) {
                found.push((key, Setting::Text(value.to_owned())));
            } else {
                wrong.push((key, Wrong::Duration));
            }
        }
    }
    let max_text = values.text("timeout-max").unwrap_or(&file.timeout_max);
    let max = duration::parse_seconds(max_text.trim()).unwrap_or(604_800);
    for key in LISTS {
        let changed = lines(values, key);
        // A shorter longest timeout must still fit the timeouts that stay.
        let current = match key {
            "menu.timeouts" if values.text("timeout-max").is_some() => Some(&file.menu.timeouts),
            _ => None,
        };
        let Some(list) = changed.clone().or_else(|| current.cloned()) else {
            continue;
        };
        let checked = match key {
            "muted-commands" => {
                let words: Option<Vec<String>> =
                    list.iter().map(|l| edit::command_word(l)).collect();
                match words {
                    Some(words) => {
                        found.push((key, Setting::List(words)));
                        continue;
                    }
                    None => Err(Wrong::Command),
                }
            }
            "menu.timeouts" => edit::check_choices(&list, false, Some(max)),
            "menu.reasons" => edit::check_reasons(&list),
            _ => edit::check_choices(&list, true, None),
        };
        match checked {
            Ok(()) if changed.is_some() => found.push((key, Setting::List(list))),
            Ok(()) => {}
            Err(e) => wrong.push((
                if changed.is_some() {
                    key
                } else {
                    "timeout-max"
                },
                e,
            )),
        }
    }
    let steps = check_steps(values, file, max, &mut wrong);
    if wrong.is_empty() {
        Ok(Changes {
            values: found,
            steps,
        })
    } else {
        Err(wrong)
    }
}

/// The warning steps if they changed; the ones that stay must fit a shorter longest timeout.
fn check_steps(
    values: &Values,
    file: &File,
    max: u64,
    wrong: &mut Vec<(&'static str, Wrong)>,
) -> Option<Vec<StepText>> {
    let changed = lines(values, "escalation");
    // A shorter longest timeout must still fit the steps that stay.
    let old = values
        .text("timeout-max")
        .map(|_| file.steps().iter().map(edit::step_line).collect());
    let all: Vec<String> = changed.clone().or(old).unwrap_or_default();
    let mut steps = Vec::new();
    let key = if changed.is_some() {
        "escalation"
    } else {
        "timeout-max"
    };
    for line in &all {
        match edit::read_step(line, max) {
            Some(step) => steps.push(step),
            None if edit::read_step(line, u64::MAX).is_some() => {
                wrong.push((key, Wrong::LongStep(line.clone())));
            }
            None => wrong.push((key, Wrong::Step(line.clone()))),
        }
    }
    changed.map(|_| steps)
}

/// The text of the file with the changes, still readable.
pub fn apply(text: &str, changes: &Changes) -> std::result::Result<String, String> {
    let text = rewrite::keeping_line_ends(text, |text| {
        let mut text = text.to_owned();
        for (key, setting) in &changes.values {
            text = rewrite::set(&text, key, setting)?;
        }
        match &changes.steps {
            Some(steps) => rewrite::set_steps(&text, steps),
            None => Ok(text),
        }
    })?;
    // What the plugin reads afterwards has to be readable.
    config::read(&text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use soul2web_api::Value;

    use super::*;

    fn values(changes: &[(&str, Value)]) -> Values {
        let changes = changes.iter().cloned();
        Values(changes.map(|(k, v)| (k.to_owned(), v)).collect())
    }

    fn shipped() -> File {
        config::file(config::DEFAULT).unwrap()
    }

    fn lines_of(items: &[&str]) -> Value {
        Value::List(items.iter().map(|&s| s.to_owned()).collect())
    }

    fn refused(changes: &[(&str, Value)]) -> Vec<(&'static str, Wrong)> {
        check(&values(changes), &shipped())
            .err()
            .unwrap_or_default()
    }

    #[test]
    fn good_values_go_into_the_file() {
        let changes = check(
            &values(&[
                ("sounds", Value::Bool(false)),
                ("warning-expiry", Value::Text("never".into())),
                ("warning-interval", Value::Text("off".into())),
                ("muted-commands", lines_of(&["/msg", "", "tell"])),
                ("escalation", lines_of(&["2 kick", "4 ban perm"])),
            ]),
            &shipped(),
        )
        .unwrap();
        let text = apply(config::DEFAULT, &changes).unwrap();
        let (settings, problems) = config::read(&text).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert!(!settings.sounds);
        assert_eq!(settings.warning_expiry, None);
        assert_eq!(settings.muted_commands, ["msg", "tell"]);
        assert_eq!(settings.escalation.len(), 2);
    }

    #[test]
    fn wrong_values_are_refused_by_field() {
        let text = |s: &str| Value::Text(s.into());
        assert_eq!(
            refused(&[("moderator-max-duration", text("soon"))]),
            [("moderator-max-duration", Wrong::Duration)]
        );
        assert_eq!(
            refused(&[("muted-commands", lines_of(&["a b"]))]),
            [("muted-commands", Wrong::Command)]
        );
        assert_eq!(
            refused(&[("menu.timeouts", lines_of(&["perm"]))]),
            [("menu.timeouts", Wrong::Duration)]
        );
        assert_eq!(
            refused(&[("escalation", lines_of(&["3 timeout 30d"]))]),
            [("escalation", Wrong::LongStep("3 timeout 30d".into()))]
        );
    }

    #[test]
    fn a_shorter_longest_timeout_must_fit_what_stays() {
        let errors = refused(&[("timeout-max", Value::Text("10m".into()))]);
        // The shipped timeouts reach a day and the third warning gives an hour.
        assert_eq!(
            errors,
            [
                ("timeout-max", Wrong::Timeout),
                ("timeout-max", Wrong::LongStep("3 timeout 1h".into())),
            ]
        );
        // Without a change of it, what the file holds is left alone.
        assert!(refused(&[("sounds", Value::Bool(false))]).is_empty());
    }
}
