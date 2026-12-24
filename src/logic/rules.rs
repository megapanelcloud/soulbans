//! Who may do how much, what warnings lead to and which commands count as chat.

use serde::Deserialize;

use super::duration::Length;

/// Why a length is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TooLong {
    /// Permanent punishments need the full right.
    Permanent,
    /// Longer than these seconds.
    Over(u64),
}

/// Whether a moderator may punish for this long. `limit` is what applies to them: none with the
/// full right.
pub fn check_length(length: Length, limit: Option<u64>) -> Result<(), TooLong> {
    match (limit, length) {
        (None, _) => Ok(()),
        (Some(_), Length::Permanent) => Err(TooLong::Permanent),
        (Some(max), Length::For(seconds)) if seconds > max => Err(TooLong::Over(max)),
        (Some(_), Length::For(_)) => Ok(()),
    }
}

/// What a number of warnings leads to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Escalation {
    Kick,
    Timeout,
    Mute,
    Ban,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub warnings: usize,
    pub action: Escalation,
    pub length: Length,
}

/// The step a player reaches with its `count`th warning in force.
pub fn step(steps: &[Step], count: usize) -> Option<&Step> {
    steps.iter().find(|s| s.warnings == count)
}

/// Seconds left of the wait between two warnings of a player, the last given at `last`; none
/// when the next one may be given. Times in milliseconds, the wait in seconds.
pub fn wait_left(last: Option<u64>, now: u64, wait: u64) -> Option<u64> {
    // A clock set back must not stretch the wait.
    let passed = now.abs_diff(last?);
    let left = wait.saturating_mul(1000).saturating_sub(passed);
    (left > 0).then(|| left.div_ceil(1000))
}

/// Whether a command line (without `/`) is one of the commands that talk, in any namespace.
pub fn is_chat_command(line: &str, commands: &[String]) -> bool {
    let word = line.split_whitespace().next().unwrap_or_default();
    let name = word.rsplit_once(':').map_or(word, |(_, name)| name);
    commands.iter().any(|c| c.eq_ignore_ascii_case(name))
}

/// Whether a punishment given from `at` until `until` may be ended early by somebody who can
/// punish for `limit` seconds at most: none with the full right. What they could not have given
/// is not theirs to take back.
pub fn may_lift(at: u64, until: Option<u64>, limit: Option<u64>) -> bool {
    let length = match until {
        Some(until) => Length::For(until.saturating_sub(at).div_ceil(1000)),
        None => Length::Permanent,
    };
    check_length(length, limit).is_ok()
}

/// Whether somebody would end their own punishment, which only an administrator may.
pub fn own_lift(by: Option<u128>, target: u128, admin: bool) -> bool {
    by == Some(target) && !admin
}

/// The server's commands this plugin takes the place of, with its own right for each.
const TAKEN_OVER: [(&str, &str); 4] = [
    ("ban", "ban"),
    ("kick", "kick"),
    ("pardon", "unban"),
    ("banlist", "banlist"),
];

/// What runs instead of a typed line.
#[derive(Debug, PartialEq, Eq)]
pub struct Redirect {
    pub line: String,
    /// The server's command, the last part of its `minecraft.command.<name>` node.
    pub command: &'static str,
    /// The plugin's right for it.
    pub right: &'static str,
}

/// Where a line with one of the server's ban commands goes. A player's `minecraft:<name>` is
/// this plugin's command too; the console keeps it, and its selectors (`@a`), which the plugin
/// cannot read. The list of IP addresses stays the server's.
pub fn redirect(line: &str, console: bool) -> Option<Redirect> {
    let line = line.trim_start();
    let (typed, arguments) = line.split_once(' ').unwrap_or((line, ""));
    let name = typed.strip_prefix("minecraft:").unwrap_or(typed);
    if console && name != typed {
        return None;
    }
    let (command, right) = *TAKEN_OVER.iter().find(|(command, _)| *command == name)?;
    let mut words = arguments.split_whitespace();
    let first = words.next();
    let server = |line: String| Redirect {
        line,
        command,
        right,
    };
    if console && first.is_some_and(|w| w.starts_with('@')) {
        // Named in full: a later server gives the plain name to this plugin.
        return Some(server(format!("minecraft:{line}")));
    }
    let line = match (command, first) {
        ("banlist", Some("ips")) if name == typed => {
            return Some(server(format!("minecraft:{line}")));
        }
        ("banlist", Some("ips")) => return None,
        ("banlist", Some("players")) => {
            let rest: Vec<&str> = words.collect();
            format!("soulbans banlist {}", rest.join(" "))
        }
        _ => format!("soulbans {name} {arguments}"),
    };
    Some(server(line.trim_end().to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limit_applies_without_the_full_right() {
        let week = Some(604_800);
        assert_eq!(check_length(Length::Permanent, None), Ok(()));
        assert_eq!(
            check_length(Length::Permanent, week),
            Err(TooLong::Permanent)
        );
        assert_eq!(check_length(Length::For(604_800), week), Ok(()));
        assert_eq!(
            check_length(Length::For(604_801), week),
            Err(TooLong::Over(604_800))
        );
    }

    #[test]
    fn a_step_is_reached_exactly_once() {
        let steps = [Step {
            warnings: 3,
            action: Escalation::Timeout,
            length: Length::For(3600),
        }];
        assert!(step(&steps, 2).is_none());
        assert_eq!(step(&steps, 3), steps.first());
        assert!(step(&steps, 4).is_none());
    }

    #[test]
    fn warnings_of_a_player_keep_their_distance() {
        assert_eq!(wait_left(None, 5000, 60), None);
        assert_eq!(wait_left(Some(5000), 5000, 60), Some(60));
        assert_eq!(wait_left(Some(5000), 64_001, 60), Some(1));
        assert_eq!(wait_left(Some(5000), 65_000, 60), None);
        assert_eq!(wait_left(Some(3_600_000), 5000, 60), None);
    }

    #[test]
    fn the_server_ban_commands_run_this_plugins() {
        let player = |l| redirect(l, false).map(|r| format!("{}: {}", r.right, r.line));
        for (typed, run) in [
            ("ban Steve 1h x", "ban: soulbans ban Steve 1h x"),
            ("minecraft:ban Steve", "ban: soulbans ban Steve"),
            ("minecraft:kick Boss", "kick: soulbans kick Boss"),
            ("minecraft:pardon Steve", "unban: soulbans pardon Steve"),
            ("pardon Steve", "unban: soulbans pardon Steve"),
            ("kick @a", "kick: soulbans kick @a"),
            ("banlist", "banlist: soulbans banlist"),
            ("banlist players", "banlist: soulbans banlist"),
            ("minecraft:banlist players", "banlist: soulbans banlist"),
            ("banlist ips", "banlist: minecraft:banlist ips"),
        ] {
            assert_eq!(player(typed).as_deref(), Some(run), "{typed}");
        }
        for kept in [
            "minecraft:banlist ips",
            "ban-ip 1.2.3.4",
            "bank",
            "soulbans ban x",
            "",
        ] {
            assert_eq!(redirect(kept, false), None, "{kept}");
        }
    }

    #[test]
    fn the_console_keeps_the_full_names_and_selectors() {
        assert_eq!(redirect("minecraft:ban Steve", true), None);
        let line = |l| redirect(l, true).map(|r| r.line);
        assert_eq!(line("ban Steve").unwrap(), "soulbans ban Steve");
        assert_eq!(line("kick @a").unwrap(), "minecraft:kick @a");
    }

    #[test]
    fn what_could_not_be_given_cannot_be_lifted() {
        let week = Some(604_800);
        assert!(may_lift(1000, Some(1000 + 604_800_000), week));
        assert!(!may_lift(1000, Some(1001 + 604_800_000), week));
        assert!(!may_lift(1000, None, week));
        assert!(may_lift(1000, None, None));
    }

    #[test]
    fn nobody_ends_their_own_punishment() {
        assert!(own_lift(Some(1), 1, false));
        assert!(!own_lift(Some(1), 1, true));
        assert!(!own_lift(Some(1), 2, false));
        assert!(!own_lift(None, 1, false));
    }

    #[test]
    fn chat_commands_are_found_in_every_form() {
        let list = ["msg".to_owned(), "me".to_owned()];
        assert!(is_chat_command("msg Steve hi", &list));
        assert!(is_chat_command("minecraft:MSG Steve hi", &list));
        assert!(is_chat_command("me waves", &list));
        assert!(!is_chat_command("menu", &list));
        assert!(!is_chat_command("home me", &list));
    }
}
