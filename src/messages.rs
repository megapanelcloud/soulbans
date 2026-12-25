//! Texts for one reader: its language, the placeholders of other plugins, the values.

use soulshale_plugin::{Player, Result, Text, Uuid, services, warn};

use crate::core::{Core, now};
use crate::logic::book::Punishment;
use crate::logic::{duration, template, time};

/// The longest value another plugin's placeholder puts into a text, in characters.
const MAX_FOREIGN: usize = 256;

pub type Values<'a> = [(&'a str, &'a str)];

/// Replaces `%namespace_params%` of other plugins, each shown as written.
fn resolve(reader: Uuid, pattern: &str) -> String {
    let mut out = String::new();
    let mut rest = pattern;
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        let token = after
            .split_once('%')
            .filter(|(t, _)| t.contains('_') && !t.contains(char::is_whitespace));
        let Some((token, tail)) = token else {
            out.push('%');
            rest = after;
            continue;
        };
        let written = format!("%{token}%");
        match services::resolve_placeholders(Some(reader), &written) {
            Ok(value) if value != written => {
                let value: String = value.chars().take(MAX_FOREIGN).collect();
                out.push_str(&template::escape(&value));
            }
            // Nobody knows it, or no server is there to ask.
            _ => out.push_str(&written),
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Sends a line of markup to a player or, as words, to the console.
pub fn send(reader: Option<Uuid>, markup: &str) {
    match reader {
        Some(reader) => {
            if let Err(e) = Player::new(reader).send(Text::mini(markup)) {
                warn!("a message cannot be sent: {e}");
            }
        }
        None => soulshale_plugin::info!("{}", template::plain(markup)),
    }
}

impl Core {
    /// The MiniMessage markup of a key for a reader (`None`: the console).
    pub fn markup(&self, reader: Option<Uuid>, key: &str, values: &Values<'_>) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.markup_in(locale.as_deref(), reader, key, values)
    }

    fn markup_in(
        &self,
        locale: Option<&str>,
        reader: Option<Uuid>,
        key: &str,
        values: &Values<'_>,
    ) -> String {
        let texts = self.texts();
        let pattern = texts.get(locale, key);
        match reader {
            Some(reader) => template::fill(&resolve(reader, pattern), values),
            None => template::fill(pattern, values),
        }
    }

    pub fn text(&self, reader: Option<Uuid>, key: &str, values: &Values<'_>) -> Text {
        Text::mini(&self.markup(reader, key, values))
    }

    /// The text without markup, for places that take plain words (another text's slot).
    pub fn word(&self, reader: Option<Uuid>, key: &str) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.word_in(locale.as_deref(), key)
    }

    pub fn word_in(&self, locale: Option<&str>, key: &str) -> String {
        self.texts().get(locale, key).to_owned()
    }

    /// Sends a chat line with the plugin's prefix to a player or, plain, to the console.
    pub fn say(&self, reader: Option<Uuid>, key: &str, values: &Values<'_>) {
        let prefix = self.markup(reader, "prefix", &[]);
        send(reader, &(prefix + &self.markup(reader, key, values)));
    }

    /// `6 days 23 hours` in the reader's language.
    pub fn span(&self, reader: Option<Uuid>, seconds: u64) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.span_in(locale.as_deref(), seconds)
    }

    pub fn span_in(&self, locale: Option<&str>, seconds: u64) -> String {
        let texts = self.texts();
        let mut parts = duration::parts(seconds);
        if parts.is_empty() {
            parts.push(('s', 0));
        }
        let words: Vec<String> = parts
            .into_iter()
            .map(|(unit, n)| {
                let name = match unit {
                    'd' => "day",
                    'h' => "hour",
                    'm' => "minute",
                    _ => "second",
                };
                let many = if n == 1 { "" } else { "s" };
                let pattern = texts.get(locale, &format!("time.{name}{many}")).to_owned();
                pattern.replace("{n}", &n.to_string())
            })
            .collect();
        words.join(" ")
    }

    /// A point in time as the reader writes dates.
    pub fn date(&self, reader: Option<Uuid>, millis: u64) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.date_in(locale.as_deref(), millis)
    }

    fn date_in(&self, locale: Option<&str>, millis: u64) -> String {
        let texts = self.texts();
        let at = time::moment(millis);
        let index = usize::try_from(at.month - 1).unwrap_or(0);
        let months = texts.get(locale, "format.months");
        let month = months.split(',').nth(index).unwrap_or_default();
        template::fill_plain(
            texts.get(locale, "format.date"),
            &[
                ("day", &at.day.to_string()),
                ("month", month),
                ("month_number", &format!("{:02}", at.month)),
                ("year", &at.year.to_string()),
                ("time", &format!("{:02}:{:02}", at.hour, at.minute)),
            ],
        )
    }

    pub fn reason_or_none(&self, reader: Option<Uuid>, reason: &str) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.reason_or_none_in(locale.as_deref(), reason)
    }

    pub fn reason_or_none_in(&self, locale: Option<&str>, reason: &str) -> String {
        if reason.is_empty() {
            self.word_in(locale, "reason.none")
        } else {
            reason.to_owned()
        }
    }

    /// `permanent`, or how long a punishment was given for.
    pub fn length(&self, reader: Option<Uuid>, punishment: &Punishment) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.length_in(locale.as_deref(), punishment)
    }

    pub fn length_in(&self, locale: Option<&str>, punishment: &Punishment) -> String {
        match punishment.until {
            Some(until) => {
                let seconds = until.saturating_sub(punishment.at).div_ceil(1000);
                self.span_in(locale, seconds)
            }
            None => self.word_in(locale, "length.permanent"),
        }
    }

    /// The moderator of a punishment as the reader calls them.
    pub fn moderator(&self, reader: Option<Uuid>, id: Option<u128>, name: &str) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.moderator_in(locale.as_deref(), id, name)
    }

    pub fn moderator_in(&self, locale: Option<&str>, id: Option<u128>, name: &str) -> String {
        if id.is_none() && name == crate::actions::CONSOLE {
            self.word_in(locale, "console")
        } else {
            name.to_owned()
        }
    }

    /// `3d 4h left`, `ended`, `lifted by Alex` and so on.
    pub fn state(&self, reader: Option<Uuid>, p: &Punishment) -> String {
        let locale = reader.and_then(|r| self.locale(r.to_u128()));
        self.state_in(locale.as_deref(), p)
    }

    pub fn state_in(&self, locale: Option<&str>, p: &Punishment) -> String {
        if let Some(lift) = &p.lifted {
            let by = self.moderator_in(locale, lift.by.id, &lift.by.name);
            let pattern = self.word_in(locale, "state.lifted");
            return pattern.replace("{moderator}", &by);
        }
        if p.kind == crate::logic::book::Kind::Kick {
            return self.word_in(locale, "state.done");
        }
        if !p.is_active(now()) {
            return self.word_in(locale, "state.ended");
        }
        match p.seconds_left(now()) {
            Some(left) => {
                let pattern = self.word_in(locale, "state.active");
                pattern.replace("{left}", &self.span_in(locale, left))
            }
            None => self.word_in(locale, "state.permanent"),
        }
    }

    /// What a banned player reads instead of joining.
    pub fn ban_screen(&self, ban: &Punishment) -> Result<Text> {
        let reader = Uuid::from_u128(ban.target);
        // The language it had when it was banned, when it was not seen since the start.
        let locale = self.locale(ban.target).or_else(|| ban.locale.clone());
        let locale = locale.as_deref();
        let texts = self.texts();
        let moderator = self.moderator(Some(reader), ban.by.id, &ban.by.name);
        let reason = if ban.reason.is_empty() {
            texts.get(locale, "reason.none").to_owned()
        } else {
            ban.reason.clone()
        };
        let id = ban.id.to_string();
        let until = ban.until.map(|at| self.date_in(locale, at));
        let until = until.unwrap_or_default();
        let left = ban.seconds_left(now()).map(|s| self.span_in(locale, s));
        let key = if left.is_some() {
            "screen.ban"
        } else {
            "screen.ban.permanent"
        };
        let left = left.unwrap_or_default();
        let values = [
            ("reason", reason.as_str()),
            ("until", &until),
            ("left", &left),
            ("id", &id),
            ("moderator", &moderator),
            ("player", &ban.name),
        ];
        Ok(Text::mini(&self.markup_in(
            locale,
            Some(reader),
            key,
            &values,
        )))
    }
}
