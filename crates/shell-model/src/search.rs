//! How the Start menu's search ranks a program against what was typed: the ladder of exact matches, then names with a
//! typing slip, and the order of programs that match equally well. Both the query and the answer are about small letters.

use std::cmp::Reverse;

/// A query longer than this is not compared letter by letter.
const MOST_TYPED: usize = 64;
/// From this rank on a match has a typing slip in it.
pub const SLIPS: u8 = 5;

/// How well a program matches `query`, which is in small letters and not empty; lower is better. 0 the name itself, 1 a
/// name that starts with it, 2 a word in the name that does, 3 any other place in the name, 4 the id, 5 the name or a
/// word of it with one typing slip, 6 with two. None when it does not match at all.
pub fn match_rank(name: &str, id: &str, query: &str) -> Option<u8> {
    let name = name.to_ascii_lowercase();
    let words = || name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
    Some(if name == query {
        0
    } else if name.starts_with(query) {
        1
    } else if words().any(|word| word.starts_with(query)) {
        2
    } else if name.contains(query) {
        3
    } else if id.to_ascii_lowercase().contains(query) {
        4
    } else {
        let typed: Vec<char> = query.chars().take(MOST_TYPED + 1).collect();
        // short words are too alike one another for a slip to be told from another word
        let most = match typed.len() {
            0..=3 => return None,
            4..=7 => 1,
            n if n <= MOST_TYPED => 2,
            _ => return None,
        };
        let slips = std::iter::once(name.as_str()).chain(words()).filter_map(|word| distance(&typed, word, most)).min()?;
        SLIPS - 1 + slips
    })
}

/// The number of letters added, left out, changed or swapped with the next between `typed` and `word`, when at most
/// `most`.
fn distance(typed: &[char], word: &str, most: u8) -> Option<u8> {
    let word: Vec<char> = word.chars().take(typed.len() + usize::from(most) + 1).collect();
    if typed.len().abs_diff(word.len()) > usize::from(most) {
        return None;
    }
    // three rows of the table: two back, one back and the one being filled
    let mut before: Vec<usize> = vec![0; word.len() + 1];
    let mut last: Vec<usize> = (0..=word.len()).collect();
    for i in 1..=typed.len() {
        let mut row = vec![i; word.len() + 1];
        for j in 1..=word.len() {
            let change = usize::from(typed[i - 1] != word[j - 1]);
            row[j] = (last[j - 1] + change).min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && typed[i - 1] == word[j - 2] && typed[i - 2] == word[j - 1] {
                row[j] = row[j].min(before[j - 2] + 1);
            }
        }
        before = std::mem::replace(&mut last, row);
    }
    u8::try_from(last[word.len()]).ok().filter(|&d| d <= most)
}

/// The sort key of a match: the better rank first, and among equals the program started more often. Those still alike
/// keep the order they came in (sort with a stable sort).
pub fn order(rank: u8, uses: u32) -> (u8, Reverse<u32>) {
    (rank, Reverse(uses))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rank(name: &str, query: &str) -> Option<u8> {
        match_rank(name, "id.of.it", query)
    }

    #[test]
    fn the_exact_ladder() {
        assert_eq!(rank("Calc", "calc"), Some(0));
        assert_eq!(rank("Calculator", "calc"), Some(1));
        assert_eq!(rank("My Calculator", "calc"), Some(2));
        assert_eq!(rank("Localcast", "calc"), Some(3));
        assert_eq!(match_rank("Numbers", "org.calc.thing", "calc"), Some(4));
        assert_eq!(rank("Files", "calc"), None);
    }

    #[test]
    fn typing_slips_are_forgiven_after_every_exact_match() {
        assert_eq!(rank("Calculator", "calcluator"), Some(5), "two letters swapped");
        assert_eq!(rank("Firefox", "firefx"), Some(5), "a letter left out");
        assert_eq!(rank("Firefox Web Browser", "firefpx"), Some(5), "a word of the name");
        assert_eq!(rank("Calculator", "calcluatr"), Some(6), "two slips in eight letters or more");
        assert_eq!(rank("Firefox", "firfx"), None, "one slip only below eight letters");
        assert_eq!(rank("Calcapple", "calcaplpe"), Some(5));
    }

    #[test]
    fn short_and_wild_queries_match_nothing() {
        assert_eq!(rank("Cal", "cak"), None, "three letters get no forgiveness");
        assert_eq!(rank("Firefox", "zzz"), None);
        assert_eq!(rank("Firefox", &"f".repeat(500)), None);
        assert_eq!(rank("Schätzung 日本語", "schätzng"), Some(5), "letters of more than one byte");
        assert_eq!(rank("日本語の辞書", "zzzzzzzzzz"), None);
        assert_eq!(rank("", "abcd"), None);
    }

    #[test]
    fn use_orders_within_a_rank_and_never_across() {
        let mut found = [("a", 1, 0), ("b", 1, 5), ("c", 2, 900), ("d", 1, 0), ("e", 0, 0)];
        found.sort_by_key(|(_, rank, uses)| order(*rank, *uses));
        assert_eq!(found.map(|f| f.0), ["e", "b", "a", "d", "c"]);
    }
}
