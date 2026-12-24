//! `%soulbans_...%`. No reasons and no moderator names.

use super::book::{Book, Kind};
use super::duration::short;

pub fn value(book: &Book, params: &str, player: Option<u128>, now: u64) -> Option<String> {
    if params == "active_bans" {
        return Some(book.bans(now).len().to_string());
    }
    let player = player?;
    let yes = |b: bool| if b { "yes" } else { "no" }.to_owned();
    Some(match params {
        "muted" => yes(book.longest(player, Kind::Mute, now).is_some()),
        "timeout" => yes(book.longest(player, Kind::Timeout, now).is_some()),
        "silenced" => yes(book.silence(player, now).is_some()),
        "silence_left" => match book.silence(player, now) {
            Some(p) => p
                .seconds_left(now)
                .map_or_else(|| "permanent".to_owned(), short),
            None => "-".to_owned(),
        },
        "warnings" => book.warnings(player, now).to_string(),
        "punishments" => book.history(player).len().to_string(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::Entry;
    use crate::logic::book::tests::punishment;

    #[test]
    fn answers_from_the_book() {
        let mut book = Book::default();
        for p in [
            punishment(1, Kind::Mute, 1, Some(61_000)),
            punishment(2, Kind::Ban, 2, None),
            punishment(3, Kind::Warning, 1, None),
        ] {
            assert!(book.apply(&Entry::Punish(p)));
        }
        let of = |params| value(&book, params, Some(1), 1000).unwrap();
        assert_eq!(of("muted"), "yes");
        assert_eq!(of("timeout"), "no");
        assert_eq!(of("silence_left"), "1m");
        assert_eq!(of("warnings"), "1");
        assert_eq!(of("punishments"), "2");
        assert_eq!(value(&book, "active_bans", None, 0).as_deref(), Some("1"));
        assert_eq!(value(&book, "muted", None, 0), None);
        assert_eq!(value(&book, "reason", Some(1), 0), None);
    }
}
