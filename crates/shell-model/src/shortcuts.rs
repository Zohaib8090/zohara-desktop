//! The list of the shortcuts as the compositor writes it (`zohara-shortcuts` in the runtime directory, from the
//! compositor's `session/shortcut_sheet.rs`): a line a shortcut, with a tab between the group, what it does and its keys.

const MOST_ROWS: usize = 256;
const MOST_KEYS: usize = 4;
const MOST_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub words: String,
    pub keys: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub rows: Vec<Row>,
}

fn clean(text: &str) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(MOST_CHARS).collect()
}

/// The groups in the file's order, each once.
pub fn parse(text: &str) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for line in text.lines().take(MOST_ROWS) {
        let mut parts = line.split('\t').map(clean);
        let (Some(name), Some(words)) = (parts.next(), parts.next()) else { continue };
        let keys: Vec<String> = parts.filter(|k| !k.is_empty()).take(MOST_KEYS).collect();
        if name.is_empty() || words.is_empty() || keys.is_empty() {
            continue;
        }
        let row = Row { words, keys };
        match groups.iter_mut().find(|g| g.name == name) {
            Some(group) => group.rows.push(row),
            None => groups.push(Group { name, rows: vec![row] }),
        }
    }
    groups
}

/// The rows that have every word of `query` in what they do, in their keys or in their group's name.
pub fn matching(groups: &[Group], query: &str) -> Vec<Group> {
    let wanted: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    groups
        .iter()
        .filter_map(|g| {
            let rows: Vec<Row> = g
                .rows
                .iter()
                .filter(|r| {
                    let all = format!("{} {} {}", g.name, r.words, r.keys.join(" ")).to_lowercase();
                    wanted.iter().all(|w| all.contains(w))
                })
                .cloned()
                .collect();
            (!rows.is_empty()).then(|| Group { name: g.name.clone(), rows })
        })
        .collect()
}

/// How many of the groups stand in the left column, so that both are about as long.
pub fn columns(groups: &[Group]) -> usize {
    let length = |g: &Group| g.rows.len() + 2;
    let all: usize = groups.iter().map(length).sum();
    let mut so_far = 0;
    let uneven = groups.iter().enumerate().map(|(i, group)| {
        so_far += length(group);
        ((so_far * 2).abs_diff(all), i + 1)
    });
    uneven.min().map_or(0, |(_, left)| left)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Programs\tTerminal\tSuper+Enter\nWindows\tClose\tAlt+F4\tSuper+Q\nPrograms\tFiles\tSuper+E\n";

    #[test]
    fn the_list_is_read_by_group() {
        let groups = parse(TEXT);
        let names: Vec<(&str, usize)> = groups.iter().map(|g| (g.name.as_str(), g.rows.len())).collect();
        assert_eq!(names, [("Programs", 2), ("Windows", 1)]);
        assert_eq!(groups[1].rows[0].keys, ["Alt+F4", "Super+Q"]);
        assert!(parse("no tabs\n\t\t\nA\tB\nA\tB\t\n").is_empty());
    }

    #[test]
    fn typing_finds_by_words_keys_and_group() {
        let groups = parse(TEXT);
        let found = |q: &str| matching(&groups, q).iter().flat_map(|g| g.rows.iter().map(|r| r.words.clone())).collect::<Vec<_>>();
        assert_eq!(found("term"), ["Terminal"]);
        assert_eq!(found("super+q"), ["Close"]);
        assert_eq!(found("programs FILES"), ["Files"]);
        assert_eq!(found("").len(), 3);
        assert!(found("nothing like it").is_empty());
    }

    #[test]
    fn the_columns_are_about_as_long() {
        let group = |rows: usize| Group { name: "g".into(), rows: vec![Row { words: "w".into(), keys: vec!["k".into()] }; rows] };
        assert_eq!(columns(&[group(4), group(12), group(14), group(7)]), 2);
        assert_eq!(columns(&[group(4)]), 1);
        assert_eq!(columns(&[]), 0);
    }
}
