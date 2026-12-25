//! What the web page may ask: who gets in, what may be chosen and how lists are cut.

use super::book::Kind;
use super::duration::Length;

/// The entries of one page.
pub const PAGE: usize = 30;

/// The kinds a request may name.
const KINDS: [Kind; 5] = [
    Kind::Ban,
    Kind::Mute,
    Kind::Timeout,
    Kind::Warning,
    Kind::Kick,
];

/// Why somebody gets nothing from the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// A player who is not in the game: the server does not know their rights then.
    Away,
    /// Without the right of the menu.
    Rights,
}

/// Lets the console in, and a player who is in the game and has the right of the menu. The
/// right is only asked for a player who is in the game: away, the server would answer an
/// operator with yes and everybody else with no.
pub fn gate(
    user: Option<u128>,
    in_game: bool,
    menu: impl FnOnce() -> bool,
) -> Result<Option<u128>, Denied> {
    let Some(user) = user else {
        return Ok(None);
    };
    if !in_game {
        return Err(Denied::Away);
    }
    if !menu() {
        return Err(Denied::Rights);
    }
    Ok(Some(user))
}

/// Whether a request says that its body is JSON. A form of another site cannot say so.
pub fn is_json(content_type: Option<&str>) -> bool {
    content_type
        .and_then(|header| header.split(';').next())
        .is_some_and(|media| media.trim().eq_ignore_ascii_case("application/json"))
}

pub fn kind(word: &str) -> Option<Kind> {
    KINDS.into_iter().find(|k| k.word() == word)
}

/// The length of a request: kicks and warnings take none, the others one of the offered ones.
/// Seconds, 0 for permanent. `Err` for anything else.
pub fn chosen_length(
    kind: Kind,
    seconds: Option<u64>,
    offered: &[Length],
) -> Result<Option<Length>, ()> {
    if matches!(kind, Kind::Kick | Kind::Warning) {
        return seconds.is_none().then_some(None).ok_or(());
    }
    let length = match seconds {
        Some(0) => Length::Permanent,
        Some(seconds) => Length::For(seconds),
        None => return Err(()),
    };
    offered.contains(&length).then_some(Some(length)).ok_or(())
}

/// A reason as the menu offers it: none, or one of the settings.
pub fn chosen_reason<'a>(reason: &str, configured: &'a [String]) -> Option<&'a str> {
    if reason.is_empty() {
        return Some("");
    }
    configured.iter().map(String::as_str).find(|r| *r == reason)
}

/// Whether the reader may see a player as online.
pub fn shown_online(player: u128, online: bool, hidden: &[u128]) -> bool {
    online && !hidden.contains(&player)
}

/// Whether a name fits what was typed into the search.
pub fn matches(name: &str, search: &str) -> bool {
    name.to_lowercase().contains(&search.trim().to_lowercase())
}

/// The page (from 1) of a list: the entries, the page shown and the number of pages.
pub fn page<T>(all: &[T], page: usize) -> (&[T], usize, usize) {
    let pages = all.len().div_ceil(PAGE).max(1);
    let page = page.clamp(1, pages);
    let start = (page - 1) * PAGE;
    let end = all.len().min(start + PAGE);
    (all.get(start..end).unwrap_or_default(), page, pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_console_and_a_moderator_in_the_game_get_in() {
        let unasked = || panic!("a player who is away has no rights to ask for");
        assert_eq!(gate(None, false, unasked), Ok(None));
        assert_eq!(gate(Some(1), false, unasked), Err(Denied::Away));
        assert_eq!(gate(Some(1), true, || false), Err(Denied::Rights));
        assert_eq!(gate(Some(1), true, || true), Ok(Some(1)));
    }

    #[test]
    fn a_length_is_one_of_the_offered_ones() {
        let offered = [Length::For(60), Length::Permanent];
        let of = |kind, seconds| chosen_length(kind, seconds, &offered);
        assert_eq!(of(Kind::Ban, Some(60)), Ok(Some(Length::For(60))));
        assert_eq!(of(Kind::Ban, Some(0)), Ok(Some(Length::Permanent)));
        assert_eq!(of(Kind::Ban, Some(61)), Err(()));
        assert_eq!(of(Kind::Mute, None), Err(()));
        assert_eq!(of(Kind::Kick, None), Ok(None));
        assert_eq!(of(Kind::Warning, Some(60)), Err(()));
        // Without the right for permanent it is not offered and not taken.
        assert_eq!(
            chosen_length(Kind::Ban, Some(0), &[Length::For(60)]),
            Err(())
        );
    }

    #[test]
    fn a_reason_comes_from_the_settings() {
        let configured = vec!["Spam".to_owned()];
        assert_eq!(chosen_reason("Spam", &configured), Some("Spam"));
        assert_eq!(chosen_reason("", &configured), Some(""));
        assert_eq!(chosen_reason("<red>mine", &configured), None);
        assert_eq!(kind("timeout"), Some(Kind::Timeout));
        assert_eq!(kind("op"), None);
    }

    #[test]
    fn a_hidden_player_counts_as_away() {
        assert!(shown_online(1, true, &[2]));
        assert!(!shown_online(2, true, &[2]));
        assert!(!shown_online(1, false, &[]));
        assert!(matches("Steve", " ste "));
        assert!(!matches("Steve", "alex"));
    }

    #[test]
    fn lists_are_cut_into_pages() {
        let all: Vec<usize> = (0..PAGE + 1).collect();
        let (entries, shown, pages) = page(&all, 9);
        assert_eq!((entries, shown, pages), (&all[PAGE..], 2, 2));
        let (entries, shown, pages) = page::<usize>(&[], 0);
        assert!(entries.is_empty() && shown == 1 && pages == 1);
    }

    #[test]
    fn only_json_is_taken_as_a_change() {
        assert!(is_json(Some("application/json")));
        assert!(is_json(Some("Application/JSON; charset=utf-8")));
        for other in [
            "text/plain",
            "application/x-www-form-urlencoded",
            "application/jsonx",
            "",
        ] {
            assert!(!is_json(Some(other)), "{other}");
        }
        assert!(!is_json(None));
    }
}
