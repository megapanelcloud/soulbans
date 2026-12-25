//! The warning steps of the file. A step that stays keeps its block: the comments and whatever
//! keys somebody added to it.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, value};

use super::{put, read};
use crate::logic::edit::{StepText, action_word};
use crate::logic::rules::Escalation;

/// What a block says, for finding the one a step continues.
#[derive(PartialEq)]
struct Said {
    warnings: Option<i64>,
    action: String,
    duration: String,
}

fn word(table: &Table, key: &str) -> String {
    table
        .get(key)
        .and_then(Item::as_str)
        .unwrap_or_default()
        .to_lowercase()
}

fn said(table: &Table) -> Said {
    let action = word(table, "action");
    let duration = if action == action_word(Escalation::Kick) {
        String::new()
    } else {
        word(table, "duration")
    };
    Said {
        warnings: table.get("warnings").and_then(Item::as_integer),
        action,
        duration,
    }
}

fn wanted(step: &StepText) -> Result<Said, String> {
    let duration = match step.action {
        Escalation::Kick => String::new(),
        _ => step.duration.to_lowercase(),
    };
    Ok(Said {
        warnings: Some(i64::try_from(step.warnings).map_err(|e| e.to_string())?),
        action: action_word(step.action).to_owned(),
        duration,
    })
}

/// Which old block each new step continues: an unchanged one first, then one of the same number
/// of warnings, then one with the same punishment, then the one at the same place.
fn matches(old: &[Said], new: &[Said]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; new.len()];
    let fits: [fn(&Said, &Said, bool) -> bool; 4] = [
        |a, b, _| a == b,
        |a, b, _| a.warnings == b.warnings,
        |a, b, _| a.action == b.action && a.duration == b.duration,
        |_, _, same_place| same_place,
    ];
    for fits in fits {
        for (step, wanted) in new.iter().enumerate() {
            if found.get(step).is_some_and(Option::is_some) {
                continue;
            }
            let free = old.iter().enumerate().find(|(index, block)| {
                !found.contains(&Some(*index)) && fits(block, wanted, *index == step)
            });
            if let (Some((index, _)), Some(place)) = (free, found.get_mut(step)) {
                *place = Some(index);
            }
        }
    }
    found
}

/// The block of a step, made from the one it continues.
fn block(before: Option<&Table>, step: &Said) -> Table {
    let mut table = before.cloned().unwrap_or_default();
    let old = before.map(said);
    let changed = |same: fn(&Said, &Said) -> bool| old.as_ref().is_none_or(|old| !same(old, step));
    if changed(|a, b| a.warnings == b.warnings)
        && let Some(warnings) = step.warnings
    {
        put(
            table.entry("warnings").or_insert(Item::None),
            value(warnings),
        );
    }
    if changed(|a, b| a.action == b.action) {
        put(
            table.entry("action").or_insert(Item::None),
            value(&step.action),
        );
    }
    if step.action == action_word(Escalation::Kick) {
        table.remove("duration");
    } else if changed(|a, b| a.duration == b.duration) {
        put(
            table.entry("duration").or_insert(Item::None),
            value(&step.duration),
        );
    }
    table
}

fn prefix(table: &Table) -> &str {
    table
        .decor()
        .prefix()
        .and_then(|p| p.as_str())
        .unwrap_or_default()
}

/// Puts a block and the tables below it (`[escalation.x]`) in one place, so that they are
/// written right after their own step.
fn put_at(table: &mut Table, position: Option<isize>) {
    table.set_position(position);
    for (_, item) in table.iter_mut() {
        match item {
            Item::Table(inner) => put_at(inner, position),
            Item::ArrayOfTables(all) => all.iter_mut().for_each(|t| put_at(t, position)),
            _ => {}
        }
    }
}

/// The new blocks, and the comments above removed ones that have no block left to go to.
///
/// What stands above the first block is the heading of all steps and stays at the top. A
/// comment above a removed block stays above the next one.
fn blocks(old: &[Table], steps: &[Said]) -> (Vec<Table>, String) {
    let heard: Vec<Said> = old.iter().map(said).collect();
    let found = matches(&heard, steps);
    let mut above: Vec<String> = old.iter().map(|t| prefix(t).to_owned()).collect();
    let heading = above.first_mut().map(std::mem::take).unwrap_or_default();
    let mut waiting = String::new();
    for (index, text) in above.iter_mut().enumerate() {
        if found.contains(&Some(index)) {
            let own = std::mem::take(text);
            *text = format!("{}{own}", std::mem::take(&mut waiting));
        } else if text.contains('#') {
            waiting.push_str(text);
        }
    }
    let position = old.first().and_then(Table::position);
    let mut tables: Vec<Table> = Vec::with_capacity(steps.len());
    for (place, step) in steps.iter().enumerate() {
        let index = found.get(place).copied().flatten();
        let mut table = block(index.and_then(|i| old.get(i)), step);
        let own = index.and_then(|i| above.get(i)).map_or("", String::as_str);
        let text = match (place, own.contains('#')) {
            (0, true) => format!("{heading}{own}"),
            (0, false) if !heading.is_empty() => heading.clone(),
            (_, true) => own.to_owned(),
            (_, false) => "\n".to_owned(),
        };
        table.decor_mut().set_prefix(text);
        put_at(&mut table, position);
        tables.push(table);
    }
    if tables.is_empty() {
        waiting = format!("{heading}{waiting}");
    }
    (tables, waiting)
}

/// Puts comments before what follows the steps.
fn keep(doc: &mut DocumentMut, comments: &str) {
    if !comments.contains('#') {
        return;
    }
    match doc.get_mut("menu").and_then(Item::as_table_mut) {
        Some(menu) => {
            let joined = format!("{comments}{}", prefix(menu));
            menu.decor_mut().set_prefix(joined);
        }
        None => {
            let after = doc.trailing().as_str().unwrap_or_default();
            let joined = format!("{after}{comments}");
            doc.set_trailing(joined);
        }
    }
}

/// The file with these warning steps.
pub fn set_steps(text: &str, steps: &[StepText]) -> Result<String, String> {
    let mut doc = read(text)?;
    let old: Vec<Table> = match doc.get("escalation") {
        Some(Item::ArrayOfTables(tables)) => tables.iter().cloned().collect(),
        _ => Vec::new(),
    };
    let steps: Vec<Said> = steps.iter().map(wanted).collect::<Result<_, _>>()?;
    let (tables, left) = blocks(&old, &steps);
    doc.remove("escalation");
    keep(&mut doc, &left);
    if !tables.is_empty() {
        let mut array = ArrayOfTables::new();
        for table in tables {
            array.push(table);
        }
        doc.insert("escalation", Item::ArrayOfTables(array));
    }
    Ok(doc.to_string())
}
