//! The dictionary: Myanmar words with English meanings and English words with
//! Myanmar meanings, parsed from the embedded data, and search from either side.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Myanmar,
    English,
}

/// One part of speech of an entry, with an optional usage pattern or source label.
pub struct Sense {
    /// "noun", "verb" and so on; empty when the data doesn't say.
    pub pos: &'static str,
    /// A usage pattern such as "at sth/doing sth", or "WordNet" or "Wiktionary"; often empty.
    pub label: &'static str,
    /// Meanings in the other language.
    pub items: Vec<&'static str>,
    /// Example sentences in English (WordNet's, or a written sense's).
    pub examples: Vec<&'static str>,
    /// A written sense (a D line): AKK's meanings with an English definition.
    pub written: Option<Written>,
}

/// What a written sense adds to its Myanmar meanings.
pub struct Written {
    /// Labels such as "informal" or "UK"; often empty.
    pub labels: &'static str,
    pub definition: &'static str,
    /// The example in Myanmar; the English one is the sense's example.
    pub example_mm: &'static str,
}

/// What the detail pane shows of an entry.
pub struct Details {
    /// Pronunciation such as "/kòʊɴɡá/" (Myanmar entries, from Wiktionary) or "/ɡʊd/"
    /// (English entries, from the CMU Pronouncing Dictionary); empty when unknown.
    pub pron: &'static str,
    pub senses: Vec<Sense>,
    /// WordNet synonyms by part of speech (English entries).
    pub synonyms: Vec<(&'static str, Vec<&'static str>)>,
    /// A Myanmar word with no English: the words it is made of, each with its
    /// first meanings (ပန်းရည် is ပန်း and ရည်).
    pub parts: Vec<(&'static str, Vec<&'static str>)>,
    /// An English word form: went is the past tense of go.
    pub forms: Vec<Form>,
    /// WordNet opposites by part of speech (English entries).
    pub antonyms: Vec<(&'static str, Vec<&'static str>)>,
    /// Headwords of more than one word with this one in them, the most common first.
    pub phrases: Vec<&'static str>,
}

/// What an English word is a form of (an F line).
pub struct Form {
    pub pos: &'static str,
    /// "past tense", "plural", "comparative" and so on.
    pub kind: &'static str,
    pub headword: &'static str,
    /// The form's own Myanmar meanings.
    pub items: Vec<&'static str>,
}

/// Text is borrowed from the dictionary data, which lives as long as the app.
/// An entry keeps only what search needs; the rest is read from `body` when shown,
/// which keeps 150,000 entries' meanings, examples and synonyms out of memory.
pub struct Entry {
    pub kind: Kind,
    pub word: &'static str,
    /// The entry's P, S and Y lines.
    body: &'static str,
    /// Myanmar entries: what search matches.
    mm: Option<Box<Keys>>,
    /// English entries: the headword in lower case, when that differs from `word`.
    lower: Option<Box<str>>,
    /// English entries: how common the word is, wordfreq's Zipf frequency times ten (0 unknown).
    common: u8,
}

struct Keys {
    key: Vec<char>,
    /// UTF-16 offset in the word of each `key` char.
    at: Vec<u16>,
    /// Every English meaning in lower case, in `items` order.
    terms: Vec<Box<str>>,
}

fn list(field: Option<&'static str>) -> Vec<&'static str> {
    field.unwrap_or("").split('|').filter(|i| !i.is_empty()).collect()
}

impl Entry {
    fn myanmar(word: &'static str) -> Entry {
        let (mut key, mut at) = key(word);
        key.shrink_to_fit();
        at.shrink_to_fit();
        Entry { kind: Kind::Myanmar, word, body: "", mm: Some(Box::new(Keys { key, at, terms: Vec::new() })), lower: None, common: 0 }
    }

    fn english(word: &'static str) -> Entry {
        let lower = word.to_lowercase();
        Entry { kind: Kind::English, word, body: "", mm: None, lower: (lower != word).then(|| lower.into_boxed_str()), common: 0 }
    }

    fn lower(&self) -> &str {
        self.lower.as_deref().unwrap_or(self.word)
    }

    /// How common an English word is, wordfreq's Zipf frequency times ten: 40 and up
    /// is a very common word, under 20 a rare one, 0 unknown.
    pub fn common(&self) -> u8 {
        self.common
    }

    pub fn details(&self) -> Details {
        let mut d = Details {
            pron: "",
            senses: Vec::new(),
            synonyms: Vec::new(),
            parts: Vec::new(),
            forms: Vec::new(),
            antonyms: Vec::new(),
            phrases: Vec::new(),
        };
        for line in self.body.lines() {
            let mut f = line.split('\t');
            match f.next() {
                Some("P") => d.pron = f.next().unwrap_or(""),
                Some("S") => {
                    let (pos, label) = (f.next().unwrap_or(""), f.next().unwrap_or(""));
                    let (items, examples) = (list(f.next()), list(f.next()));
                    d.senses.push(Sense { pos, label, items, examples, written: None });
                }
                Some("D") => {
                    let (pos, label, labels) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
                    let items = list(f.next());
                    let (definition, example, example_mm) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
                    let examples = if example.is_empty() { Vec::new() } else { vec![example] };
                    d.senses.push(Sense { pos, label, items, examples, written: Some(Written { labels, definition, example_mm }) });
                }
                // a written sense turned around, on a Myanmar entry: its English headword and definition
                Some("R") => {
                    let (pos, english, definition) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
                    let written = Some(Written { labels: "", definition, example_mm: "" });
                    d.senses.push(Sense { pos, label: "", items: vec![english], examples: Vec::new(), written });
                }
                Some("F") => {
                    let (pos, kind, headword) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
                    d.forms.push(Form { pos, kind, headword, items: list(f.next()) });
                }
                Some("Y") => {
                    let pos = f.next().unwrap_or("");
                    d.synonyms.push((pos, list(f.next())));
                }
                Some("A") => {
                    let pos = f.next().unwrap_or("");
                    d.antonyms.push((pos, list(f.next())));
                }
                Some("W") => d.phrases = list(f.next()),
                Some("C") => {
                    let part = f.next().unwrap_or("");
                    d.parts.push((part, list(f.next())));
                }
                _ => {}
            }
        }
        d
    }

}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    /// Myanmar words starting with the Myanmar typed.
    Starts,
    /// Myanmar words containing it.
    Contains,
    /// Myanmar words spelled close to it.
    Suggest,
    /// English headwords matching the English typed.
    English,
    /// Myanmar words whose English meanings match it.
    Meaning,
}

pub struct Hit {
    pub entry: usize,
    pub group: Group,
    /// UTF-16 ranges of the word that differ from what was typed (suggestions only).
    pub marks: Vec<(usize, usize)>,
}

const DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dictionary.bin"));

/// The dictionary that build.rs embeds. Its text is kept for the life of the app,
/// so entries borrow from it instead of copying every word.
pub fn embedded() -> Vec<Entry> {
    let text = miniz_oxide::inflate::decompress_to_vec(DATA).expect("embedded dictionary");
    let text = String::from_utf8(text).expect("embedded dictionary is UTF-8");
    load(Box::leak(text.into_boxed_str()))
}

/// Records, one per line, tab separated: `M word` or `E word` starts an entry,
/// `P pron` gives its pronunciation, `S pos label items examples` adds a sense
/// with items and examples joined by `|`, `D pos pattern labels items definition
/// example example_mm` a written sense, `R pos english definition` one turned around
/// (Myanmar entries), `F pos kind headword items` a word form, `Z number` how common
/// the word is, `A pos words` opposites, `W phrases` the phrases with the word, `Y pos
/// words` adds synonyms, and `C part meanings` a word the entry is made of.
pub fn load(text: &'static str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let (mut body_start, mut at) = (0, 0);
    for line in text.split_inclusive('\n') {
        at += line.len();
        let mut f = line.trim_end_matches(['\n', '\r']).split('\t');
        match f.next() {
            Some("M") => entries.push(Entry::myanmar(f.next().unwrap_or(""))),
            Some("E") => entries.push(Entry::english(f.next().unwrap_or(""))),
            Some(record) => {
                let Some(e) = entries.last_mut() else { continue };
                e.body = &text[body_start..at];
                if record == "Z" {
                    e.common = f.next().and_then(|v| v.parse().ok()).unwrap_or(0);
                }
                if let Some(keys) = e.mm.as_deref_mut() {
                    // A sense's items come after the part of speech and label; a turned-around one's
                    // English headword after the part of speech.
                    let items = match record {
                        "S" => f.nth(2),
                        "R" => f.nth(1),
                        _ => None,
                    };
                    let items = items.unwrap_or("").split('|').filter(|i| !i.is_empty());
                    keys.terms.extend(items.map(|i| i.to_lowercase().into_boxed_str()));
                }
                continue;
            }
            None => continue,
        }
        body_start = at;
    }
    entries.shrink_to_fit();
    entries
}

pub fn is_myanmar(text: &str) -> bool {
    text.chars().any(|c| ('\u{1000}'..='\u{109F}').contains(&c))
}

/// The entry spelled exactly like `text`: a Myanmar word, or an English headword.
pub fn find(entries: &[Entry], text: &str) -> Option<usize> {
    if is_myanmar(text) {
        let (q, _) = key(text);
        entries.iter().position(|e| e.mm.as_deref().is_some_and(|m| m.key == q))
    } else {
        let q = english_query(text);
        if q.is_empty() {
            return None;
        }
        entries.iter().position(|e| e.kind == Kind::English && e.lower() == q)
    }
}

/// Endings the meanings put on Myanmar adjectives, verbs and adverbs.
const ENDINGS: [&str; 3] = ["သော", "သည်", "စွာ"];

/// What to look up for a meaning clicked in the detail pane: the text without
/// notes in brackets and, for Myanmar, without the adjective, verb or adverb
/// ending when that leaves a word in the list (ကောင်းသော looks up ကောင်း). For
/// English, without "to" or an article when that leaves a headword ("to dance"
/// looks up dance), and English naming one Myanmar word looks up that word.
pub fn lookup_form(entries: &[Entry], item: &str) -> String {
    let mut bare = String::new();
    let mut depth = 0u32;
    for c in item.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => bare.push(c),
            _ => {}
        }
    }
    let text = bare.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return item.trim().to_string();
    }
    if !is_myanmar(&text) {
        for marker in ["to ", "a ", "an ", "the "] {
            if let Some(rest) = text.strip_prefix(marker) {
                if find(entries, rest).is_some() {
                    return rest.to_string();
                }
            }
        }
    } else if text.chars().any(|c| c.is_ascii_alphabetic()) {
        // Wiktionary's "alternative spelling of တစ်".
        let mut words = text.split(|c: char| !('\u{1000}'..='\u{109F}').contains(&c)).filter(|w| !w.is_empty());
        if let (Some(word), None) = (words.next(), words.next()) {
            return word.to_string();
        }
    } else if find(entries, &text).is_none() {
        for ending in ENDINGS {
            if let Some(base) = text.strip_suffix(ending).map(str::trim_end) {
                if !base.is_empty() && find(entries, base).is_some() {
                    return base.to_string();
                }
            }
        }
    }
    text
}

/// Myanmar signs that join the letter before them.
pub fn is_mark(c: u32) -> bool {
    matches!(c, 0x102B..=0x103E | 0x1056..=0x1059 | 0x105E..=0x1060 | 0x1062..=0x1064
        | 0x1067..=0x106D | 0x1071..=0x1074 | 0x1082..=0x108D | 0x108F | 0x109A..=0x109D)
}

const ASAT: char = '\u{103A}';
const VIRAMA: u16 = 0x1039;

/// Match key: invisible characters and spaces dropped, look-alike encodings unified,
/// and the marks after each letter sorted, so spellings that look the same match.
fn key(s: &str) -> (Vec<char>, Vec<u16>) {
    let mut chars: Vec<(char, u16)> = Vec::new();
    let mut off = 0u16;
    for c in s.chars() {
        let here = off;
        off += c.len_utf16() as u16;
        if !(matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}' | '-') || c.is_whitespace()) {
            chars.push((c, here));
        }
    }
    for i in 0..chars.len() {
        match chars[i].0 {
            // The digit ၀ typed for the letter ဝ
            '\u{1040}' => chars[i].0 = '\u{101D}',
            // ဥ typed where ဉ belongs: ဥ never takes asat
            '\u{1025}' if chars[i + 1..].iter().take_while(|c| is_mark(c.0 as u32)).any(|c| c.0 == ASAT) => {
                chars[i].0 = '\u{1009}'
            }
            // ဥ + ီ is ဦ
            '\u{1025}' if chars.get(i + 1).is_some_and(|c| c.0 == '\u{102E}') => {
                chars[i].0 = '\u{1026}';
                chars[i + 1].0 = '\0';
            }
            _ => {}
        }
    }
    chars.retain(|c| c.0 != '\0');
    let mut i = 0;
    while i < chars.len() {
        let mut j = i + 1;
        while j < chars.len() && is_mark(chars[j].0 as u32) {
            j += 1;
        }
        chars[i + 1..j].sort_by_key(|c| c.0);
        i = j;
    }
    chars.into_iter().unzip()
}

fn english_query(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Myanmar text searches the Myanmar words; anything else searches the English
/// headwords, then the Myanmar words by their English meanings.
pub fn search(entries: &[Entry], query: &str) -> Vec<Hit> {
    if is_myanmar(query) {
        myanmar(entries, query)
    } else {
        english(entries, query)
    }
}

/// Words that start with the query, then words that contain it.
/// When nothing matches, the closest spellings instead.
fn myanmar(entries: &[Entry], query: &str) -> Vec<Hit> {
    let (q, _) = key(query);
    if q.is_empty() {
        return Vec::new();
    }
    let mut starts = Vec::new();
    let mut contains = Vec::new();
    for (i, m) in entries.iter().enumerate().filter_map(|(i, e)| Some((i, e.mm.as_deref()?))) {
        if m.key.starts_with(&q) {
            starts.push(i);
        } else if m.key.windows(q.len()).any(|w| w == q.as_slice()) {
            contains.push(i);
        }
    }
    if starts.is_empty() && contains.is_empty() {
        return suggest(entries, &q);
    }
    // The word itself before the longer words built on it.
    starts.sort_by_key(|&i| entries[i].mm.as_deref().map_or(0, |m| m.key.len()) != q.len());
    let hit = |group| move |entry| Hit { entry, group, marks: Vec::new() };
    starts.into_iter().map(hit(Group::Starts)).chain(contains.into_iter().map(hit(Group::Contains))).collect()
}

/// How well English text matches: the whole of it, a whole word at its start,
/// a whole word inside it, then the start of a word (while still typing).
fn rank(text: &str, q: &str) -> Option<u8> {
    let word_char = |c: char| c.is_alphanumeric() || c == '\'';
    let mut best = None;
    for (p, _) in text.match_indices(q) {
        let starts_word = text[..p].chars().next_back().is_none_or(|c| !word_char(c));
        if !starts_word {
            continue;
        }
        let ends_word = text[p + q.len()..].chars().next().is_none_or(|c| !word_char(c));
        let r = match (p == 0, ends_word) {
            (true, true) if q.len() == text.len() => 0,
            (true, true) => 1,
            (false, true) => 2,
            _ => 3,
        };
        best = Some(best.map_or(r, |b: u8| b.min(r)));
    }
    best
}

fn english(entries: &[Entry], query: &str) -> Vec<Hit> {
    let q = english_query(query);
    if q.is_empty() {
        return Vec::new();
    }
    // headwords by how well they match, then a single word by how common it is (a phrase's number is only
    // its rarest word's), then the shorter
    let mut headwords: Vec<(u8, std::cmp::Reverse<u8>, usize, usize)> = Vec::new();
    let mut meanings: Vec<(u8, usize, usize)> = Vec::new();
    for (i, e) in entries.iter().enumerate() {
        match e.mm.as_deref() {
            None => {
                if let Some(r) = rank(e.lower(), &q) {
                    let common = if e.lower().contains(' ') { 0 } else { e.common };
                    headwords.push((r, std::cmp::Reverse(common), e.lower().len(), i));
                }
            }
            Some(m) => {
                let best = m.terms.iter().filter_map(|term| Some((rank(term, &q)?, term.len()))).min();
                if let Some((r, len)) = best {
                    meanings.push((r, len, i));
                }
            }
        }
    }
    headwords.sort();
    meanings.sort();
    headwords
        .into_iter()
        .map(|(_, _, _, i)| Hit { entry: i, group: Group::English, marks: Vec::new() })
        .chain(meanings.into_iter().map(|(_, _, i)| Hit { entry: i, group: Group::Meaning, marks: Vec::new() }))
        .collect()
}

const MAX_SUGGESTIONS: usize = 50;

fn suggest(entries: &[Entry], q: &[char]) -> Vec<Hit> {
    let limit = match q.len() {
        0..=2 => return Vec::new(),
        3..=4 => 2,
        _ => 3,
    };
    let classes = classes();
    let mut grid = Vec::new();
    let mut found = Vec::new();
    for (i, m) in entries.iter().enumerate().filter_map(|(i, e)| Some((i, e.mm.as_deref()?))) {
        if let Some(a) = align(q, &m.key, limit, classes, &mut grid) {
            // Whole word, then start of a word, then anywhere inside one.
            let place = if a.start > 0 { 2 } else if a.end < m.key.len() { 1 } else { 0 };
            found.push((a.cost, place, i, a.diff));
        }
    }
    found.sort_by_key(|f| (f.0, f.1, f.2));
    // Only the closest spellings: one step further away is mostly noise.
    let best = found.first().map_or(0, |f| f.0);
    found.retain(|f| f.0 == best);
    found.truncate(MAX_SUGGESTIONS);
    found
        .into_iter()
        .map(|(_, _, i, diff)| Hit { entry: i, group: Group::Suggest, marks: marks(&entries[i], &diff) })
        .collect()
}

/// UTF-16 ranges of the word to underline, from the key positions that differ.
fn marks(e: &Entry, diff: &[usize]) -> Vec<(usize, usize)> {
    let units: Vec<u16> = e.word.encode_utf16().collect();
    let at = e.mm.as_deref().map_or(&[][..], |m| &m.at);
    let mut marks: Vec<(usize, usize)> = diff.iter().map(|&k| cluster(&units, at[k] as usize)).collect();
    marks.sort();
    marks.dedup();
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for m in marks {
        match merged.last_mut() {
            Some(last) if m.0 <= last.1 => last.1 = last.1.max(m.1),
            _ => merged.push(m),
        }
    }
    merged
}

/// The letter and its marks around a UTF-16 offset: what draws as one unit.
fn cluster(units: &[u16], at: usize) -> (usize, usize) {
    let starts_cluster = |p: usize| p == 0 || (!is_mark(units[p] as u32) && units[p - 1] != VIRAMA);
    let mut start = at;
    while !starts_cluster(start) {
        start -= 1;
    }
    let mut end = at + 1;
    while end < units.len() && !starts_cluster(end) {
        end += 1;
    }
    (start, end)
}

/// Letters that are pronounced alike and get mixed up in spelling.
const ALIKE: &[&str] = &[
    "ျြ", "ိီ", "ုူ", "ယရ", "ဗဘ", "ဒဓဍဎ", "တဋ", "ထဌ", "နဏ", "လဠ", "သဿ", "ဉညဥ", "ဝ၀", "ရ၇",
];
/// Final consonants (before asat) that sound alike.
const ALIKE_FINAL: &[&str] = &["ကတပ", "နမ", "ဉင"];

/// For each Myanmar character, one bit per `ALIKE` and `ALIKE_FINAL` group it is in.
struct Classes {
    alike: [u16; 0xA0],
    finals: [u8; 0xA0],
}

fn classes() -> &'static Classes {
    static CLASSES: std::sync::OnceLock<Classes> = std::sync::OnceLock::new();
    CLASSES.get_or_init(|| {
        let mut t = Classes { alike: [0; 0xA0], finals: [0; 0xA0] };
        for (bit, g) in ALIKE.iter().enumerate() {
            for c in g.chars() {
                t.alike[c as usize - 0x1000] |= 1 << bit;
            }
        }
        for (bit, g) in ALIKE_FINAL.iter().enumerate() {
            for c in g.chars() {
                t.finals[c as usize - 0x1000] |= 1 << bit;
            }
        }
        t
    })
}

impl Classes {
    fn of(&self, c: char) -> (u16, u8) {
        match (c as usize).checked_sub(0x1000) {
            Some(i) if i < 0xA0 => (self.alike[i], self.finals[i]),
            _ => (0, 0),
        }
    }
}

fn is_final(s: &[char], i: usize) -> bool {
    s[i + 1..].iter().take_while(|&&c| is_mark(c as u32)).any(|&c| c == ASAT)
}

fn sub_cost(q: &[char], i: usize, w: &[char], j: usize, t: &Classes) -> u32 {
    let (a, b) = (q[i], w[j]);
    if a == b {
        return 0;
    }
    let ((alike_a, final_a), (alike_b, final_b)) = (t.of(a), t.of(b));
    if alike_a & alike_b != 0 || (final_a & final_b != 0 && is_final(q, i) && is_final(w, j)) {
        1
    } else {
        2
    }
}

/// Tone marks, asat, the stacking mark and the like are easy to forget or add by mistake.
fn gap_cost(c: char) -> u32 {
    if matches!(c, 'း' | '့' | '်' | 'ံ' | 'ှ' | 'ွ' | '္') { 1 } else { 2 }
}

struct Alignment {
    cost: u32,
    start: usize,
    end: usize,
    /// Indexes into the word's key that differ from the query.
    diff: Vec<usize>,
}

/// Cheapest match of the whole query against any stretch of the word, if within `limit`.
fn align(q: &[char], w: &[char], limit: u32, t: &Classes, grid: &mut Vec<u32>) -> Option<Alignment> {
    let (m, n) = (q.len(), w.len());
    if n == 0 {
        return None;
    }
    let cols = n + 1;
    grid.clear();
    grid.resize((m + 1) * cols, 0);
    let at = |i: usize, j: usize| i * cols + j;
    for i in 1..=m {
        grid[at(i, 0)] = grid[at(i - 1, 0)] + gap_cost(q[i - 1]);
        let mut best = grid[at(i, 0)];
        for j in 1..=n {
            let v = (grid[at(i - 1, j - 1)] + sub_cost(q, i - 1, w, j - 1, t))
                .min(grid[at(i - 1, j)] + gap_cost(q[i - 1]))
                .min(grid[at(i, j - 1)] + gap_cost(w[j - 1]));
            grid[at(i, j)] = v;
            best = best.min(v);
        }
        if best > limit {
            return None;
        }
    }
    // Prefer the longest stretch among equally cheap ones.
    let end = (0..=n).rev().min_by_key(|&j| grid[at(m, j)]).unwrap();
    let cost = grid[at(m, end)];
    if cost > limit {
        return None;
    }
    let (mut i, mut j) = (m, end);
    let mut diff = Vec::new();
    while i > 0 {
        let here = grid[at(i, j)];
        if j > 0 && here == grid[at(i - 1, j - 1)] + sub_cost(q, i - 1, w, j - 1, t) {
            if q[i - 1] != w[j - 1] {
                diff.push(j - 1);
            }
            i -= 1;
            j -= 1;
        } else if here == grid[at(i - 1, j)] + gap_cost(q[i - 1]) {
            // Typed a letter the word doesn't have: mark the letter before the gap.
            diff.push(j.saturating_sub(1).min(n - 1));
            i -= 1;
        } else {
            // The word has a letter that wasn't typed.
            diff.push(j - 1);
            j -= 1;
        }
    }
    Some(Alignment { cost, start: j, end, diff })
}

/// The heading over the written senses: AKK's meanings with English definitions and examples.
pub const WRITTEN: &str = "Definitions";

/// "(colloquial) inner parts (of clock, radio, etc.)" is a meaning with notes in it.
pub fn is_note(item: &str) -> bool {
    let mut depth = 0;
    for (n, c) in item.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 && n + 1 < item.len() {
                    return false;
                }
            }
            _ => {}
        }
    }
    item.starts_with('(') && item.ends_with(')')
}

/// How common an English word is, from wordfreq's Zipf frequency times ten.
pub fn how_common(common: u8) -> &'static str {
    match common {
        40.. => "very common",
        30..=39 => "common",
        20..=29 => "less common",
        _ => "rare",
    }
}

/// The source a sense is labelled with, shown above it; empty for the main source,
/// whose label is a usage pattern.
pub fn source(sense: &Sense) -> &'static str {
    if sense.written.is_some() {
        WRITTEN
    } else if matches!(sense.label, "WordNet" | "Wiktionary" | "SaiDict") {
        sense.label
    } else {
        ""
    }
}

/// The caption over a run of senses: their source and part of speech.
pub fn group_name(from: &str, pos: &str) -> String {
    match (from, pos) {
        ("", pos) => pos.to_string(),
        (from, "") => from.to_string(),
        (from, pos) => format!("{from}  \u{00B7}  {pos}"),
    }
}

/// A sense's usage pattern and labels, which share its first line: "at sth  ·  informal".
pub fn sense_pattern(sense: &Sense) -> String {
    match &sense.written {
        Some(w) => [sense.label, w.labels].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("  \u{00B7}  "),
        None if source(sense).is_empty() => sense.label.to_string(),
        None => String::new(),
    }
}

/// A sense as plain text, a line for each thing the detail pane shows of it: its pattern,
/// meanings, notes, definition and examples.
pub fn sense_lines(sense: &Sense, english: bool) -> Vec<String> {
    let comma = if english { "\u{104A} " } else { ", " };
    let (notes, meanings): (Vec<&str>, Vec<&str>) = sense.items.iter().partition(|i| is_note(i));
    let mut lines = vec![sense_pattern(sense), meanings.join(if source(sense) == "WordNet" { "; " } else { comma }), notes.join(comma)];
    match &sense.written {
        Some(w) => lines.extend([w.definition, sense.examples.first().copied().unwrap_or(""), w.example_mm].map(String::from)),
        None => lines.extend(sense.examples.iter().map(|s| s.to_string())),
    }
    lines.retain(|l| !l.is_empty());
    lines
}

/// An entry as plain text for the clipboard, laid out as the detail pane shows it: the word and
/// its pronunciation, its word forms, its senses numbered under each part of speech, then its
/// opposites and synonyms.
pub fn entry_text(word: &str, english: bool, d: &Details) -> String {
    let comma = if english { "\u{104A} " } else { ", " };
    let mut out = vec![if d.pron.is_empty() { word.to_string() } else { format!("{word}  {}", d.pron) }];
    for form in &d.forms {
        out.push(String::new());
        if !form.pos.is_empty() {
            out.push(form.pos.to_string());
        }
        out.push(format!("{} of {}", form.kind, form.headword));
        if !form.items.is_empty() {
            out.push(form.items.join(comma));
        }
    }
    let mut group = None;
    let (mut number, mut numbered) = (0, false);
    for (k, sense) in d.senses.iter().enumerate() {
        let from = source(sense);
        if group != Some((from, sense.pos)) {
            let same = |s: &&Sense| (source(s), s.pos) == (from, sense.pos);
            numbered = d.senses[k..].iter().take_while(same).count() > 1;
            out.push(String::new());
            let name = group_name(from, sense.pos);
            if !name.is_empty() {
                out.push(name);
            }
            group = Some((from, sense.pos));
            number = 0;
        }
        number += 1;
        for (n, line) in sense_lines(sense, english).into_iter().enumerate() {
            out.push(match (numbered, n) {
                (true, 0) => format!("{number}. {line}"),
                (true, _) => format!("   {line}"),
                (false, _) => line,
            });
        }
    }
    for (name, groups) in [("Opposites", &d.antonyms), ("Synonyms", &d.synonyms)] {
        if !groups.is_empty() {
            out.push(String::new());
            out.push(name.to_string());
            out.extend(groups.iter().map(|(pos, words)| format!("{pos}: {}", words.join(", "))));
        }
    }
    out.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn all() -> &'static [Entry] {
        static ALL: OnceLock<Vec<Entry>> = OnceLock::new();
        ALL.get_or_init(embedded)
    }

    /// Every meaning, in order.
    fn items(e: &Entry) -> Vec<&'static str> {
        e.details().senses.into_iter().flat_map(|s| s.items).collect()
    }

    fn entry(kind: Kind, word: &str) -> &'static Entry {
        all().iter().find(|e| e.kind == kind && e.word == word).unwrap()
    }

    fn first(query: &str, group: Group) -> Option<&'static str> {
        search(all(), query).iter().find(|h| h.group == group).map(|h| all()[h.entry].word)
    }

    #[test]
    fn embedded_dictionary_has_both_sides() {
        let a = all();
        let myanmar: Vec<&Entry> = a.iter().filter(|e| e.kind == Kind::Myanmar).collect();
        let english: Vec<&Entry> = a.iter().filter(|e| e.kind == Kind::English).collect();
        assert_eq!(myanmar.len(), 41_454);
        assert_eq!(myanmar.iter().filter(|e| !items(e).is_empty()).count(), 26_094);
        // 43,552 from AKK, and 10,952 that only the written senses and word forms have
        assert_eq!(english.len(), 54_495);
        let details: Vec<Details> = english.iter().map(|e| e.details()).collect();
        assert_eq!(details.iter().filter(|d| !d.pron.is_empty()).count(), 29_359, "from the CMU Pronouncing Dictionary");
        assert_eq!(details.iter().filter(|d| d.senses.iter().any(|s| !s.examples.is_empty())).count(), 37_807);
        assert_eq!(details.iter().filter(|d| !d.synonyms.is_empty()).count(), 25_063);
        assert_eq!(details.iter().flat_map(|d| &d.senses).filter(|s| s.written.is_some()).count(), 65_522);
        assert_eq!(details.iter().map(|d| d.forms.len()).sum::<usize>(), 9_636);
        assert_eq!(details.iter().filter(|d| !d.antonyms.is_empty()).count(), 3_886);
        assert_eq!(details.iter().filter(|d| !d.phrases.is_empty()).count(), 6_822);
        for e in a {
            assert!(!e.word.is_empty());
            assert!(!e.word.contains('\u{200B}'), "{}", e.word);
            // a written sense always has its definition; a few have no Myanmar meaning that reads as one
            assert!(e.details().senses.iter().all(|s| s.written.as_ref().map_or(!s.items.is_empty(), |w| !w.definition.is_empty())), "{}", e.word);
        }
    }

    #[test]
    fn parses_records() {
        let e = load("E\tgood\nP\t/ɡʊd/\nS\tadjective\t\tကောင်းသော|လိမ္မာသော\nS\tadjective\tat sth\tစွမ်းသော\tGood at maths.|Good at it.\nY\tadverb\twell|soundly\nM\tမျက်နှာ\nS\tnoun\t\tface|surface\n");
        assert_eq!((e.len(), e[0].kind, e[1].kind), (2, Kind::English, Kind::Myanmar));
        let (good, face) = (e[0].details(), e[1].details());
        assert_eq!((good.pron, face.pron), ("/ɡʊd/", ""));
        assert_eq!(good.senses[1].label, "at sth");
        assert!(good.senses[0].examples.is_empty());
        assert_eq!(good.senses[1].examples, vec!["Good at maths.", "Good at it."]);
        assert_eq!(items(&e[0]), vec!["ကောင်းသော", "လိမ္မာသော", "စွမ်းသော"]);
        assert_eq!(good.synonyms[0], ("adverb", vec!["well", "soundly"]));
        assert_eq!(items(&e[1]), vec!["face", "surface"]);
        assert_eq!(e[1].mm.as_deref().unwrap().terms, vec!["face".into(), "surface".into()]);

        let e = load("E\tgood\nS\tadjective\t\tကောင်းသော\nD\tadjective\tat sth\tinformal\tတော်သော|ကျွမ်းသော\table to do something well\tShe is good at maths.\tသူ သင်္ချာ တော်တယ်။\n");
        let senses = e[0].details().senses;
        assert!(senses[0].written.is_none());
        let s = &senses[1];
        let w = s.written.as_ref().unwrap();
        assert_eq!((s.pos, s.label, w.labels), ("adjective", "at sth", "informal"));
        assert_eq!(s.items, vec!["တော်သော", "ကျွမ်းသော"]);
        assert_eq!((w.definition, s.examples.clone(), w.example_mm), ("able to do something well", vec!["She is good at maths."], "သူ သင်္ချာ တော်တယ်။"));

        let e = load("E\twent\nF\tverb\tpast tense\tgo\tသွားခဲ့\nM\tရုပ်ရှင်ရုံ\nS\tnoun\t\tcinema\nR\tnoun\tcinema\ta theatre where films are shown\n");
        let form = &e[0].details().forms[0];
        assert_eq!((form.pos, form.kind, form.headword, form.items.clone()), ("verb", "past tense", "go", vec!["သွားခဲ့"]));
        assert!(e[0].details().senses.is_empty());
        let r = &e[1].details().senses[1];
        assert_eq!((r.pos, r.items.clone(), r.written.as_ref().unwrap().definition), ("noun", vec!["cinema"], "a theatre where films are shown"));
        assert_eq!(e[1].mm.as_deref().unwrap().terms, vec!["cinema".into(), "cinema".into()], "its English headword is found too");

        let e = load("E\tgood\nZ\t61\nS\tadjective\t\tကောင်းသော\nA\tadjective\tbad|evil\nW\tfor good|as good as\n");
        let good = e[0].details();
        assert_eq!(e[0].common(), 61);
        assert_eq!(good.antonyms, vec![("adjective", vec!["bad", "evil"])]);
        assert_eq!(good.phrases, vec!["for good", "as good as"]);
    }

    #[test]
    fn english_entries_carry_opposites_phrases_and_how_common_they_are() {
        let good = entry(Kind::English, "good");
        assert!(good.details().antonyms.iter().any(|(pos, words)| *pos == "adjective" && words.contains(&"bad")));
        assert!(entry(Kind::English, "bay").details().phrases.contains(&"hold/keep sb/sth at bay"));
        assert!(good.common() >= 60 && entry(Kind::English, "zinnia").common() < 30);
        // the more common word first among those that match alike: take before taka
        assert_eq!(first("tak", Group::English), Some("take"));
    }

    #[test]
    fn english_forms_point_to_their_headword() {
        let went = entry(Kind::English, "went").details();
        assert!(went.forms.iter().any(|f| (f.kind, f.headword) == ("past tense", "go")));
        assert!(all().iter().any(|e| e.kind == Kind::English && e.word == "go"), "the headword is there to look up");
    }

    #[test]
    fn myanmar_words_get_the_written_senses_turned_around() {
        let senses = entry(Kind::Myanmar, "ရုပ်ရှင်ရုံ").details().senses;
        let r = senses.iter().find(|s| s.written.is_some() && s.items == ["cinema"]).unwrap();
        assert_eq!(r.written.as_ref().unwrap().definition, "a theatre where films are shown");
        let first = senses.iter().position(|s| s.written.is_some()).unwrap();
        assert!(senses[..first].iter().all(|s| s.label.is_empty()), "after MyOrdbok's and AKK's");
    }

    #[test]
    fn english_entries_carry_written_senses_after_akk() {
        let senses = entry(Kind::English, "sibilant").details().senses;
        let first = senses.iter().position(|s| s.written.is_some()).unwrap();
        assert!(first > 0 && senses[..first].iter().all(|s| s.label.is_empty()), "after AKK's meanings");
        assert!(senses[first..].iter().skip_while(|s| s.written.is_some()).all(|s| s.written.is_none()), "all together");
        assert!(senses[first..].iter().any(|s| s.label == "WordNet"), "before WordNet's");
        assert!(senses[first].written.as_ref().unwrap().definition.starts_with("hissing"));
        assert!(senses[first..].iter().any(|s| s.items.contains(&"ထိုဗျည်းအက္ခရာ")), "a meaning as corrected in the review");
        // a headword only the written senses have is an entry of its own
        let week = entry(Kind::English, "this week").details();
        assert!(!week.senses.is_empty() && week.senses.iter().all(|s| s.written.is_some()));
    }

    #[test]
    fn english_entries_carry_patterns_and_synonyms() {
        let good = entry(Kind::English, "good").details();
        assert_eq!(good.senses[0].items[0], "ကောင်းသော");
        assert!(good.senses.iter().any(|s| s.label == "at sth/doing sth"));
        assert!(good.senses.iter().all(|s| s.label != "Ornagai"), "Ornagai is no longer a source");
        assert!(good.synonyms.iter().any(|(pos, words)| *pos == "adjective" && words.contains(&"estimable")));
    }

    #[test]
    fn myanmar_words_get_english_from_akk_turned_around() {
        let face = entry(Kind::Myanmar, "မျက်နှာ");
        assert!(items(face).contains(&"face"));
        assert_eq!(items(entry(Kind::Myanmar, "မျက်နှာကြက်")).first(), Some(&"ceiling"), "the word itself as the meaning ranks first");
    }

    #[test]
    fn myanmar_words_get_english_from_wiktionary() {
        let truck = entry(Kind::Myanmar, "ကုန်ကား").details();
        assert_eq!(truck.pron, "/kòʊɴɡá/");
        assert_eq!((truck.senses[0].pos, truck.senses[0].label), ("noun", "Wiktionary"));
        assert_eq!(truck.senses[0].items, vec!["truck", "lorry"], "a gloss of short words split, so each is a link");
        assert!(search(all(), "lorry").iter().any(|h| h.group == Group::Meaning && all()[h.entry].word == "ကုန်ကား"));
        let tui = entry(Kind::Myanmar, "တို့").details();
        assert!(tui.senses[0].label.is_empty(), "MyOrdbok's meanings first");
        assert!(tui.senses.iter().any(|s| (s.pos, s.label) == ("suffix", "Wiktionary")), "-တို့ goes under တို့");
        // Each part of speech once, so the pane has one heading for it.
        for e in all().iter().filter(|e| e.kind == Kind::Myanmar) {
            let d = e.details();
            let pos: Vec<&str> = d.senses.iter().filter(|s| s.label == "Wiktionary").map(|s| s.pos).collect();
            let runs = pos.iter().enumerate().filter(|&(i, p)| i == 0 || pos[i - 1] != *p).count();
            let distinct = pos.iter().collect::<std::collections::HashSet<_>>().len();
            assert_eq!(runs, distinct, "{}", e.word);
        }
    }

    #[test]
    fn myanmar_words_get_english_from_saidict_converted_from_zawgyi() {
        // SaiDict writes ေျခသလုံး.
        let calf = entry(Kind::Myanmar, "ခြေသလုံး").details();
        assert_eq!((calf.senses[0].pos, calf.senses[0].label, calf.senses[0].items.clone()), ("noun", "SaiDict", vec!["calf"]));
        // ခုခံသည် and ကောင်းသော go under ခုခံ and ကောင်း.
        let words: std::collections::HashSet<&str> =
            all().iter().filter(|e| e.kind == Kind::Myanmar).map(|e| e.word).collect();
        assert!(words.contains("ခုခံ") && !words.contains("ခုခံသည်") && !words.contains("ကောင်းသော"));
        // No word left looking like Zawgyi: a sign first, ္ as asat, or its glyph code points.
        for w in words.iter().filter(|w| w.chars().count() > 1) {
            let c: Vec<char> = w.chars().collect();
            assert!(!matches!(c[0], '\u{1031}' | '\u{103B}' | '\u{103C}'), "{w}");
            assert!(!c.iter().any(|&c| ('\u{1060}'..='\u{1097}').contains(&c)), "{w}");
            assert!(c.windows(2).all(|p| p[0] != '\u{1039}' || ('\u{1000}'..='\u{1021}').contains(&p[1])), "{w}");
        }
    }

    #[test]
    fn english_entries_carry_wordnet_definitions() {
        let good = entry(Kind::English, "good").details();
        let first = good.senses.iter().position(|s| s.label == "WordNet").unwrap();
        assert!(good.senses[..first].iter().all(|s| s.label != "WordNet"), "after AKK's meanings and the written senses");
        assert_eq!((good.senses[first].pos, good.senses[first].items.clone()), ("noun", vec!["benefit"]));
        assert_eq!(good.senses[first].examples, vec!["for your own good", "what's the good of worrying?"]);
        let verbs = |w: &str| entry(Kind::English, w).details().senses.iter().filter(|s| (s.label, s.pos) == ("WordNet", "verb")).count();
        assert_eq!(verbs("set"), 12, "at most 12 for a part of speech");
    }

    #[test]
    fn words_with_no_english_show_what_they_are_made_of() {
        let juice = entry(Kind::Myanmar, "ပန်းရည်").details();
        assert!(juice.senses.is_empty());
        assert_eq!(juice.parts.iter().map(|p| p.0).collect::<Vec<_>>(), vec!["ပန်း", "ရည်"]);
        assert!(juice.parts.iter().all(|(_, meanings)| (1..=4).contains(&meanings.len())));
        // Parts only for words with no English, and every part has English.
        let myanmar: Vec<(&str, Details)> =
            all().iter().filter(|e| e.kind == Kind::Myanmar).map(|e| (e.word, e.details())).collect();
        let with_english: std::collections::HashSet<&str> =
            myanmar.iter().filter(|(_, d)| !d.senses.is_empty()).map(|(w, _)| *w).collect();
        for (word, d) in &myanmar {
            assert!(d.parts.is_empty() || d.senses.is_empty(), "{word}");
            assert!(d.parts.iter().all(|(p, _)| with_english.contains(p)), "{word}");
            assert_eq!(d.parts.iter().map(|p| p.0).collect::<String>(), if d.parts.is_empty() { String::new() } else { word.to_string() });
        }
        assert!(entry(Kind::Myanmar, "ဂိ").details().parts.is_empty(), "never cut inside a syllable");
    }

    #[test]
    fn tall_and_short_aa_follow_the_letter() {
        let words: std::collections::HashSet<&str> =
            all().iter().filter(|e| e.kind == Kind::Myanmar).map(|e| e.word).collect();
        assert!(words.contains("ဒါပေါ့") && !words.contains("ဒါပော့"), "Wiktionary's ဒါပော့");
        assert!(words.contains("ဓား") && !words.contains("ဓါး"), "the word lists' ဓါး");
        assert!(words.contains("ဥပေက္ခာ"), "a stacked letter keeps its short aa");
        let era = entry(Kind::Myanmar, "သက္ကရာဇ်").details();
        assert!(era.senses.iter().flat_map(|s| &s.items).any(|i| i.contains("ဒေါဒေါရသ")));
    }

    #[test]
    fn english_search_lists_headwords_then_myanmar_words() {
        let hits = search(all(), "good");
        assert_eq!(all()[hits[0].entry].word, "good");
        assert_eq!(hits[0].group, Group::English);
        let first_meaning = hits.iter().position(|h| h.group == Group::Meaning).unwrap();
        assert!(hits[..first_meaning].iter().all(|h| h.group == Group::English));
        assert!(hits[first_meaning..].iter().all(|h| h.group == Group::Meaning));
        assert_eq!(first("lose face", Group::Meaning), Some("မျက်နှာပျက်"));
        assert_eq!(first("  GOOD  ", Group::English), Some("good"));
    }

    #[test]
    fn myanmar_search_and_suggestions() {
        assert_eq!(first("မျက်နှာ", Group::Starts), Some("မျက်နှာ"));
        assert!(search(all(), "မျက်နှာ").iter().all(|h| all()[h.entry].kind == Kind::Myanmar));
        assert!(search(all(), "ရုံကြည်").iter().all(|h| h.group == Group::Suggest));
        assert!(search(all(), "ရုံကြည်").iter().any(|h| all()[h.entry].word == "ယုံကြည်"));
    }

    #[test]
    fn finds_exact_entries_on_either_side() {
        assert_eq!(find(all(), "Good").map(|i| (all()[i].kind, all()[i].word)), Some((Kind::English, "good")));
        assert_eq!(find(all(), "မျက်\u{200B}နှာ").map(|i| all()[i].word), Some("မျက်နှာ"));
        assert!(find(all(), " ").is_none());
    }

    #[test]
    fn ranks_whole_words_first() {
        assert_eq!(rank("face", "face"), Some(0));
        assert_eq!(rank("face towards", "face"), Some(1));
        assert_eq!(rank("lose face", "face"), Some(2));
        assert_eq!(rank("faces", "face"), Some(3));
        assert_eq!(rank("surface", "face"), None);
    }

    #[test]
    fn clicked_meanings_look_up_the_word_itself() {
        assert_eq!(lookup_form(all(), "ကောင်းသော"), "ကောင်း", "the adjective ending dropped");
        assert_eq!(lookup_form(all(), "ပယ်ပယ် နယ်နယ် [ဖြစ်သော]"), "ပယ်ပယ် နယ်နယ်", "the note in brackets dropped");
        assert_eq!(lookup_form(all(), "မျက်နှာ"), "မျက်နှာ", "a word in the list as it is");
        assert_eq!(lookup_form(all(), "trade good"), "trade good");
        assert_eq!(lookup_form(all(), "(ချီးကျူးစကား)"), "(ချီးကျူးစကား)", "all note: kept rather than empty");
        assert_eq!(lookup_form(all(), "to dance"), "dance", "Wiktionary's verb");
        assert_eq!(lookup_form(all(), "a dance"), "dance", "Wiktionary's noun");
        assert_eq!(lookup_form(all(), "(old spelling) Wikipedia"), "Wikipedia");
        assert_eq!(lookup_form(all(), "the Konbaung era, the era encompassing the dynasty"), "the Konbaung era, the era encompassing the dynasty");
        assert_eq!(lookup_form(all(), "alternative spelling of တစ် (tac, “one (numeral)”)"), "တစ်", "the Myanmar word it names");
        assert_eq!(lookup_form(all(), "not (used with ဘူး or နဲ့)"), "not", "Myanmar only in the note");
    }

    #[test]
    fn nothing_for_empty_text() {
        assert!(search(all(), "").is_empty());
        assert!(search(all(), "   ").is_empty());
    }
}
