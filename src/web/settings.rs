//! `config.toml` as a form of Soul2Web, for `soulbans.admin`.

use soul2web_api::{Label, Saved, Settings, User, Values};
use soulshale_plugin::{Ctx, Result, warn};

use super::check::{apply, check};
use super::form::{form, locked_form, why};
use super::{Visitor, visitor};
use crate::SoulBans;
use crate::actions;
use crate::config::{self, DEFAULT};
use crate::core::lock;
use crate::storage::files;

const NAME: &str = "config.toml";

/// Whether somebody who may see the page may also change the settings.
pub fn may_change(visitor: Visitor) -> bool {
    actions::may(visitor.who, "admin")
}

/// The administrator behind a settings request, if they may change settings.
fn admin(user: &User) -> Option<Visitor> {
    visitor(Some(user), "en_us").ok().filter(|v| may_change(*v))
}

fn read(this: &SoulBans) -> Result<String, String> {
    match files::read_text(&this.core.dir().join(NAME)) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(DEFAULT.to_owned()),
        Err(e) => Err(format!("{NAME} cannot be read: {e}")),
    }
}

pub fn show(this: &SoulBans, _: &Ctx<'_>, user: &User) -> Settings {
    if admin(user).is_none() {
        return locked_form();
    }
    let file = read(this).and_then(|text| config::file(&text));
    match file {
        Ok(file) => form(this.core.texts().languages(), &file),
        Err(e) => {
            warn!("the settings cannot be shown: {e}");
            Settings::new().section("config.toml").description(
                Label::from("The file cannot be read; the server log says why.")
                    .de("Die Datei kann nicht gelesen werden; das Server-Log sagt, warum."),
            )
        }
    }
}

/// Writes the changes and reads them in; wrong values are named per field. `Err`: why the
/// file could not be changed.
fn write(this: &SoulBans, values: &Values) -> Result<Saved, String> {
    // Held for reading and writing only: two saves must not undo each other.
    let guard = lock(&this.web.editing);
    let text = read(this)?;
    let file = config::file(&text)?;
    let changes = match check(values, &file) {
        Ok(changes) => changes,
        Err(wrong) => {
            let refused = wrong
                .iter()
                .fold(Saved::done(), |saved, (key, e)| saved.error(*key, why(e)));
            return Ok(refused);
        }
    };
    let text = apply(&text, &changes)?;
    files::replace(&this.core.dir().join(NAME), text)
        .map_err(|e| format!("{NAME} cannot be written: {e}"))?;
    drop(guard);
    let problems = this.core.reload();
    for problem in &problems {
        warn!("{problem}");
    }
    Ok(match problems.first() {
        Some(problem) => Saved::done().message(problem.as_str()),
        None => Saved::done(),
    })
}

/// What the form says when the file could not be changed. Soul2Web only takes it for a
/// refusal with a field to mark.
fn not_saved(values: &Values) -> Saved {
    let field = values.0.keys().next().map_or("language", String::as_str);
    Saved::invalid(field, Label::from("Not saved.").de("Nicht gespeichert.")).message(
        Label::from("config.toml could not be saved; nothing was changed. The server log says why.")
            .de("config.toml ließ sich nicht speichern; nichts wurde geändert. Das Server-Log sagt, warum."),
    )
}

pub fn save(this: &SoulBans, _: &Ctx<'_>, user: &User, values: &Values) -> Result<Saved> {
    if admin(user).is_none() {
        return Ok(Saved::done().error(
            "language",
            Label::from("Only soulbans.admin, in the game.").de("Nur soulbans.admin, im Spiel."),
        ));
    }
    Ok(write(this, values).unwrap_or_else(|why| {
        warn!("{why}");
        not_saved(values)
    }))
}
