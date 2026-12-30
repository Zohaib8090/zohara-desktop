//! The emoji picker's list: a built-in table of common emoji with English names, search over it, and the recently
//! used ones. The recent list is kept in memory for the session only, never written anywhere.

/// Most recently used emoji remembered.
pub const RECENT_MOST: usize = 16;

#[derive(Debug, PartialEq, Eq)]
pub struct Emoji {
    pub glyph: &'static str,
    pub name: &'static str,
}

/// Common emoji. The names are what search matches, so they are plain English words.
pub const TABLE: &[Emoji] = &[
    Emoji {
        glyph: "😀",
        name: "grinning face",
    },
    Emoji {
        glyph: "😃",
        name: "grinning face big eyes",
    },
    Emoji {
        glyph: "😄",
        name: "grinning face smiling eyes",
    },
    Emoji {
        glyph: "😁",
        name: "beaming face",
    },
    Emoji {
        glyph: "😆",
        name: "grinning squinting face",
    },
    Emoji {
        glyph: "😅",
        name: "grinning face sweat",
    },
    Emoji {
        glyph: "🤣",
        name: "rolling on the floor laughing",
    },
    Emoji {
        glyph: "😂",
        name: "face with tears of joy laugh",
    },
    Emoji {
        glyph: "🙂",
        name: "slightly smiling face",
    },
    Emoji {
        glyph: "🙃",
        name: "upside down face",
    },
    Emoji {
        glyph: "😉",
        name: "winking face",
    },
    Emoji {
        glyph: "😊",
        name: "smiling face smiling eyes blush",
    },
    Emoji {
        glyph: "😇",
        name: "smiling face halo angel",
    },
    Emoji {
        glyph: "🥰",
        name: "smiling face with hearts love",
    },
    Emoji {
        glyph: "😍",
        name: "heart eyes love",
    },
    Emoji {
        glyph: "🤩",
        name: "star struck",
    },
    Emoji {
        glyph: "😘",
        name: "face blowing a kiss",
    },
    Emoji {
        glyph: "😋",
        name: "face savouring food yum",
    },
    Emoji {
        glyph: "😜",
        name: "winking face with tongue",
    },
    Emoji {
        glyph: "🤪",
        name: "zany face crazy",
    },
    Emoji {
        glyph: "🤔",
        name: "thinking face",
    },
    Emoji {
        glyph: "🤨",
        name: "raised eyebrow suspicious",
    },
    Emoji {
        glyph: "😐",
        name: "neutral face",
    },
    Emoji {
        glyph: "😑",
        name: "expressionless face",
    },
    Emoji {
        glyph: "😶",
        name: "face without mouth quiet",
    },
    Emoji {
        glyph: "🙄",
        name: "face with rolling eyes",
    },
    Emoji {
        glyph: "😏",
        name: "smirking face",
    },
    Emoji {
        glyph: "😒",
        name: "unamused face",
    },
    Emoji {
        glyph: "😞",
        name: "disappointed face sad",
    },
    Emoji {
        glyph: "😔",
        name: "pensive face sad",
    },
    Emoji {
        glyph: "😟",
        name: "worried face",
    },
    Emoji {
        glyph: "😕",
        name: "confused face",
    },
    Emoji {
        glyph: "🙁",
        name: "slightly frowning face",
    },
    Emoji {
        glyph: "😣",
        name: "persevering face",
    },
    Emoji {
        glyph: "😢",
        name: "crying face tear",
    },
    Emoji {
        glyph: "😭",
        name: "loudly crying face sob",
    },
    Emoji {
        glyph: "😤",
        name: "face with steam angry",
    },
    Emoji {
        glyph: "😠",
        name: "angry face",
    },
    Emoji {
        glyph: "😡",
        name: "pouting face rage",
    },
    Emoji {
        glyph: "🤯",
        name: "exploding head mind blown",
    },
    Emoji {
        glyph: "😳",
        name: "flushed face",
    },
    Emoji {
        glyph: "😱",
        name: "face screaming in fear",
    },
    Emoji {
        glyph: "😨",
        name: "fearful face",
    },
    Emoji {
        glyph: "😰",
        name: "anxious face sweat",
    },
    Emoji {
        glyph: "🥱",
        name: "yawning face tired",
    },
    Emoji {
        glyph: "😴",
        name: "sleeping face zzz",
    },
    Emoji {
        glyph: "🤤",
        name: "drooling face",
    },
    Emoji {
        glyph: "🤒",
        name: "face with thermometer sick",
    },
    Emoji {
        glyph: "🤕",
        name: "face with head bandage hurt",
    },
    Emoji {
        glyph: "🤢",
        name: "nauseated face sick",
    },
    Emoji {
        glyph: "🤮",
        name: "face vomiting",
    },
    Emoji {
        glyph: "🤧",
        name: "sneezing face",
    },
    Emoji {
        glyph: "🥵",
        name: "hot face",
    },
    Emoji {
        glyph: "🥶",
        name: "cold face",
    },
    Emoji {
        glyph: "🥳",
        name: "partying face celebrate",
    },
    Emoji {
        glyph: "😎",
        name: "smiling face sunglasses cool",
    },
    Emoji {
        glyph: "🤓",
        name: "nerd face glasses",
    },
    Emoji {
        glyph: "🧐",
        name: "face with monocle",
    },
    Emoji {
        glyph: "🤗",
        name: "hugging face",
    },
    Emoji {
        glyph: "🤫",
        name: "shushing face quiet",
    },
    Emoji {
        glyph: "🤭",
        name: "face with hand over mouth oops",
    },
    Emoji {
        glyph: "🫡",
        name: "saluting face",
    },
    Emoji {
        glyph: "🥺",
        name: "pleading face",
    },
    Emoji {
        glyph: "🫠",
        name: "melting face",
    },
    Emoji {
        glyph: "👍",
        name: "thumbs up yes like",
    },
    Emoji {
        glyph: "👎",
        name: "thumbs down no dislike",
    },
    Emoji {
        glyph: "👌",
        name: "ok hand",
    },
    Emoji {
        glyph: "✌️",
        name: "victory hand peace",
    },
    Emoji {
        glyph: "🤞",
        name: "crossed fingers luck",
    },
    Emoji {
        glyph: "🤝",
        name: "handshake deal",
    },
    Emoji {
        glyph: "👏",
        name: "clapping hands applause",
    },
    Emoji {
        glyph: "🙌",
        name: "raising hands celebrate",
    },
    Emoji {
        glyph: "🙏",
        name: "folded hands please thanks pray",
    },
    Emoji {
        glyph: "💪",
        name: "flexed biceps strong",
    },
    Emoji {
        glyph: "👋",
        name: "waving hand hello bye",
    },
    Emoji {
        glyph: "🤙",
        name: "call me hand",
    },
    Emoji {
        glyph: "👀",
        name: "eyes look",
    },
    Emoji {
        glyph: "🧠",
        name: "brain",
    },
    Emoji {
        glyph: "❤️",
        name: "red heart love",
    },
    Emoji {
        glyph: "🧡",
        name: "orange heart",
    },
    Emoji {
        glyph: "💛",
        name: "yellow heart",
    },
    Emoji {
        glyph: "💚",
        name: "green heart",
    },
    Emoji {
        glyph: "💙",
        name: "blue heart",
    },
    Emoji {
        glyph: "💜",
        name: "purple heart",
    },
    Emoji {
        glyph: "🖤",
        name: "black heart",
    },
    Emoji {
        glyph: "💔",
        name: "broken heart",
    },
    Emoji {
        glyph: "💯",
        name: "hundred points perfect",
    },
    Emoji {
        glyph: "✨",
        name: "sparkles shine",
    },
    Emoji {
        glyph: "⭐",
        name: "star",
    },
    Emoji {
        glyph: "🔥",
        name: "fire hot lit",
    },
    Emoji {
        glyph: "🎉",
        name: "party popper celebrate congratulations",
    },
    Emoji {
        glyph: "🎂",
        name: "birthday cake",
    },
    Emoji {
        glyph: "🎁",
        name: "wrapped gift present",
    },
    Emoji {
        glyph: "🏆",
        name: "trophy win",
    },
    Emoji {
        glyph: "🥇",
        name: "first place medal gold",
    },
    Emoji {
        glyph: "🚀",
        name: "rocket launch ship",
    },
    Emoji {
        glyph: "💡",
        name: "light bulb idea",
    },
    Emoji {
        glyph: "📌",
        name: "pushpin pin",
    },
    Emoji {
        glyph: "📎",
        name: "paperclip attach",
    },
    Emoji {
        glyph: "✅",
        name: "check mark done yes",
    },
    Emoji {
        glyph: "❌",
        name: "cross mark no wrong",
    },
    Emoji {
        glyph: "⚠️",
        name: "warning caution",
    },
    Emoji {
        glyph: "❓",
        name: "question mark",
    },
    Emoji {
        glyph: "❗",
        name: "exclamation mark",
    },
    Emoji {
        glyph: "💬",
        name: "speech balloon chat message",
    },
    Emoji {
        glyph: "🔔",
        name: "bell notification",
    },
    Emoji {
        glyph: "🔒",
        name: "locked lock secure",
    },
    Emoji {
        glyph: "🔓",
        name: "unlocked open",
    },
    Emoji {
        glyph: "🔑",
        name: "key password",
    },
    Emoji {
        glyph: "⚙️",
        name: "gear settings",
    },
    Emoji {
        glyph: "🔍",
        name: "magnifying glass search",
    },
    Emoji {
        glyph: "📁",
        name: "file folder",
    },
    Emoji {
        glyph: "📄",
        name: "page document file",
    },
    Emoji {
        glyph: "📝",
        name: "memo note write",
    },
    Emoji {
        glyph: "📅",
        name: "calendar date",
    },
    Emoji {
        glyph: "⏰",
        name: "alarm clock time",
    },
    Emoji {
        glyph: "💻",
        name: "laptop computer",
    },
    Emoji {
        glyph: "🖥️",
        name: "desktop computer screen",
    },
    Emoji {
        glyph: "📱",
        name: "mobile phone",
    },
    Emoji {
        glyph: "⌨️",
        name: "keyboard typing",
    },
    Emoji {
        glyph: "🖱️",
        name: "computer mouse",
    },
    Emoji {
        glyph: "💾",
        name: "floppy disk save",
    },
    Emoji {
        glyph: "🔋",
        name: "battery charge",
    },
    Emoji {
        glyph: "🔌",
        name: "electric plug power",
    },
    Emoji {
        glyph: "📶",
        name: "antenna bars wifi signal",
    },
    Emoji {
        glyph: "🌐",
        name: "globe web internet",
    },
    Emoji {
        glyph: "☕",
        name: "hot beverage coffee tea",
    },
    Emoji {
        glyph: "🍕",
        name: "pizza",
    },
    Emoji {
        glyph: "🍔",
        name: "hamburger burger",
    },
    Emoji {
        glyph: "🍎",
        name: "red apple fruit",
    },
    Emoji {
        glyph: "🍌",
        name: "banana fruit",
    },
    Emoji {
        glyph: "🍰",
        name: "cake dessert",
    },
    Emoji {
        glyph: "🌮",
        name: "taco",
    },
    Emoji {
        glyph: "🍜",
        name: "noodles ramen",
    },
    Emoji {
        glyph: "🐶",
        name: "dog face puppy",
    },
    Emoji {
        glyph: "🐱",
        name: "cat face kitten",
    },
    Emoji {
        glyph: "🐼",
        name: "panda",
    },
    Emoji {
        glyph: "🦁",
        name: "lion",
    },
    Emoji {
        glyph: "🐢",
        name: "turtle",
    },
    Emoji {
        glyph: "🦋",
        name: "butterfly",
    },
    Emoji {
        glyph: "🌸",
        name: "cherry blossom flower",
    },
    Emoji {
        glyph: "🌹",
        name: "rose flower",
    },
    Emoji {
        glyph: "🌲",
        name: "evergreen tree",
    },
    Emoji {
        glyph: "🌞",
        name: "sun face",
    },
    Emoji {
        glyph: "🌙",
        name: "crescent moon night",
    },
    Emoji {
        glyph: "⛅",
        name: "sun behind cloud weather",
    },
    Emoji {
        glyph: "🌧️",
        name: "cloud rain weather",
    },
    Emoji {
        glyph: "❄️",
        name: "snowflake cold",
    },
    Emoji {
        glyph: "🌈",
        name: "rainbow",
    },
    Emoji {
        glyph: "🌍",
        name: "earth globe europe africa",
    },
    Emoji {
        glyph: "🏠",
        name: "house home",
    },
    Emoji {
        glyph: "🚗",
        name: "car",
    },
    Emoji {
        glyph: "✈️",
        name: "airplane travel flight",
    },
    Emoji {
        glyph: "⚽",
        name: "soccer ball football",
    },
    Emoji {
        glyph: "🎵",
        name: "musical note music",
    },
    Emoji {
        glyph: "🎮",
        name: "video game controller play",
    },
    Emoji {
        glyph: "📷",
        name: "camera photo",
    },
    Emoji {
        glyph: "✂️",
        name: "scissors cut",
    },
    Emoji {
        glyph: "🗑️",
        name: "wastebasket trash delete bin",
    },
];

/// The entries of the table whose names contain every word of the query, in table order. An empty query matches all.
pub fn search(query: &str) -> Vec<&'static Emoji> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    TABLE
        .iter()
        .filter(|e| words.iter().all(|w| e.name.contains(w.as_str())))
        .collect()
}

/// The emoji offered among other search results: each word typed must begin a word of the name, so that "art" does not
/// bring the hearts. Fewer than three letters bring nothing.
pub fn suggest(query: &str, most: usize) -> Vec<&'static Emoji> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.iter().map(|w| w.chars().count()).sum::<usize>() < 3 {
        return Vec::new();
    }
    TABLE
        .iter()
        .filter(|e| words.iter().all(|w| e.name.split(' ').any(|part| part.starts_with(w.as_str()))))
        .take(most)
        .collect()
}

/// The emoji used lately, newest first, for this session only.
#[derive(Debug, Default)]
pub struct Recent {
    items: Vec<&'static Emoji>,
}

impl Recent {
    pub fn push(&mut self, emoji: &'static Emoji) {
        self.items.retain(|e| e.glyph != emoji.glyph);
        self.items.insert(0, emoji);
        self.items.truncate(RECENT_MOST);
    }

    pub fn list(&self) -> &[&'static Emoji] {
        &self.items
    }
}

/// What the picker shows: with no query, the recent ones first and then the rest; with a query, the matches.
pub fn shown(query: &str, recent: &Recent) -> Vec<&'static Emoji> {
    if !query.trim().is_empty() {
        return search(query);
    }
    let mut out: Vec<&'static Emoji> = recent.list().to_vec();
    for e in TABLE {
        if !out.iter().any(|r| r.glyph == e.glyph) {
            out.push(e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_every_word_ignoring_case() {
        let found: Vec<&str> = search("Thumbs UP").iter().map(|e| e.glyph).collect();
        assert_eq!(found, vec!["👍"]);
        assert!(search("zzzz-nothing").is_empty());
        assert_eq!(search("").len(), TABLE.len());
        assert!(search("   ").len() == TABLE.len());
    }

    #[test]
    fn suggestions_match_the_start_of_words_only() {
        let glyphs = |q| suggest(q, 8).iter().map(|e| e.glyph).collect::<Vec<_>>();
        assert_eq!(glyphs("Thumbs UP"), vec!["👍"]);
        assert!(glyphs("th").is_empty(), "two letters bring nothing");
        assert!(glyphs("art").iter().all(|g| *g != "❤️"), "not from inside a word");
        assert_eq!(suggest("face", 3).len(), 3);
        assert!(suggest("zzzz", 8).is_empty());
    }

    #[test]
    fn recent_goes_first_without_repeats_and_is_bounded() {
        let mut recent = Recent::default();
        recent.push(&TABLE[0]);
        recent.push(&TABLE[1]);
        recent.push(&TABLE[0]);
        let shown_now = shown("", &recent);
        assert_eq!(shown_now[0].glyph, TABLE[0].glyph);
        assert_eq!(shown_now[1].glyph, TABLE[1].glyph);
        assert_eq!(shown_now.len(), TABLE.len());
        for e in TABLE.iter().take(RECENT_MOST + 4) {
            recent.push(e);
        }
        assert_eq!(recent.list().len(), RECENT_MOST);
    }

    #[test]
    fn a_query_shows_only_matches_even_when_recent() {
        let mut recent = Recent::default();
        recent.push(&TABLE[0]);
        let found = shown("pizza", &recent);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "pizza");
    }

    #[test]
    fn every_glyph_is_unique() {
        let mut glyphs: Vec<&str> = TABLE.iter().map(|e| e.glyph).collect();
        glyphs.sort_unstable();
        glyphs.dedup();
        assert_eq!(glyphs.len(), TABLE.len());
    }
}
