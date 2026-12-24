//! Sounds and titles, each with its switch in the settings. They only add to a message that is
//! sent anyway, so one that cannot be shown is just logged.

use soulshale_plugin::abi::players::sound_source;
use soulshale_plugin::{Player, Uuid, warn};

use crate::core::Core;

#[derive(Clone, Copy, Debug)]
pub enum Cue {
    /// A button of the menu.
    Click,
    /// A moderator's action was carried out.
    Done,
    /// Nothing happened.
    Refused,
    /// The reader was warned or silenced.
    Punished,
    /// The reader may chat again.
    Lifted,
}

impl Cue {
    /// Sound, volume and pitch.
    fn sound(self) -> (&'static str, f32, f32) {
        match self {
            Cue::Click => ("minecraft:ui.button.click", 0.3, 1.0),
            Cue::Done => ("minecraft:block.note_block.chime", 0.7, 1.4),
            Cue::Refused => ("minecraft:block.note_block.bass", 0.7, 0.8),
            Cue::Punished => ("minecraft:block.note_block.bell", 1.0, 0.6),
            Cue::Lifted => ("minecraft:entity.experience_orb.pickup", 0.7, 1.0),
        }
    }
}

impl Core {
    /// Plays a sound for a player; the console hears nothing.
    pub fn cue(&self, reader: Option<Uuid>, cue: Cue) {
        let Some(reader) = reader.filter(|_| self.settings().sounds) else {
            return;
        };
        let player = Player::new(reader);
        let (name, volume, pitch) = cue.sound();
        let played = player
            .position()
            .and_then(|at| player.sound(name, sound_source::MASTER, at.pos, volume, pitch));
        if let Err(e) = played {
            warn!("a sound cannot be played: {e}");
        }
    }

    /// Shows the title of `key` with the reason below it; an empty text shows none.
    pub fn headline(&self, reader: Uuid, key: &str, reason: &str) {
        if !self.settings().titles {
            return;
        }
        let title = self.markup(Some(reader), key, &[]);
        if title.is_empty() {
            return;
        }
        let below = self.text(Some(reader), "title.reason", &[("reason", reason)]);
        let title = soulshale_plugin::Text::mini(&title);
        if let Err(e) = Player::new(reader).title(&title, &below, 10, 60, 15) {
            warn!("a title cannot be shown: {e}");
        }
    }
}
