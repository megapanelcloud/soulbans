//! The settings of `config.toml`. A file that is wrong never stops the plugin: bans must hold,
//! so what cannot be read falls back to the default and is named in the log.

use serde::Deserialize;

use crate::logic::duration::{self, Length};
use crate::logic::edit::{MAX_CHOICES, StepText};
use crate::logic::rules::{Escalation, Step};

pub const DEFAULT: &str = include_str!("../config.toml");

#[derive(Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct File {
    config_version: u32,
    pub language: String,
    pub moderator_max_duration: String,
    pub timeout_max: String,
    pub warning_expiry: String,
    pub warning_interval: String,
    pub muted_commands: Vec<String>,
    pub muted_signs: bool,
    pub muted_books: bool,
    pub muted_anvils: bool,
    pub sounds: bool,
    pub titles: bool,
    escalation: Vec<StepFile>,
    pub menu: MenuFile,
}

impl Default for File {
    fn default() -> File {
        File {
            config_version: 1,
            language: "en_us".to_owned(),
            moderator_max_duration: "7d".to_owned(),
            timeout_max: "7d".to_owned(),
            warning_expiry: "30d".to_owned(),
            warning_interval: "1m".to_owned(),
            muted_commands: [
                "msg",
                "tell",
                "w",
                "me",
                "teammsg",
                "tm",
                "say",
                "r",
                "reply",
                "lockblock",
                "lb",
            ]
            .map(str::to_owned)
            .to_vec(),
            muted_signs: true,
            muted_books: true,
            muted_anvils: true,
            sounds: true,
            titles: true,
            escalation: Vec::new(),
            menu: MenuFile::default(),
        }
    }
}

#[derive(Deserialize)]
struct StepFile {
    warnings: usize,
    action: Escalation,
    #[serde(default)]
    duration: String,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct MenuFile {
    pub timeouts: Vec<String>,
    pub mutes: Vec<String>,
    pub bans: Vec<String>,
    pub reasons: Vec<String>,
}

impl Default for MenuFile {
    fn default() -> MenuFile {
        let list = |items: &[&str]| items.iter().map(|&s| s.to_owned()).collect();
        MenuFile {
            timeouts: list(&["5m", "30m", "1h", "1d"]),
            mutes: list(&["1h", "1d", "7d", "30d", "perm"]),
            bans: list(&["1d", "7d", "30d", "perm"]),
            reasons: list(&["Spam", "Insults", "Cheating", "Griefing"]),
        }
    }
}

#[derive(Debug)]
pub struct Settings {
    pub language: String,
    /// In seconds.
    pub moderator_max: u64,
    pub timeout_max: u64,
    /// In seconds; none: warnings stay.
    pub warning_expiry: Option<u64>,
    /// In seconds; none: moderators may warn a player as fast as they like.
    pub warning_interval: Option<u64>,
    pub muted_commands: Vec<String>,
    pub muted_signs: bool,
    pub muted_books: bool,
    pub muted_anvils: bool,
    pub sounds: bool,
    pub titles: bool,
    pub escalation: Vec<Step>,
    pub timeouts: Vec<Length>,
    pub mutes: Vec<Length>,
    pub bans: Vec<Length>,
    pub reasons: Vec<String>,
}

impl Default for Settings {
    /// The settings of an empty file, with no escalation.
    fn default() -> Settings {
        build(File::default()).0
    }
}

impl File {
    /// The warning steps as written.
    pub fn steps(&self) -> Vec<StepText> {
        let step = |s: &StepFile| StepText {
            warnings: s.warnings,
            action: s.action,
            duration: s.duration.clone(),
        };
        self.escalation.iter().map(step).collect()
    }
}

/// The values of a file text as written, with the defaults for what is missing.
pub fn file(text: &str) -> Result<File, String> {
    toml::from_str(text).map_err(|e| e.to_string())
}

/// The settings of a file text and what is wrong with single values. `Err` when the text is
/// not readable at all.
pub fn read(text: &str) -> Result<(Settings, Vec<String>), String> {
    Ok(build(file(text)?))
}

fn build(file: File) -> (Settings, Vec<String>) {
    let mut problems = Vec::new();
    if file.config_version != 1 {
        problems.push(format!("config-version {} is not 1", file.config_version));
    }
    let mut seconds = |key: &str, value: &str, default: u64| {
        duration::parse_seconds(value).unwrap_or_else(|| {
            problems.push(format!("{key} = \"{value}\" is not a duration"));
            default
        })
    };
    let moderator_max = seconds(
        "moderator-max-duration",
        &file.moderator_max_duration,
        604_800,
    );
    let timeout_max = seconds("timeout-max", &file.timeout_max, 604_800);
    let warning_expiry = (!file.warning_expiry.eq_ignore_ascii_case("never"))
        .then(|| seconds("warning-expiry", &file.warning_expiry, 2_592_000));
    let warning_interval = (!file.warning_interval.eq_ignore_ascii_case("off"))
        .then(|| seconds("warning-interval", &file.warning_interval, 60));
    let mut lengths = |key: &str, values: &[String]| -> Vec<Length> {
        let read = values.iter().filter_map(|v| {
            let length = duration::parse(v);
            if length.is_none() {
                problems.push(format!("{key}: \"{v}\" is not a duration"));
            }
            length
        });
        read.take(MAX_CHOICES).collect()
    };
    let mut timeouts = lengths("menu.timeouts", &file.menu.timeouts);
    timeouts.retain(|l| matches!(l, Length::For(s) if *s <= timeout_max));
    let mutes = lengths("menu.mutes", &file.menu.mutes);
    let bans = lengths("menu.bans", &file.menu.bans);
    let escalation = steps(&file.escalation, timeout_max, &mut problems);
    let settings = Settings {
        language: file.language.to_lowercase(),
        moderator_max,
        timeout_max,
        warning_expiry,
        warning_interval,
        muted_commands: file.muted_commands,
        muted_signs: file.muted_signs,
        muted_books: file.muted_books,
        muted_anvils: file.muted_anvils,
        sounds: file.sounds,
        titles: file.titles,
        escalation,
        timeouts,
        mutes,
        bans,
        reasons: file.menu.reasons.into_iter().take(MAX_CHOICES).collect(),
    };
    (settings, problems)
}

fn steps(files: &[StepFile], timeout_max: u64, problems: &mut Vec<String>) -> Vec<Step> {
    let mut steps = Vec::new();
    for file in files {
        let length = match file.action {
            Escalation::Kick => Some(Length::Permanent),
            Escalation::Timeout => duration::parse_seconds(&file.duration)
                .filter(|s| *s <= timeout_max)
                .map(Length::For),
            Escalation::Mute | Escalation::Ban => duration::parse(&file.duration),
        };
        match length {
            Some(length) if file.warnings > 0 => steps.push(Step {
                warnings: file.warnings,
                action: file.action,
                length,
            }),
            _ => problems.push(format!(
                "escalation at {} warnings is skipped: it needs a duration that fits its action",
                file.warnings
            )),
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_file_is_clean() {
        let (settings, problems) = read(DEFAULT).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(settings.escalation.len(), 2);
        assert_eq!(settings.moderator_max, 604_800);
        assert_eq!(settings.warning_expiry, Some(2_592_000));
        assert_eq!(settings.warning_interval, Some(60));
        assert_eq!(
            read("warning-interval = 'off'").unwrap().0.warning_interval,
            None
        );
        assert_eq!(settings.timeouts.len(), 4);
        // `/lb set` writes on signs.
        assert_eq!(settings.muted_commands, Settings::default().muted_commands);
        assert!(settings.muted_commands.iter().any(|c| c == "lb"));
    }

    #[test]
    fn an_empty_file_has_no_escalation() {
        let (settings, problems) = read("").unwrap();
        assert!(problems.is_empty() && settings.escalation.is_empty());
    }

    #[test]
    fn a_wrong_value_keeps_the_rest() {
        let text = "moderator-max-duration = 'soon'\nwarning-expiry = 'never'\n\
                    [[escalation]]\nwarnings = 2\naction = 'timeout'\nduration = 'perm'";
        let (settings, problems) = read(text).unwrap();
        assert_eq!(settings.moderator_max, 604_800);
        assert_eq!(settings.warning_expiry, None);
        assert!(settings.escalation.is_empty());
        assert_eq!(problems.len(), 2);
    }

    #[test]
    fn a_broken_file_is_an_error() {
        assert!(read("language = ").is_err());
    }
}
