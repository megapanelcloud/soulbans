//! What a moderator sees and may choose, the same for the menu and the web page.

use soulshale_plugin::{Player, Result, Uuid};

use super::{Target, may, node};
use crate::core::{Core, now};
use crate::logic::book::{Kind, Punishment};

/// Which players a list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    Online,
    Banned,
    Silenced,
}

/// The punishments in the order they are offered.
pub const PUNISHMENTS: [Kind; 5] = [
    Kind::Ban,
    Kind::Mute,
    Kind::Timeout,
    Kind::Warning,
    Kind::Kick,
];

/// Why a punishment cannot be given now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Locked {
    Own,
    Offline,
    Already,
}

/// What a moderator may know about a player at a glance.
#[derive(Debug, Default)]
pub struct Standing {
    /// Seconds left; none inside for a permanent one.
    pub banned: Option<Option<u64>>,
    pub silenced: Option<Option<u64>>,
    pub warnings: usize,
}

/// The longest a reader can punish for.
#[derive(Debug, PartialEq, Eq)]
pub struct Limit {
    pub seconds: u64,
    /// It is the longest timeout for anyone, not only the reader's.
    pub for_anyone: bool,
}

/// The ban list and who is silenced are records: they are shown with the same rights as the
/// commands.
pub fn may_list(viewer: Option<Uuid>, filter: Filter) -> bool {
    let right = match filter {
        Filter::Online => return true,
        Filter::Banned => "banlist",
        Filter::Silenced => "history",
    };
    may(viewer, right)
}

/// The players a filter lists, by name.
pub fn listed(core: &Core, viewer: Option<Uuid>, filter: Filter) -> Result<Vec<Target>> {
    let at = now();
    let mut all: Vec<Target> = match filter {
        Filter::Online => Player::online()?
            .into_iter()
            .filter_map(|p| {
                let name = p.name().ok()?;
                Some(Target {
                    uuid: p.uuid(),
                    name,
                })
            })
            .collect(),
        Filter::Banned | Filter::Silenced if !may_list(viewer, filter) => Vec::new(),
        Filter::Banned | Filter::Silenced => {
            let book = core.book();
            let kinds: &[Kind] = if filter == Filter::Banned {
                &[Kind::Ban]
            } else {
                &[Kind::Mute, Kind::Timeout]
            };
            book.players()
                .filter(|&id| kinds.iter().any(|&k| book.longest(id, k, at).is_some()))
                .map(|id| Target {
                    uuid: Uuid::from_u128(id),
                    name: book.name(id).unwrap_or_default().to_owned(),
                })
                .collect()
        }
    };
    all.sort_by_key(|t| t.name.to_lowercase());
    Ok(all)
}

/// What is in force for a player, as far as the reader may know it.
pub fn standing(core: &Core, viewer: Option<Uuid>, player: Uuid) -> Standing {
    let at = now();
    let (banned, silenced, warnings) = {
        let book = core.book();
        let id = player.to_u128();
        (
            book.longest(id, Kind::Ban, at).map(|p| p.seconds_left(at)),
            book.silence(id, at).map(|p| p.seconds_left(at)),
            book.warnings(id, at),
        )
    };
    let history = may(viewer, "history");
    Standing {
        banned: banned.filter(|_| history || may_list(viewer, Filter::Banned)),
        silenced: silenced.filter(|_| history),
        warnings: if history { warnings } else { 0 },
    }
}

fn timed(kind: Kind) -> bool {
    matches!(kind, Kind::Ban | Kind::Timeout | Kind::Mute)
}

/// Why a punishment cannot be given now, where the reader may know it. The action itself
/// refuses all the same.
pub fn locked(
    core: &Core,
    viewer: Option<Uuid>,
    target: &Target,
    kind: Kind,
    online: bool,
) -> Option<Locked> {
    let uuid = target.uuid.to_u128();
    if viewer.is_some_and(|v| v.to_u128() == uuid) {
        return Some(Locked::Own);
    }
    if kind == Kind::Kick {
        return (!online).then_some(Locked::Offline);
    }
    let listed = kind == Kind::Ban && may_list(viewer, Filter::Banned);
    let told = listed || may(viewer, "history");
    let in_force = timed(kind) && core.book().longest(uuid, kind, now()).is_some();
    (told && in_force).then_some(Locked::Already)
}

/// The kinds in force on a player that the reader may lift.
pub fn lifts(core: &Core, viewer: Option<Uuid>, target: &Target) -> Vec<Kind> {
    let id = target.uuid.to_u128();
    PUNISHMENTS
        .into_iter()
        .filter(|&kind| {
            let in_force = core.book().longest(id, kind, now()).is_some();
            in_force && may(viewer, &format!("un{}", node(kind)))
        })
        .collect()
}

/// Whether an entry of a history offers to be lifted.
pub fn liftable(viewer: Option<Uuid>, p: &Punishment) -> bool {
    p.is_active(now()) && may(viewer, &format!("un{}", node(p.kind)))
}

/// Up to when the reader can go with a kind, where there is a limit.
pub fn limit(core: &Core, viewer: Option<Uuid>, kind: Kind) -> Option<Limit> {
    let settings = core.settings();
    let own = (!may(viewer, "unlimited")).then_some(settings.moderator_max);
    match kind {
        Kind::Timeout if own.is_none_or(|own| own >= settings.timeout_max) => Some(Limit {
            seconds: settings.timeout_max,
            for_anyone: true,
        }),
        _ => own.map(|seconds| Limit {
            seconds,
            for_anyone: false,
        }),
    }
}

/// The players the reader may not see; the console sees all.
pub fn hidden_from(viewer: Option<Uuid>) -> Vec<u128> {
    let Some(viewer) = viewer else {
        return Vec::new();
    };
    let hidden = Player::new(viewer).hidden().unwrap_or_else(|e| {
        soulshale_plugin::warn!("who is hidden cannot be read: {e}");
        Player::online()
            .unwrap_or_default()
            .iter()
            .map(Player::uuid)
            .collect()
    });
    hidden.into_iter().map(Uuid::to_u128).collect()
}
