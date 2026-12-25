//! The line ends of a file after its text was changed with `\n` ends: a line that stayed keeps
//! its own, also in a file that mixes both kinds.

/// More pairs of changed lines than this are not compared.
const MOST: usize = 4_000_000;

/// A line without its end, and the end: `""` for a last line that has none.
fn split(line: &str) -> (&str, &str) {
    for end in ["\r\n", "\n"] {
        if let Some(content) = line.strip_suffix(end) {
            return (content, end);
        }
    }
    (line, "")
}

/// For each new line the old line it continues: the longest common sequence.
fn common(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    let same_start = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let same_end = old
        .iter()
        .skip(same_start)
        .rev()
        .zip(new.iter().skip(same_start).rev())
        .take_while(|(a, b)| a == b)
        .count();
    let mut found = vec![None; new.len()];
    for (place, slot) in found.iter_mut().enumerate().take(same_start) {
        *slot = Some(place);
    }
    for back in 1..=same_end {
        if let Some(slot) = found.get_mut(new.len() - back) {
            *slot = Some(old.len() - back);
        }
    }
    let a = old
        .get(same_start..old.len() - same_end)
        .unwrap_or_default();
    let b = new
        .get(same_start..new.len() - same_end)
        .unwrap_or_default();
    let width = b.len() + 1;
    let Some(cells) = (a.len() + 1).checked_mul(width).filter(|&n| n <= MOST) else {
        return found;
    };
    // The longest sequence that two tails of the changed parts share.
    let mut table = vec![0_u32; cells];
    let at = |table: &[u32], i: usize, j: usize| table.get(i * width + j).copied().unwrap_or(0);
    for (i, left) in a.iter().enumerate().rev() {
        for (j, right) in b.iter().enumerate().rev() {
            let length = if left == right {
                at(&table, i + 1, j + 1) + 1
            } else {
                at(&table, i + 1, j).max(at(&table, i, j + 1))
            };
            if let Some(cell) = table.get_mut(i * width + j) {
                *cell = length;
            }
        }
    }
    let (mut i, mut j) = (0, 0);
    while let (Some(left), Some(right)) = (a.get(i), b.get(j)) {
        if left == right {
            if let Some(slot) = found.get_mut(same_start + j) {
                *slot = Some(same_start + i);
            }
            i += 1;
            j += 1;
        } else if at(&table, i + 1, j) >= at(&table, i, j + 1) {
            i += 1;
        } else {
            j += 1;
        }
    }
    found
}

/// `new`, whose lines end in `\n`, with the ends of `old`. A new line gets the end that most
/// lines of the file have.
pub fn restore(old: &str, new: &str) -> String {
    if !old.contains("\r\n") {
        return new.to_owned();
    }
    let (old, ends): (Vec<&str>, Vec<&str>) = old.split_inclusive('\n').map(split).unzip();
    let windows = ends.iter().filter(|&&e| e == "\r\n").count();
    let unix = ends.iter().filter(|&&e| e == "\n").count();
    let usual = if windows >= unix { "\r\n" } else { "\n" };
    let lines: Vec<(&str, &str)> = new.split_inclusive('\n').map(split).collect();
    let contents: Vec<&str> = lines.iter().map(|(content, _)| *content).collect();
    let mut out = String::new();
    for ((content, end), from) in lines.iter().zip(common(&old, &contents)) {
        out.push_str(content);
        if !end.is_empty() {
            let own = from.and_then(|i| ends.get(i)).filter(|e| !e.is_empty());
            out.push_str(own.copied().unwrap_or(usual));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_keeps_its_own_end() {
        let old = "a = 1\r\nb = 2\n# c\r\nd = 4\n\r\ne = 5";
        let kept = "a = 1\nb = 2\n# c\nd = 4\n\ne = 5";
        assert_eq!(restore(old, kept), old);
        let changed = "a = 1\nb = 3\n# c\nnew = 0\nd = 4\n\ne = 5\n";
        assert_eq!(
            restore(old, changed),
            "a = 1\r\nb = 3\r\n# c\r\nnew = 0\r\nd = 4\n\r\ne = 5\r\n"
        );
        assert_eq!(restore("a\nb\n", "a\nc\n"), "a\nc\n");
        assert_eq!(restore("a\r\nb\r\n", "b\n"), "b\r\n");
    }
}
