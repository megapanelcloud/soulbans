//! Language files written by an earlier release. A text that is still what that release shipped
//! was not changed by the owner, so the current one takes its place.

use std::collections::{HashMap, HashSet};

/// A language file: key to text.
pub type Table = HashMap<String, String>;

/// Key to the texts earlier releases shipped for it.
pub type Earlier = HashMap<String, HashSet<String>>;

pub fn is_earlier(earlier: &Earlier, key: &str, text: &str) -> bool {
    earlier.get(key).is_some_and(|texts| texts.contains(text))
}

/// Whether a file is nothing but shipped texts, some of them of an earlier release: the owner
/// changed none, and it may be written anew.
pub fn untouched(file: &Table, shipped: &Table, earlier: &Earlier) -> bool {
    let mut old = false;
    for (key, text) in file {
        if shipped.get(key) == Some(text) {
            continue;
        }
        if !is_earlier(earlier, key, text) {
            return false;
        }
        old = true;
    }
    old
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(entries: &[(&str, &str)]) -> Table {
        let entry = |&(k, v): &(&str, &str)| (k.to_owned(), v.to_owned());
        entries.iter().map(entry).collect()
    }

    #[test]
    fn only_a_file_without_changes_is_written_anew() {
        let shipped = table(&[("a", "new"), ("b", "same")]);
        let earlier = Earlier::from([("a".to_owned(), HashSet::from(["old".to_owned()]))]);
        let check = |entries| untouched(&table(entries), &shipped, &earlier);
        assert!(check(&[("a", "old"), ("b", "same")]));
        assert!(check(&[("a", "old")]));
        assert!(!check(&[("a", "old"), ("b", "mine")]));
        assert!(!check(&[("a", "old"), ("c", "mine")]));
        // Current already: nothing to write.
        assert!(!check(&[("a", "new"), ("b", "same")]));
    }
}
