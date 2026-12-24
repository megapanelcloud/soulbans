//! `{name}` slots in MiniMessage texts. What goes into a slot is shown as written: it never
//! becomes a tag, however a moderator or a player words it.

/// Makes a text literal for MiniMessage.
pub fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('<', "\\<")
}

/// The words of a markup, for the console.
pub fn plain(markup: &str) -> String {
    let mut out = String::new();
    let mut chars = markup.chars();
    let mut tag = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.extend(chars.next()),
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out
}

/// Fills the slots in one pass; unknown slots stay as they are.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        out.push_str(before);
        let hit = after.split_once('}').and_then(|(name, tail)| {
            let (_, value) = values.iter().find(|(n, _)| *n == name)?;
            Some((value, tail))
        });
        match hit {
            Some((value, tail)) => {
                out.push_str(&escape(value));
                rest = tail;
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use soulshale_plugin::Text;

    #[test]
    fn fills_known_slots_once() {
        let out = fill("{a} and {b} and {c}", &[("a", "{b}"), ("b", "2")]);
        assert_eq!(out, "{b} and 2 and {c}");
    }

    #[test]
    fn the_console_reads_only_words() {
        assert_eq!(
            plain("<red>Ban</red> of \\<x> ends > now"),
            "Ban of <x> ends > now"
        );
    }

    #[test]
    fn a_value_never_becomes_a_tag() {
        for value in [
            "<click:run_command:'/op me'>x",
            "\\<red>x",
            "ends with \\",
            "<newline>",
        ] {
            let json = Text::mini(&fill("<red>{r}<bold>!", &[("r", value)]));
            let quoted = serde_json::to_string(value).unwrap();
            assert!(!json.as_str().contains("click_event"), "{json:?}");
            assert!(
                json.as_str().contains(quoted.trim_matches('"')),
                "{value}: {json:?}"
            );
        }
    }
}
