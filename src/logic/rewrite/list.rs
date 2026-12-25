//! A list of the file with new entries. An entry that stays keeps how it is written and its
//! comments: the ones above it and the one at the end of its line.

use toml_edit::{Array, Decor, Value};

/// The indent of a list written over several lines, when none can be taken from it.
const INDENT: &str = "\n    ";

/// An entry of the old list with what belongs to it.
struct Entry {
    value: Value,
    /// From the start of its line to the value: comments above it and the indent.
    above: String,
    /// Between the value and its comma.
    before_comma: String,
    /// The comment at the end of its line.
    behind: String,
}

/// The old list taken apart.
struct Parts {
    /// What stands on the line of the `[`.
    head: String,
    entries: Vec<Entry>,
    /// What stands before the `]`.
    closing: String,
}

fn text_of(raw: Option<&toml_edit::RawString>) -> String {
    raw.and_then(|r| r.as_str()).unwrap_or_default().to_owned()
}

/// The comment on the same line as what stands before `text`, and the rest.
fn split_line(text: &str) -> (&str, &str) {
    match text.find('\n') {
        Some(end) if text[..end].contains('#') => text.split_at(end),
        _ => ("", text),
    }
}

fn parts(old: &Array) -> Parts {
    let mut values: Vec<&Value> = old.iter().collect();
    let prefixes: Vec<String> = values.iter().map(|v| text_of(v.decor().prefix())).collect();
    let mut suffixes: Vec<String> = values.iter().map(|v| text_of(v.decor().suffix())).collect();
    let trailing = old.trailing().as_str().unwrap_or_default().to_owned();
    // Without a comma behind the last entry, its suffix holds what is behind it.
    let mut after_last = trailing.clone();
    if !old.trailing_comma()
        && let Some(last) = suffixes.last_mut()
    {
        after_last = format!("{last}{trailing}");
        last.clear();
    }
    let mut head = String::new();
    let mut entries = Vec::with_capacity(values.len());
    for (index, value) in values.drain(..).enumerate() {
        let prefix = prefixes.get(index).map_or("", String::as_str);
        let above = if index == 0 {
            let (on_bracket, above) = split_line(prefix);
            on_bracket.clone_into(&mut head);
            above
        } else {
            split_line(prefix).1
        };
        let next = prefixes.get(index + 1).unwrap_or(&after_last);
        entries.push(Entry {
            value: value.clone(),
            above: above.to_owned(),
            before_comma: suffixes.get(index).cloned().unwrap_or_default(),
            behind: split_line(next).0.to_owned(),
        });
    }
    let closing = if entries.is_empty() {
        after_last
    } else {
        split_line(&after_last).1.to_owned()
    };
    Parts {
        head,
        entries,
        closing,
    }
}

/// A command may be written with a `/`; the form sends it without.
fn plain(text: &str) -> &str {
    text.trim().trim_start_matches('/')
}

/// Which old entry each new line continues: the same text first, then the one at the same
/// place, which was edited.
fn matches(old: &[Entry], lines: &[String]) -> Vec<Option<usize>> {
    let mut used = vec![false; old.len()];
    let mut found = vec![None; lines.len()];
    let text = |index: usize| old.get(index).and_then(|e| e.value.as_str());
    let same: [&dyn Fn(usize, usize) -> bool; 3] = [
        &|line, index| lines.get(line).map(String::as_str) == text(index),
        &|line, index| lines.get(line).map(|l| plain(l)) == text(index).map(plain),
        &|line, index| line == index,
    ];
    for fits in same {
        for (line, place) in found.iter_mut().enumerate() {
            if place.is_some() {
                continue;
            }
            let free = |&index: &usize| used.get(index) == Some(&false) && fits(line, index);
            if let Some(index) = (0..old.len()).find(free) {
                *place = Some(index);
                if let Some(used) = used.get_mut(index) {
                    *used = true;
                }
            }
        }
    }
    found
}

/// The comments above removed entries, which stay: with the next entry that stays.
fn orphaned(old: &[Entry], found: &[Option<usize>]) -> (Vec<String>, String) {
    let mut above = vec![String::new(); old.len()];
    let mut waiting = String::new();
    for (index, entry) in old.iter().enumerate() {
        if found.contains(&Some(index)) {
            if let Some(at) = above.get_mut(index) {
                *at = std::mem::take(&mut waiting);
            }
        } else if entry.above.contains('#') {
            // Without the indent behind it: what follows brings its own.
            waiting.push_str(entry.above.trim_end());
        }
    }
    (above, waiting)
}

/// `old` with the entries `lines`.
pub fn merged(old: &Array, lines: &[String]) -> Array {
    let parts = parts(old);
    let tall = old.to_string().contains('\n');
    let found = matches(&parts.entries, lines);
    let (orphans, rest) = orphaned(&parts.entries, &found);
    let indent = parts
        .entries
        .last()
        .and_then(|e| e.above.rfind('\n').and_then(|at| e.above.get(at..)))
        .unwrap_or(INDENT);
    let mut new = Array::new();
    let mut behind = parts.head.clone();
    for (place, line) in lines.iter().enumerate() {
        let entry = found.get(place).copied().flatten();
        let orphan = entry
            .and_then(|i| orphans.get(i))
            .map_or("", String::as_str);
        let entry = entry.and_then(|i| parts.entries.get(i));
        let mut value = match entry {
            Some(e) if e.value.as_str().map(plain) == Some(plain(line)) => e.value.clone(),
            _ => Value::from(line.as_str()),
        };
        let above = entry.map_or("", |e| e.above.as_str());
        let prefix = if tall {
            let above = if above.contains('\n') { above } else { indent };
            format!("{behind}{orphan}{above}")
        } else if place == 0 {
            String::new()
        } else {
            " ".to_owned()
        };
        let suffix = entry.map_or("", |e| e.before_comma.as_str());
        *value.decor_mut() = Decor::new(prefix, suffix);
        new.push_formatted(value);
        entry
            .map_or("", |e| e.behind.as_str())
            .clone_into(&mut behind);
    }
    if tall {
        let closing = if parts.closing.contains('\n') {
            parts.closing.clone()
        } else {
            format!("{}\n", parts.closing)
        };
        new.set_trailing(format!("{behind}{rest}{closing}"));
        new.set_trailing_comma(!lines.is_empty());
    } else {
        new.set_trailing(old.trailing().clone());
        new.set_trailing_comma(old.trailing_comma() && !lines.is_empty());
    }
    *new.decor_mut() = old.decor().clone();
    new
}
