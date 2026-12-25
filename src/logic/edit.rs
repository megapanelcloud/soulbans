//! The settings the web form changes: how they are written and what is allowed.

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
    // A number the file can hold.
    let fits = |&n: &usize| n > 0 && i64::try_from(n).is_ok();
    let warnings = words.next()?.parse().ok().filter(fits)?;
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

#[cfg(test)]
mod tests {
    use super::*;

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
            "18446744073709551615 kick",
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
