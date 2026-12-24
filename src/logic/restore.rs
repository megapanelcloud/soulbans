//! Punishments known from elsewhere, from memory or from a lockdown's records, put back into a
//! book that may lack them. Nothing in the book is overwritten.

use super::book::{Book, Entry, Punishment};

/// Whether two are the same punishment, whatever their ids and what happened to them since.
fn same(a: &Punishment, b: &Punishment) -> bool {
    (a.kind, a.at, a.until, &a.reason) == (b.kind, b.at, b.until, &b.reason)
}

/// Adds what the book lacks: punishments, lifts and read warnings. One whose id is taken by
/// another gets a new one. Returns the entries to write down.
pub fn restore(book: &mut Book, punishments: &[Punishment]) -> Vec<Entry> {
    let mut punishments: Vec<&Punishment> = punishments.iter().collect();
    punishments.sort_by_key(|p| p.id);
    // New ids go above all that are still to come.
    let highest = punishments.last().map_or(0, |p| p.id);
    let mut entries = Vec::new();
    for p in punishments {
        let found = book.history(p.target).iter().find(|q| same(p, q));
        let new = match found.map(|q| (q.id, q.lifted.is_none(), q.untold)) {
            Some((id, unlifted, untold)) => {
                let lift = p.lifted.clone().filter(|_| unlifted);
                let told = (untold && !p.untold).then_some(Entry::Told { id });
                lift.map(|lift| Entry::Lift { id, lift })
                    .into_iter()
                    .chain(told)
                    .collect()
            }
            None => {
                let mut p = p.clone();
                if book.get(p.id).is_some() {
                    p.id = book.next_id().max(highest + 1);
                }
                vec![Entry::Punish(p)]
            }
        };
        for entry in new {
            if book.apply(&entry) {
                entries.push(entry);
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::book::tests::punishment;
    use crate::logic::book::{Actor, Kind, Lift};

    fn lifted(mut p: Punishment) -> Punishment {
        let by = Actor {
            id: None,
            name: "Console".to_owned(),
        };
        p.lifted = Some(Lift { by, at: 9 });
        p
    }

    #[test]
    fn a_lift_is_carried_over_and_never_undone() {
        let ban = punishment(1, Kind::Ban, 5, None);
        let mut book = Book::default();
        assert!(book.apply(&Entry::Punish(ban.clone())));
        let carried = restore(&mut book, &[lifted(ban.clone())]);
        assert!(matches!(carried[..], [Entry::Lift { id: 1, .. }]));
        assert!(restore(&mut book, &[ban]).is_empty());
        assert!(book.bans(0).is_empty());
    }

    #[test]
    fn taken_ids_are_replaced_and_nothing_is_added_twice() {
        let mut book = Book::default();
        assert!(book.apply(&Entry::Punish(punishment(1, Kind::Ban, 5, None))));
        let held = [
            punishment(1, Kind::Ban, 6, None),
            punishment(2, Kind::Mute, 7, None),
        ];
        assert_eq!(restore(&mut book, &held).len(), 2);
        assert_eq!(book.get(2).map(|p| p.target), Some(7));
        assert_eq!(book.get(3).map(|p| p.target), Some(6));
        assert!(restore(&mut book, &held).is_empty());
    }
}
