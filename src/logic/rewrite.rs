//! Changing single settings in the text of `config.toml`. What did not change stays as it is:
//! comments, entries of lists, warning steps with the keys somebody added, line ends.

mod list;
mod steps;

use toml_edit::{DocumentMut, Item, Table, value};

use super::edit::Setting;

pub use steps::set_steps;

/// Runs `edit` on the text with `\n` line ends and gives the result those of the file.
pub fn keeping_line_ends(
    text: &str,
    edit: impl FnOnce(&str) -> Result<String, String>,
) -> Result<String, String> {
    if !text.contains("\r\n") {
        return edit(text);
    }
    Ok(edit(&text.replace("\r\n", "\n"))?.replace('\n', "\r\n"))
}

/// The file with a value of `key` (`menu.bans` is `bans` of `[menu]`) set.
pub fn set(text: &str, key: &str, setting: &Setting) -> Result<String, String> {
    let mut doc = read(text)?;
    match key.split_once('.') {
        Some((table, key)) => {
            let table = doc
                .entry(table)
                .or_insert_with(|| Item::Table(Table::new()))
                .as_table_like_mut()
                .ok_or_else(|| format!("{table} is not a table"))?;
            write(table.entry(key).or_insert(Item::None), setting);
        }
        None => write(doc.entry(key).or_insert(Item::None), setting),
    }
    Ok(doc.to_string())
}

fn write(at: &mut Item, setting: &Setting) {
    match setting {
        Setting::Toggle(on) => put(at, value(*on)),
        Setting::Text(text) => put(at, value(text)),
        Setting::List(lines) => match at.as_array() {
            Some(old) => put(at, value(list::merged(old, lines))),
            None => put(at, value(toml_edit::Array::from_iter(lines.iter()))),
        },
    }
}

/// Puts a value in place of another one and keeps the comments around it.
fn put(at: &mut Item, mut new: Item) {
    if let (Some(old), Some(new)) = (at.as_value(), new.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    *at = new;
}

fn read(text: &str) -> Result<DocumentMut, String> {
    text.parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())
}

#[cfg(test)]
mod tests;
