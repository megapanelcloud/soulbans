use super::*;
use crate::config;
use crate::logic::edit::StepText;
use crate::logic::rules::Escalation;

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

fn list(text: &str, key: &str, lines: &[&str]) -> String {
    let lines = lines.iter().map(|&s| s.to_owned()).collect();
    set(text, key, &Setting::List(lines)).unwrap()
}

#[test]
fn a_change_keeps_every_comment_and_the_rest() {
    let shipped = config::DEFAULT;
    let text = set(shipped, "timeout-max", &Setting::Text("2d".into())).unwrap();
    let text = set(&text, "sounds", &Setting::Toggle(false)).unwrap();
    let text = list(&text, "menu.reasons", &["Spam", "Say \"no\""]);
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
    let text = list("# mine\n", "menu.bans", &["1d"]);
    let text = set(&text, "titles", &Setting::Toggle(false)).unwrap();
    let (settings, problems) = config::read(&text).unwrap();
    assert!(problems.is_empty(), "{text} {problems:?}");
    assert_eq!(settings.bans.len(), 1);
    assert!(!settings.titles && text.contains("# mine"), "{text}");
}

const LIST: &str = "muted-commands = [ # all of them
    # private messages
    \"msg\", # the usual one
    'tell',
    # signs
    \"/lockblock\", # LockBlock
    \"lb\", # short
]
";

#[test]
fn entries_of_a_list_keep_their_comments() {
    // Nothing but the order of the calls changes nothing.
    assert_eq!(
        list(LIST, "muted-commands", &["msg", "tell", "lockblock", "lb"]),
        LIST
    );
    let added = list(
        LIST,
        "muted-commands",
        &["msg", "tell", "w", "lockblock", "lb"],
    );
    assert_eq!(
        added,
        LIST.replace("'tell',\n", "'tell',\n    \"w\",\n"),
        "{added}"
    );
    // A removed entry takes the comment on its line; the one above it stays.
    let removed = list(LIST, "muted-commands", &["msg", "tell", "lb"]);
    assert_eq!(
        removed,
        LIST.replace("    \"/lockblock\", # LockBlock\n", ""),
        "{removed}"
    );
    let edited = list(
        LIST,
        "muted-commands",
        &["msg", "whisper", "lockblock", "lb"],
    );
    assert_eq!(edited, LIST.replace("'tell'", "\"whisper\""), "{edited}");
    let none = list(LIST, "muted-commands", &[]);
    assert!(
        none.contains("# private messages") && none.contains("# signs"),
        "{none}"
    );
    assert!(
        config::read(&none).unwrap().0.muted_commands.is_empty(),
        "{none}"
    );
}

#[test]
fn a_list_without_a_comma_at_the_end_or_on_one_line_stays_readable() {
    let open = "muted-commands = [\n  \"a\",\n  \"b\" # second\n]\n";
    let text = list(open, "muted-commands", &["a", "b", "c"]);
    assert_eq!(
        text,
        "muted-commands = [\n  \"a\",\n  \"b\", # second\n  \"c\",\n]\n"
    );
    let line = "muted-commands = [\"a\", \"b\"] # mine\n";
    assert_eq!(
        list(line, "muted-commands", &["b", "c"]),
        "muted-commands = [\"b\", \"c\"] # mine\n"
    );
}

const STEPS: &str = "timeout-max = \"7d\"

# The steps.
[[escalation]]
warnings = 3 # three strikes
action = \"timeout\"
duration = \"1h\"
note = \"mine\"

# Enough is enough.
[[escalation]]
warnings = 5 # five
action = \"ban\"
duration = \"1d\" # one day

[menu]
bans = [\"1d\"]
";

#[test]
fn a_step_that_stays_keeps_its_block() {
    let three = step(3, Escalation::Timeout, "1h");
    let five = step(5, Escalation::Ban, "1d");
    let same = set_steps(STEPS, &[three.clone(), five.clone()]).unwrap();
    assert_eq!(same, STEPS);

    let kick = step(2, Escalation::Kick, "");
    let added = set_steps(STEPS, &[three.clone(), five.clone(), kick.clone()]).unwrap();
    let block = "\n[[escalation]]\nwarnings = 2\naction = \"kick\"\n";
    assert_eq!(
        added,
        STEPS.replace("# one day\n", &format!("# one day\n{block}")),
        "{added}"
    );
    // A new first step goes under the heading.
    let first = set_steps(STEPS, &[kick, three.clone(), five.clone()]).unwrap();
    assert!(
        first.contains("# The steps.\n[[escalation]]\nwarnings = 2\n"),
        "{first}"
    );
    assert!(
        first.contains("\n\n[[escalation]]\nwarnings = 3 # three strikes\n"),
        "{first}"
    );
    assert!(first.contains("# Enough is enough.\n[[escalation]]\nwarnings = 5 # five\n"));

    let longer = step(5, Escalation::Ban, "7d");
    let changed = set_steps(STEPS, &[three.clone(), longer]).unwrap();
    assert_eq!(
        changed,
        STEPS.replace("\"1d\" # one day", "\"7d\" # one day")
    );
    let moved = step(4, Escalation::Timeout, "1h");
    let changed = set_steps(STEPS, &[moved, five]).unwrap();
    assert_eq!(changed, STEPS.replace("warnings = 3", "warnings = 4"));
}

#[test]
fn tables_below_a_step_stay_with_it() {
    let own = "note = \"mine\"\n\n[escalation.extra]\nwhy = \"spam\"\n";
    let text = STEPS.replace("note = \"mine\"\n", own);
    let three = step(3, Escalation::Timeout, "1h");
    let five = step(5, Escalation::Ban, "1d");
    let same = set_steps(&text, &[three.clone(), five.clone()]).unwrap();
    assert_eq!(same, text);
    let kick = step(2, Escalation::Kick, "");
    let added = set_steps(&text, &[kick, three, five]).unwrap();
    let after = added.split("warnings = 3").nth(1).unwrap();
    let block = after.split("[[escalation]]").next().unwrap();
    assert!(
        block.contains("[escalation.extra]\nwhy = \"spam\""),
        "{added}"
    );
}

#[test]
fn removed_steps_leave_the_comments_above_them() {
    let three = step(3, Escalation::Timeout, "1h");
    let five = step(5, Escalation::Ban, "1d");
    let without_first = set_steps(STEPS, &[five]).unwrap();
    assert_eq!(
        comments(&without_first),
        ["# The steps.", "# Enough is enough."],
        "{without_first}"
    );
    assert!(without_first.contains("warnings = 5 # five") && !without_first.contains("note"));
    let without_second = set_steps(STEPS, &[three]).unwrap();
    assert_eq!(
        comments(&without_second),
        comments(STEPS),
        "{without_second}"
    );
    assert!(without_second.contains("note = \"mine\""));
    let none = set_steps(STEPS, &[]).unwrap();
    assert_eq!(comments(&none), comments(STEPS), "{none}");
    assert!(config::read(&none).unwrap().0.escalation.is_empty());
}

#[test]
fn warning_steps_of_the_shipped_file_can_be_changed_and_removed() {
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
fn windows_line_ends_stay() {
    let windows = STEPS.replace('\n', "\r\n");
    let text = keeping_line_ends(&windows, |text| {
        set_steps(text, &[step(5, Escalation::Ban, "1d")])
    })
    .unwrap();
    assert_eq!(
        text.matches('\n').count(),
        text.matches("\r\n").count(),
        "{text:?}"
    );
    assert!(text.contains("# Enough is enough.\r\n"), "{text:?}");
}

#[test]
fn a_byte_order_mark_and_mixed_line_ends_stay() {
    let text = "\u{feff}a = 1\r\nb = 2\nc = 3\r\n";
    let saved = keeping_line_ends(text, |plain| {
        assert_eq!(plain, "a = 1\nb = 2\nc = 3\n");
        set(plain, "a", &Setting::Text("x".to_owned()))
    })
    .unwrap();
    assert_eq!(saved, "\u{feff}a = \"x\"\r\nb = 2\nc = 3\r\n");
    assert!(config::read(&saved).is_ok());
}

#[test]
fn tables_below_two_steps_stay_when_one_goes_and_the_order_changes() {
    let steps = "[[escalation]]\nwarnings = 3\naction = \"timeout\"\nduration = \"1h\"\n\n\
                 [escalation.a]\nk = 1\n\n[[escalation]]\nwarnings = 5\naction = \"ban\"\n\
                 duration = \"1d\"\n\n[escalation.b]\nk = 2\n\n[menu]\nbans = [\"1d\"]\n";
    let three = step(3, Escalation::Timeout, "1h");
    let five = step(5, Escalation::Ban, "1d");
    for new in [
        vec![five.clone(), three.clone()],
        vec![five.clone()],
        vec![three.clone(), step(4, Escalation::Kick, ""), five.clone()],
    ] {
        let saved = set_steps(steps, &new).unwrap();
        let read: toml::Table = toml::from_str(&saved).unwrap();
        let blocks = read["escalation"].as_array().unwrap();
        assert_eq!(blocks.len(), new.len(), "{saved}");
        for block in blocks {
            let warnings = block["warnings"].as_integer().unwrap();
            let own = |name| block.get(name).is_some();
            assert_eq!(
                (own("a"), own("b")),
                (warnings == 3, warnings == 5),
                "{saved}"
            );
        }
    }
}
