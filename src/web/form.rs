//! The fields of the form, in English and German.

use soul2web_api::{Field, Label, Settings};

use crate::config::File;
use crate::logic::edit::{self, Wrong};

/// The longest value of one setting line.
const MAX_LINE: u32 = 200;

fn text(key: &str, en: &str, de: &str, value: &str) -> Field {
    Field::text(key, Label::from(en).de(de))
        .max_length(MAX_LINE)
        .required()
        .value(value)
}

fn toggle(key: &str, en: &str, de: &str, value: bool) -> Field {
    Field::toggle(key, Label::from(en).de(de)).value(value)
}

fn list(key: &str, en: &str, de: &str, value: &[String]) -> Field {
    Field::list(key, Label::from(en).de(de))
        .max_length(MAX_LINE)
        .value(value.to_vec())
}

fn durations(form: Settings, file: &File) -> Settings {
    form.section(Label::from("Limits").de("Grenzen"))
        .description(
            Label::from("Durations are written as 30s, 10m, 2h, 7d, 2w or 1d12h.")
                .de("Dauern schreibt man als 30s, 10m, 2h, 7d, 2w oder 1d12h."),
        )
        .field(text(
            "moderator-max-duration",
            "Longest punishment without soulbans.unlimited",
            "Längste Strafe ohne soulbans.unlimited",
            &file.moderator_max_duration,
        ))
        .field(text(
            "timeout-max",
            "Longest timeout for anyone",
            "Längstes Timeout überhaupt",
            &file.timeout_max,
        ))
        .field(
            text(
                "warning-expiry",
                "Warnings stop counting after",
                "Verwarnungen zählen nicht mehr nach",
                &file.warning_expiry,
            )
            .help(Label::from("\"never\" keeps them.").de("\"never\" behält sie.")),
        )
        .field(
            text(
                "warning-interval",
                "Shortest time between two warnings of a player",
                "Mindestabstand zwischen zwei Verwarnungen eines Spielers",
                &file.warning_interval,
            )
            .help(Label::from("\"off\" for none.").de("\"off\" für keinen.")),
        )
}

fn silence(form: Settings, file: &File) -> Settings {
    form.section(Label::from("Silenced players").de("Stummgeschaltete Spieler"))
        .field(
            list(
                "muted-commands",
                "Blocked commands",
                "Gesperrte Befehle",
                &file.muted_commands,
            )
            .help(Label::from("One per line, without /.").de("Eine pro Zeile, ohne /.")),
        )
        .field(toggle(
            "muted-signs",
            "Block signs",
            "Schilder sperren",
            file.muted_signs,
        ))
        .field(toggle(
            "muted-books",
            "Block books",
            "Bücher sperren",
            file.muted_books,
        ))
        .field(toggle(
            "muted-anvils",
            "Block renaming on anvils",
            "Umbenennen am Amboss sperren",
            file.muted_anvils,
        ))
}

fn choices(form: Settings, file: &File) -> Settings {
    let lines: Vec<String> = file.steps().iter().map(edit::step_line).collect();
    form.section(Label::from("Warning steps").de("Stufen bei Verwarnungen"))
        .field(
            list("escalation", "Steps", "Stufen", &lines).help(
                Label::from(
                    "One per line: warnings, action (kick, timeout, mute, ban) and, except for \
                     kick, a duration, such as \"3 timeout 1h\" or \"5 ban perm\". Empty switches \
                     the steps off. Whoever may warn can reach every step.",
                )
                .de(
                    "Eine pro Zeile: Anzahl, Aktion (kick, timeout, mute, ban) und, außer bei \
                     kick, eine Dauer, z. B. \"3 timeout 1h\" oder \"5 ban perm\". Leer schaltet \
                     die Stufen ab. Wer verwarnen darf, erreicht jede Stufe.",
                ),
            ),
        )
        .section(Label::from("Choices of the menu and this page").de("Auswahl in Menü und Seite"))
        .description(Label::from("One per line.").de("Eine pro Zeile."))
        .field(list(
            "menu.timeouts",
            "Timeout durations",
            "Dauern für Timeouts",
            &file.menu.timeouts,
        ))
        .field(list(
            "menu.mutes",
            "Chat ban durations (perm for permanent)",
            "Dauern für Chatsperren (perm = dauerhaft)",
            &file.menu.mutes,
        ))
        .field(list(
            "menu.bans",
            "Ban durations (perm for permanent)",
            "Dauern für Banns (perm = dauerhaft)",
            &file.menu.bans,
        ))
        .field(list(
            "menu.reasons",
            "Reasons",
            "Gründe",
            &file.menu.reasons,
        ))
}

/// The form of a file, with the languages there are to choose from.
pub fn form(mut languages: Vec<String>, file: &File) -> Settings {
    let current = file.language.to_lowercase();
    if !languages.contains(&current) {
        languages.push(current.clone());
    }
    let language = languages.iter().fold(
        Field::choice("language", Label::from("Language").de("Sprache"))
            .help(
                Label::from("For the console and players whose language has no file in lang/.")
                    .de("Für die Konsole und Spieler, deren Sprache keine Datei in lang/ hat."),
            )
            .value(current.as_str()),
        |field, language| field.option(language.as_str(), language.as_str()),
    );
    let general = Settings::new()
        .section(Label::from("General").de("Allgemein"))
        .field(language)
        .field(toggle("sounds", "Sounds", "Töne", file.sounds))
        .field(toggle(
            "titles",
            "Titles for warned and silenced players",
            "Titel für verwarnte und stummgeschaltete Spieler",
            file.titles,
        ));
    choices(silence(durations(general, file), file), file)
}

/// What somebody who may not change anything sees.
pub fn locked_form() -> Settings {
    Settings::new()
        .section(Label::from("Settings").de("Einstellungen"))
        .description(
            Label::from("Only players with soulbans.admin, while in the game, change these.")
                .de("Nur Spieler mit soulbans.admin ändern diese, solange sie im Spiel sind."),
        )
}

/// The text of a refused value.
pub fn why(wrong: &Wrong) -> Label {
    match wrong {
        Wrong::Duration => {
            Label::from("Not a duration, such as 30m or 7d.").de("Keine Dauer, z. B. 30m oder 7d.")
        }
        Wrong::Timeout => {
            Label::from("Longer than the longest timeout.").de("Länger als das längste Timeout.")
        }
        Wrong::Command => Label::from("A command is one word.").de("Ein Befehl ist ein Wort."),
        Wrong::Step(line) => {
            Label::from(format!("Not a warning step: {line}")).de(format!("Keine Stufe: {line}"))
        }
        Wrong::LongStep(line) => Label::from(format!("Longer than the longest timeout: {line}"))
            .de(format!("Länger als das längste Timeout: {line}")),
        Wrong::TooMany(most) => {
            Label::from(format!("At most {most} lines.")).de(format!("Höchstens {most} Zeilen."))
        }
        Wrong::Reason => Label::from("A reason is a short line of plain text.")
            .de("Ein Grund ist eine kurze Zeile Text."),
    }
}
