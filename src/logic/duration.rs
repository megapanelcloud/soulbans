//! Durations as moderators write them: `10m`, `2h`, `7d`, `1d12h`.

/// The longest duration accepted, in seconds (100 years).
pub const MAX_SECONDS: u64 = 100 * 365 * 86_400;

/// Words that mean "until lifted".
const PERMANENT: [&str; 3] = ["perm", "permanent", "forever"];

/// How long a punishment lasts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Permanent,
    /// In seconds, at least 1.
    For(u64),
}

/// The units from largest to smallest.
const UNITS: [(char, u64); 5] = [
    ('w', 604_800),
    ('d', 86_400),
    ('h', 3600),
    ('m', 60),
    ('s', 1),
];

/// Seconds of a unit, short or written out.
fn unit(word: &str) -> Option<u64> {
    let letter = match word.to_ascii_lowercase().as_str() {
        "s" | "sec" | "secs" | "second" | "seconds" => 's',
        "m" | "min" | "mins" | "minute" | "minutes" => 'm',
        "h" | "hr" | "hrs" | "hour" | "hours" => 'h',
        "d" | "day" | "days" => 'd',
        "w" | "wk" | "wks" | "week" | "weeks" => 'w',
        _ => return None,
    };
    UNITS.iter().find(|(u, _)| *u == letter).map(|(_, s)| *s)
}

/// A duration like `90s`, `30min` or `1d12h`; `None` when the text is not one.
pub fn parse_seconds(text: &str) -> Option<u64> {
    let mut total: u64 = 0;
    let mut rest = text;
    while !rest.is_empty() {
        let digits = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let (number, tail) = rest.split_at(digits);
        let letters = tail
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(tail.len());
        let (word, tail) = tail.split_at(letters);
        let number: u64 = number.parse().ok()?;
        total = total.checked_add(number.checked_mul(unit(word)?)?)?;
        rest = tail;
    }
    (total > 0 && total <= MAX_SECONDS).then_some(total)
}

/// A duration or a word for permanent.
pub fn parse(text: &str) -> Option<Length> {
    if PERMANENT.iter().any(|w| w.eq_ignore_ascii_case(text)) {
        return Some(Length::Permanent);
    }
    parse_seconds(text).map(Length::For)
}

/// Whether a word can only be meant as a duration: it starts with a number. `30 min`, `7d,` or
/// `1month` are mistakes to be told about, never the start of a reason.
pub fn starts_with_number(text: &str) -> bool {
    let text = text.strip_prefix(['-', '+']).unwrap_or(text);
    text.starts_with(|c: char| c.is_ascii_digit())
}

/// The largest unit of a duration and the next one, when it is not zero, as `(unit, count)`.
pub fn parts(seconds: u64) -> Vec<(char, u64)> {
    let mut rest = seconds;
    let mut parts = Vec::new();
    for (unit, size) in UNITS.iter().filter(|(u, _)| *u != 'w') {
        let n = rest / size;
        rest %= size;
        if n > 0 && parts.len() < 2 {
            parts.push((*unit, n));
        } else if !parts.is_empty() {
            break;
        }
    }
    parts
}

/// `6d 23h`, for places without a language of their own.
pub fn short(seconds: u64) -> String {
    let parts: Vec<String> = parts(seconds)
        .iter()
        .map(|(unit, n)| format!("{n}{unit}"))
        .collect();
    if parts.is_empty() {
        return "0s".to_owned();
    }
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_single_and_combined_units() {
        assert_eq!(parse_seconds("10m"), Some(600));
        assert_eq!(parse_seconds("2h"), Some(7200));
        assert_eq!(parse_seconds("7d"), Some(604_800));
        assert_eq!(parse_seconds("1w"), Some(604_800));
        assert_eq!(parse_seconds("1d12h"), Some(129_600));
        assert_eq!(parse_seconds("45S"), Some(45));
    }

    #[test]
    fn refuses_what_is_no_duration() {
        for bad in [
            "",
            "10",
            "m",
            "0m",
            "1x",
            "10m5",
            "1month",
            "7d,",
            "-5m",
            "99999999999999999999d",
            "200000d",
        ] {
            assert_eq!(parse_seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn knows_permanent() {
        assert_eq!(parse("perm"), Some(Length::Permanent));
        assert_eq!(parse("Forever"), Some(Length::Permanent));
        assert_eq!(parse("5m"), Some(Length::For(300)));
        assert_eq!(parse("spam"), None);
    }

    #[test]
    fn accepts_the_usual_spellings() {
        assert_eq!(parse_seconds("30min"), Some(1800));
        assert_eq!(parse_seconds("1hr"), Some(3600));
        assert_eq!(parse_seconds("1week"), Some(604_800));
        assert_eq!(parse_seconds("2Days12hours"), Some(216_000));
        assert_eq!(parse_seconds("90secs"), Some(90));
    }

    #[test]
    fn a_word_with_a_number_is_never_a_reason() {
        for word in ["7d,", "7", "999999d", "0m", "1y", "2mo", "3x", "-5d"] {
            assert!(parse(word).is_none() && starts_with_number(word), "{word}");
        }
        for word in ["spam", "griefing", "-", "x3"] {
            assert!(!starts_with_number(word), "{word}");
        }
    }

    #[test]
    fn writes_the_two_largest_units() {
        assert_eq!(short(0), "0s");
        assert_eq!(short(59), "59s");
        assert_eq!(short(3600), "1h");
        assert_eq!(short(90_061), "1d 1h");
        assert_eq!(short(86_400 + 60), "1d");
        assert_eq!(short(604_800 - 3600), "6d 23h");
    }
}
