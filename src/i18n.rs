//! Language, translation and the shape of sentences outside English.
//!
//! The key of a sentence is its English source. That keeps every call site
//! readable and makes a missing translation fall back to exactly what the app
//! says today. Tables are TOML so placeholders and plurals can be checked as
//! data instead of by convention.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

/// a language the app itself can be had in
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Language {
    #[default]
    English,
    Japanese,
    /// English made a third longer, only for pictures that show what is cut
    /// off. It is generated from the English table and never offered as a
    /// language to choose.
    Pseudo,
}

/// what you chose in Settings; System follows the computer
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LanguageChoice {
    #[default]
    System,
    English,
    Japanese,
}

impl LanguageChoice {
    pub const ALL: [LanguageChoice; 3] = [LanguageChoice::System, LanguageChoice::English, LanguageChoice::Japanese];

    pub fn name(self) -> &'static str {
        match self {
            LanguageChoice::System => say("System"),
            // each by its own name, to be found by somebody lost in the other
            LanguageChoice::English => "English",
            LanguageChoice::Japanese => "日本語",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Wording {
    Text(String),
    Plural { one: String, other: String },
}

impl Wording {
    fn text(&self, count: Option<i64>) -> &str {
        match self {
            Wording::Text(text) => text,
            Wording::Plural { one, other } => {
                if count == Some(1) { one } else { other }
            }
        }
    }

    fn gaps(&self) -> BTreeSet<String> {
        match self {
            Wording::Text(text) => gaps_in(text),
            Wording::Plural { one, other } => gaps_in(one).into_iter().chain(gaps_in(other)).collect(),
        }
    }
}

type Table = HashMap<String, Wording>;

static TABLES: OnceLock<HashMap<Language, Table>> = OnceLock::new();

const ENGLISH: u8 = 0;
const JAPANESE: u8 = 1;
const PSEUDO: u8 = 2;
static CURRENT: AtomicU8 = AtomicU8::new(ENGLISH);

fn number(language: Language) -> u8 {
    match language {
        Language::English => ENGLISH,
        Language::Japanese => JAPANESE,
        Language::Pseudo => PSEUDO,
    }
}

fn language(number: u8) -> Language {
    match number {
        JAPANESE => Language::Japanese,
        PSEUDO => Language::Pseudo,
        _ => Language::English,
    }
}

const CONTEXT: char = '\u{4}';

fn plural(forms: &toml::map::Map<String, toml::Value>) -> bool {
    forms.contains_key("other") && forms.keys().all(|name| matches!(name.as_str(), "one" | "other"))
}

fn read_wording(key: &str, value: &toml::Value) -> Wording {
    match value {
        toml::Value::String(text) => Wording::Text(text.clone()),
        toml::Value::Table(forms) if plural(forms) => {
            let form = |name| forms.get(name).and_then(toml::Value::as_str).map(str::to_string);
            let other = form("other").unwrap_or_else(|| panic!("“{key}” has no other form"));
            Wording::Plural { one: form("one").unwrap_or_else(|| other.clone()), other }
        }
        _ => panic!("“{key}” is neither a sentence nor plural forms"),
    }
}

fn read(source: &'static str) -> Table {
    let parsed: toml::Value = toml::from_str(source).expect("a bundled language table must parse");
    let mut out = Table::new();
    for (key, value) in parsed.as_table().expect("a language table is a table") {
        match value {
            toml::Value::Table(context) if !plural(context) => {
                for (inner, value) in context {
                    if let toml::Value::Table(forms) = value {
                        assert!(plural(forms), "“{key}” is neither a context nor plural forms");
                    }
                    out.insert(format!("{key}{CONTEXT}{inner}"), read_wording(inner, value));
                }
            }
            _ => {
                out.insert(key.clone(), read_wording(key, value));
            }
        }
    }
    out
}

fn contextual(context: &str, key: &str) -> String {
    format!("{context}{CONTEXT}{key}")
}

#[cfg(test)]
fn without_context(key: &str) -> &str {
    key.split_once(CONTEXT).map_or(key, |(_, base)| base)
}

/// English, a third longer, with its gaps exactly where they were. Screens
/// drawn in this language show what happens when Spanish or another language
/// needs more room, without maintaining a table nobody reads.
fn stretch(text: &str) -> String {
    let more = (text.chars().count() as f32 / 3.0).ceil() as usize;
    let tail: String = "x".repeat(more);
    match text.strip_suffix(|c| matches!(c, '.' | '!' | '?' | '。' | '！' | '？')) {
        Some(before) => format!("{before}{tail}{}", &text[before.len()..]),
        None => format!("{text}{tail}"),
    }
}

fn pseudo(english: &Table) -> Table {
    english
        .iter()
        .map(|(key, wording)| {
            let wording = match wording {
                Wording::Text(text) => Wording::Text(stretch(text)),
                Wording::Plural { one, other } => Wording::Plural { one: stretch(one), other: stretch(other) },
            };
            (key.clone(), wording)
        })
        .collect()
}

fn tables() -> &'static HashMap<Language, Table> {
    TABLES.get_or_init(|| {
        let english = read(include_str!("../assets/words/en.toml"));
        let pseudo = pseudo(&english);
        HashMap::from([
            (Language::English, english),
            (Language::Japanese, read(include_str!("../assets/words/ja.toml"))),
            (Language::Pseudo, pseudo),
        ])
    })
}

fn table(language: Language) -> &'static Table {
    &tables()[&language]
}

fn wording(language: Language, key: &str) -> Option<&'static Wording> {
    table(language).get(key).or_else(|| table(Language::English).get(key))
}

/// the language in use on this thread; the interface is drawn on one
pub fn current() -> Language {
    language(CURRENT.load(Ordering::Relaxed))
}

/// make the interface follow what Settings says
pub fn apply(choice: LanguageChoice) {
    let language = match choice {
        LanguageChoice::System => system_language(),
        LanguageChoice::English => Language::English,
        LanguageChoice::Japanese => Language::Japanese,
    };
    CURRENT.store(number(language), Ordering::Relaxed);
}

/// the language of the computer, if it is one we have
pub fn system_language() -> Language {
    if let Some(language) = std::env::var("UTAKEY_LANGUAGE").ok().and_then(|tag| language_of_tag(&tag)) {
        return language;
    }
    platform_tag().and_then(|tag| language_of_tag(&tag)).unwrap_or_default()
}

fn language_of_tag(tag: &str) -> Option<Language> {
    let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
    let first = tag.split(['-', '.', '@', ':']).next()?;
    match first {
        "en" => Some(Language::English),
        "ja" => Some(Language::Japanese),
        "xx" | "pseudo" => Some(Language::Pseudo),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn platform_tag() -> Option<String> {
    objc2_foundation::NSLocale::preferredLanguages().firstObject().map(|tag| tag.to_string())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_tag() -> Option<String> {
    for name in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Some(tag) = std::env::var(name).ok().filter(|tag| !tag.trim().is_empty()) {
            return Some(tag);
        }
    }
    None
}

#[cfg(windows)]
fn platform_tag() -> Option<String> {
    // GetUserDefaultUILanguage returns a LANGID: the primary language is its low ten bits.
    unsafe extern "C" {
        fn GetUserDefaultUILanguage() -> u16;
    }
    const LANG_ENGLISH: u16 = 0x09;
    const LANG_JAPANESE: u16 = 0x11;
    match unsafe { GetUserDefaultUILanguage() } & 0x3ff {
        LANG_ENGLISH => Some("en".into()),
        LANG_JAPANESE => Some("ja".into()),
        _ => None,
    }
}

/// the sentence for `key` in one language, or English where it is missing
fn say_in(language: Language, key: &str) -> &str {
    match wording(language, key) {
        Some(Wording::Text(text)) => text,
        Some(Wording::Plural { other, .. }) => other,
        None => key,
    }
}

/// the sentence for `key` in the current language, or English where it is missing
pub fn say(key: &str) -> &str {
    say_in(current(), key)
}

/// the sentence for `key` in one context. Where the context has no entry of
/// its own, the ordinary key remains the fallback, so a context is only table
/// entries for the languages in which a word genuinely changes.
pub fn say_ctx<'a>(context: &str, key: &'a str) -> &'a str {
    say_ctx_in(current(), context, key)
}

fn say_ctx_in<'a>(language: Language, context: &str, key: &'a str) -> &'a str {
    let key_in_context = contextual(context, key);
    match wording(language, &key_in_context) {
        Some(Wording::Text(text)) => text,
        Some(Wording::Plural { other, .. }) => other,
        None => say_in(language, key),
    }
}

fn render_in(language: Language, key: &str, args: &[(&str, &dyn Display)]) -> String {
    let values: HashMap<&str, String> = args.iter().map(|(name, value)| (*name, value.to_string())).collect();
    let count = values.get("n").and_then(|n| n.parse().ok());
    let template = wording(language, key).map_or(key, |wording| wording.text(count));
    fill(template, &values)
}

fn format_in(language: Language, key: &'static str, args: &[(&str, &dyn Display)]) -> String {
    render_in(language, key, args)
}

/// fill the named gaps of a whole sentence. When its table entry has plural
/// forms, a gap called `n` chooses between them.
pub fn format(key: &'static str, args: &[(&str, &dyn Display)]) -> String {
    format_in(current(), key, args)
}

/// fill the gaps of a sentence in one context, falling back to the ordinary
/// key as `say_ctx` does
pub fn format_ctx(context: &str, key: &'static str, args: &[(&str, &dyn Display)]) -> String {
    let key_in_context = contextual(context, key);
    if wording(current(), &key_in_context).is_some() {
        render_in(current(), &key_in_context, args)
    } else {
        format_in(current(), key, args)
    }
}

fn fill(template: &str, values: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let before = &rest[..open];
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else {
            out.push_str(rest);
            return out;
        };
        let name = &after_open[..close];
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.push_str(before);
            out.push('{');
            rest = after_open;
            continue;
        }
        out.push_str(before);
        match values.get(name) {
            Some(value) => out.push_str(value),
            None => {
                out.push('{');
                out.push_str(name);
                out.push('}');
            }
        }
        rest = &after_open[close + 1..];
    }
    out.push_str(rest);
    out
}

fn gaps_in(template: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find('}') else { break };
        let name = &after_open[..close];
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            out.insert(name.to_string());
        }
        rest = &after_open[close + 1..];
    }
    out
}

/// differences between the bundled tables, for validation
pub fn compare_tables() -> Vec<String> {
    let mut problems = Vec::new();
    let languages = [Language::English, Language::Japanese];
    let english = table(Language::English);
    for language in languages.into_iter().filter(|language| *language != Language::English) {
        let other = table(language);
        for key in english.keys() {
            if !other.contains_key(key) {
                problems.push(format!("{language:?} lacks “{key}”"));
            }
        }
        for key in other.keys() {
            if !english.contains_key(key) {
                problems.push(format!("{language:?} has unused “{key}”"));
            }
        }
        for (key, en) in english {
            if let Some(ja) = other.get(key) {
                if en.gaps() != ja.gaps() {
                    problems.push(format!("“{key}” has gaps {:?} in English and {:?} in {language:?}", en.gaps(), ja.gaps()));
                }
            }
        }
    }
    problems.sort();
    problems
}

/// turn a search string into the form compared with titles and names
pub fn search_fold(text: &str) -> String {
    composed(text).chars().flat_map(char::to_lowercase).map(katakana).map(width).filter_map(plain).collect()
}

/// A Mac can write が in a file's name as か and then its two dots. Make them
/// one letter again, as a keyboard types it.
fn composed(text: &str) -> String {
    let mut all = String::with_capacity(text.len());
    for c in text.chars() {
        let joined = all.chars().next_back().and_then(|before| with_mark(before, c));
        match joined {
            Some(joined) => {
                all.pop();
                all.push(joined);
            }
            None => all.push(c),
        }
    }
    all
}

/// the one letter for a kana followed by two dots or a small circle
fn with_mark(kana: char, mark: char) -> Option<char> {
    // katakana stand 0x60 after hiragana, with the same letters in the same order
    let code = kana as u32;
    let shift = if (0x30a1..=0x30fe).contains(&code) { 0x60 } else { 0 };
    let plain = char::from_u32(code - shift)?;
    let up = match mark {
        '\u{3099}' if "かきくけこさしすせそたちつてとはひふへほゝ".contains(plain) => 1,
        '\u{309a}' if "はひふへほ".contains(plain) => 2,
        '\u{3099}' if kana == 'う' || kana == 'ウ' => return char::from_u32(if shift == 0 { 0x3094 } else { 0x30f4 }),
        _ => return None,
    };
    char::from_u32(code + up)
}

/// hiragana and katakana are the same letters in a search
fn katakana(c: char) -> char {
    match c {
        '\u{3041}'..='\u{3096}' => char::from_u32(c as u32 + 0x60).unwrap_or(c),
        _ => c,
    }
}

/// what a Japanese keyboard can make wide is still the letter or the space
fn width(c: char) -> char {
    match c {
        '\u{3000}' => ' ',
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        _ => c,
    }
}

fn plain(c: char) -> Option<char> {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => Some('a'),
        'é' | 'è' | 'ê' | 'ë' | 'ē' => Some('e'),
        'í' | 'ì' | 'î' | 'ï' | 'ī' => Some('i'),
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' => Some('o'),
        'ú' | 'ù' | 'û' | 'ü' | 'ū' => Some('u'),
        'ñ' => Some('n'),
        'ç' => Some('c'),
        'ý' | 'ÿ' => Some('y'),
        'æ' => Some('a'),
        'œ' => Some('o'),
        'ß' => Some('s'),
        c if c.is_alphanumeric() || c.is_whitespace() => Some(c),
        _ => None,
    }
}

/// A list in the ordinary shape of the language. This is one small piece of
/// grammar in one place, rather than commas and "and" scattered through the
/// interface.
pub fn list(items: &[String]) -> String {
    match current() {
        Language::Japanese => items.join("、"),
        Language::English | Language::Pseudo => match items {
            [] => String::new(),
            [one] => one.clone(),
            [first, second] => format!("{first} and {second}"),
            _ => format!("{} and {}", items[..items.len() - 1].join(", "), items[items.len() - 1]),
        },
    }
}

/// the decimal mark of the language in use. Spanish and several of the
/// languages this is being prepared for use a comma; English and Japanese do
/// not, so this is one place to extend rather than hundreds.
pub fn decimal_mark() -> char {
    match current() {
        Language::English | Language::Japanese | Language::Pseudo => '.',
    }
}

/// Several things one after another, without turning the last into a choice
/// or a sentence of its own. Japanese uses its ordinary enumeration comma.
pub fn series(items: &[String]) -> String {
    match current() {
        Language::Japanese => items.join("、"),
        Language::English | Language::Pseudo => items.join(", "),
    }
}

/// A choice of things in the ordinary shape of the language.
pub fn choice(items: &[String]) -> String {
    match current() {
        Language::Japanese => match items {
            [] => String::new(),
            [one] => one.clone(),
            [first, second] => format!("{first}または{second}"),
            _ => format!("{}、または{}", items[..items.len() - 1].join("、"), items[items.len() - 1]),
        },
        Language::English | Language::Pseudo => match items {
            [] => String::new(),
            [one] => one.clone(),
            [first, second] => format!("{first} or {second}"),
            _ => format!("{} or {}", items[..items.len() - 1].join(", "), items[items.len() - 1]),
        },
    }
}

/// a number with a fixed number of decimals, for use inside a translated
/// sentence
pub fn fixed(value: impl Into<f64>, decimals: usize) -> String {
    let out = format!("{0:.1$}", value.into(), decimals);
    match decimal_mark() {
        '.' => out,
        mark => out.replace('.', &mark.to_string()),
    }
}

/// a whole percent, with its sign in the shape of the language
pub fn percent(value: impl Into<f64>) -> String {
    let value = fixed(value, 0);
    format("{percent}%", &[("percent", &value as &dyn Display)])
}

/// a percent away from none in either direction, with a visible sign
pub fn signed_percent(value: impl Into<f64>) -> String {
    let value = value.into();
    if value == 0.0 {
        percent(0.0)
    } else {
        let magnitude = percent(value.abs());
        format!("{}{magnitude}", if value > 0.0 { "+" } else { "−" })
    }
}

/// a little more air between lines of Japanese
pub fn line_step(size: f32) -> f32 {
    let factor = if current() == Language::Japanese { 1.62 } else { 1.45 };
    (size * factor).round()
}

#[macro_export]
macro_rules! say {
    ($key:expr) => {
        $crate::i18n::say($key)
    };
    ($key:expr $(, $name:ident = $value:expr)+ $(,)?) => {{
        $crate::i18n::format($key, &[$( (stringify!($name), &$value as &dyn std::fmt::Display) ),+])
    }};
}

/// The same sentence in a named context, for the few English words whose
/// translation depends on where they stand. The context is machine-facing and
/// stays English; only the sentence it selects is translated.
#[macro_export]
macro_rules! say_ctx {
    ($context:expr, $key:expr) => {
        $crate::i18n::say_ctx($context, $key)
    };
    ($context:expr, $key:expr $(, $name:ident = $value:expr)+ $(,)?) => {{
        $crate::i18n::format_ctx($context, $key, &[$( (stringify!($name), &$value as &dyn std::fmt::Display) ),+])
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_written_apart_are_still_found() {
        // as a Mac writes ピアノ, が and ヴ in the name of a file
        assert_eq!(search_fold("ヒ\u{309a}アノ"), search_fold("ぴあの"));
        assert_eq!(search_fold("か\u{3099}っこう"), search_fold("がっこう"));
        assert_eq!(search_fold("ウ\u{3099}"), search_fold("ヴ"));
        assert_ne!(search_fold("か\u{3099}"), search_fold("か"));
    }

    #[cfg(test)]
    fn macro_body(source: &str, open: usize) -> Option<(&str, usize)> {
        if source.as_bytes().get(open) != Some(&b'(') {
            return None;
        }
        let mut depth = 0usize;
        let mut quoted = None;
        let mut escaped = false;
        for (at, c) in source[open..].char_indices() {
            if let Some(mark) = quoted {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == mark {
                    quoted = None;
                }
                continue;
            }
            match c {
                '\'' | '"' => quoted = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some((&source[open + 1..open + at], open + at + 1));
                    }
                }
                _ => {}
            }
        }
        None
    }

    #[cfg(test)]
    fn split_top_level(body: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let mut start = 0;
        let mut depth = 0usize;
        let mut quoted = None;
        let mut escaped = false;
        for (at, c) in body.char_indices() {
            if let Some(mark) = quoted {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == mark {
                    quoted = None;
                }
                continue;
            }
            match c {
                '\'' | '"' => quoted = Some(c),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    out.push(&body[start..at]);
                    start = at + 1;
                }
                _ => {}
            }
        }
        out.push(&body[start..]);
        out
    }

    #[cfg(test)]
    fn argument_name(part: &str) -> Option<&str> {
        let part = part.trim_start();
        let len = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').map(char::len_utf8).sum::<usize>();
        let name = &part[..len];
        let after = part[len..].trim_start();
        (!name.is_empty() && after.starts_with('=') && !after.starts_with("==")).then_some(name)
    }

    #[cfg(test)]
    fn keys_used_in_src() -> (BTreeSet<String>, Vec<(String, BTreeSet<String>)>) {
        fn walk(folder: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|end| end == "rs") {
                    out.push(path);
                }
            }
        }
        fn quoted_after(source: &str, at: usize) -> Option<(String, usize)> {
            let bytes = source.as_bytes();
            let mut i = at;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if bytes.get(i) != Some(&b'"') {
                return None;
            }
            i += 1;
            let mut out = String::new();
            while i < bytes.len() {
                match bytes[i] {
                    b'"' => return Some((out, i + 1)),
                    b'\\' if i + 1 < bytes.len() => {
                        let escaped = bytes[i + 1];
                        out.push(match escaped {
                            b'n' => '\n',
                            b'r' => '\r',
                            b't' => '\t',
                            b'\\' => '\\',
                            b'"' => '"',
                            other => other as char,
                        });
                        i += 2;
                    }
                    byte if byte.is_ascii() => {
                        out.push(byte as char);
                        i += 1;
                    }
                    _ => {
                        let c = source[i..].chars().next()?;
                        out.push(c);
                        i += c.len_utf8();
                    }
                }
            }
            None
        }
        fn second_string_after(source: &str, at: usize) -> Option<(String, usize)> {
            let bytes = source.as_bytes();
            let (_, end) = quoted_after(source, at)?;
            let mut comma = end;
            while comma < bytes.len() && bytes[comma].is_ascii_whitespace() {
                comma += 1;
            }
            if bytes.get(comma) != Some(&b',') {
                return None;
            }
            quoted_after(source, comma + 1)
        }

        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &mut files);
        let mut used = BTreeSet::new();
        let mut formatted = Vec::new();
        for file in files {
            let source = std::fs::read_to_string(&file).unwrap();
            // Test-only constants can appear in the middle of a file. Only a
            // test module marks the end of the production code it is written under.
            let end = source
                .match_indices("\n#[cfg(test)]")
                .filter(|(at, _)| {
                    let after = &source[at + "\n#[cfg(test)]".len()..];
                    let after = after.trim_start();
                    after.starts_with("mod ") || after.starts_with("pub mod ")
                })
                .map(|(at, _)| at + 1)
                .next()
                .unwrap_or(source.len());
            let source = &source[..end];
            // Bundled playing patterns are data: their English names make stable
            // ids, and Pattern::read translates them when they are shown. Count
            // the first two strings of each written tuple as interface text.
            if file.ends_with("src/studio/written.rs") {
                for line in source.lines() {
                    let line = line.trim_start();
                    if !line.starts_with("(\"") {
                        continue;
                    }
                    let mut at = 1;
                    for _ in 0..2 {
                        let Some((name, end)) = quoted_after(line, at) else { break };
                        used.insert(name);
                        at = end + 1;
                        while at < line.len() && line.as_bytes()[at].is_ascii_whitespace() {
                            at += 1;
                        }
                    }
                }
            }
            let bytes = source.as_bytes();
            for at in 0..bytes.len() {
                let starts_context = bytes[at..].starts_with(b"say_ctx(") || bytes[at..].starts_with(b"say_ctx!(");
                let starts_say = bytes[at..].starts_with(b"say(") || bytes[at..].starts_with(b"say!(");
                // Menu entries made by these helpers are translations too: their
                // first string is both the table key and the stable API name.
                let starts_keyed = bytes[at..].starts_with(b"item_key(") || bytes[at..].starts_with(b"more_key(");
                if !starts_context && !starts_say && !starts_keyed {
                    continue;
                }
                if at > 0 && (bytes[at - 1] == b'.' || bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_') {
                    continue;
                }
                let macro_form = if starts_context {
                    bytes[at..].starts_with(b"say_ctx!(")
                } else {
                    bytes[at..].starts_with(b"say!(")
                };
                let open = at
                    + if starts_context {
                        if macro_form { 9 } else { 8 }
                    } else if starts_keyed {
                        9
                    } else if macro_form {
                        5
                    } else {
                        4
                    };
                let (key, skipped) = if starts_context {
                    let Some((key, _)) = second_string_after(source, open) else { continue };
                    let Some((context, _)) = quoted_after(source, open) else { continue };
                    (contextual(&context, &key), 2)
                } else {
                    let Some((key, _)) = quoted_after(source, open) else { continue };
                    (key, 1)
                };
                if macro_form {
                    if let Some((body, _)) = macro_body(source, open - 1) {
                        let args = split_top_level(body).into_iter().skip(skipped).filter_map(argument_name).map(str::to_string).collect();
                        formatted.push((key.clone(), args));
                    }
                }
                if starts_context {
                    used.insert(without_context(&key).to_string());
                }
                used.insert(key);
            }
        }
        (used, formatted)
    }

    #[test]
    fn english_is_the_fallback_and_the_key_is_the_source_sentence() {
        assert_eq!(say_in(Language::English, "Practice"), "Practice");
        assert_eq!(say_in(Language::English, "A sentence that is not in the table"), "A sentence that is not in the table");
    }

    #[test]
    fn japanese_uses_the_same_key() {
        assert_eq!(say_in(Language::Japanese, "Practice"), "練習");
    }

    #[test]
    fn named_gaps_are_filled_as_whole_sentences() {
        let query = "canon";
        assert_eq!(format_in(Language::English, "Nothing called “{query}” in your library", &[("query", &query)]), "Nothing called “canon” in your library");
    }

    #[test]
    fn counts_pick_the_right_form() {
        let (one, two) = (1, 2);
        assert_eq!(format_in(Language::English, "{n} half steps higher", &[("n", &one)]), "1 half step higher");
        assert_eq!(format_in(Language::English, "{n} half steps lower", &[("n", &two)]), "2 half steps lower");
    }

    #[test]
    fn japanese_date_and_duration_words_are_whole_phrases() {
        assert_eq!(say_in(Language::Japanese, "Today"), "今日");
        assert_eq!(say_in(Language::Japanese, "Yesterday"), "昨日");
        assert_eq!(say_in(Language::Japanese, "Friday"), "金曜日");
        assert_eq!(say_in(Language::Japanese, "Last week"), "先週");
        let (one, two, minutes) = (1, 2, 90);
        assert_eq!(format_in(Language::Japanese, "{n} weeks ago", &[("n", &one)]), "1週間前");
        assert_eq!(format_in(Language::Japanese, "{n} weeks ago", &[("n", &two)]), "2週間前");
        assert_eq!(format_in(Language::Japanese, "{n} min", &[("n", &minutes)]), "90分");
    }

    #[test]
    fn tables_have_the_same_keys_and_gaps() {
        let problems = compare_tables();
        assert!(problems.is_empty(), "{problems:?}");
    }

    #[test]
    fn the_pseudo_language_is_longer_with_the_same_gaps() {
        let english = table(Language::English);
        let pseudo = table(Language::Pseudo);
        assert_eq!(english.len(), pseudo.len());
        for (key, wording) in english {
            assert_eq!(wording.gaps(), pseudo[key].gaps(), "{key}");
        }
        assert!(stretch("Practice").chars().count() >= "Practice".chars().count() * 4 / 3);
        assert_eq!(gaps_in(&stretch("Nothing called “{query}” in your library")), gaps_in("Nothing called “{query}” in your library"));
    }

    #[test]
    fn every_table_key_is_used_and_every_used_key_is_in_the_tables() {
        let (used, formatted) = keys_used_in_src();
        let english = table(Language::English);
        let mut problems = Vec::new();
        for key in &used {
            let missing = !english.contains_key(key);
            let contextual_fallback = key.contains(CONTEXT) && english.contains_key(without_context(key));
            if missing && !contextual_fallback {
                problems.push(format!("used but missing: {key}"));
            }
        }
        for key in english.keys() {
            if !used.contains(key) {
                problems.push(format!("in the table but unused: {key}"));
            }
        }
        for (key, args) in formatted {
            let wording = english.get(&key).or_else(|| english.get(without_context(&key)));
            if let Some(wording) = wording {
                if wording.gaps() != args {
                    problems.push(format!("“{key}” is filled with {args:?}, not its gaps {:?}", wording.gaps()));
                }
            }
        }
        problems.sort();
        assert!(problems.is_empty(), "{}", problems.iter().take(200).cloned().collect::<Vec<_>>().join("\n"));
    }

    #[test]
    fn contexts_keep_two_meanings_of_one_english_sentence_apart() {
        assert_eq!(say_ctx_in(Language::Japanese, "studio undo", "Tempo"), "テンポの変更");
        assert_eq!(say_in(Language::Japanese, "Tempo"), "テンポ");
        assert_eq!(say_ctx_in(Language::English, "studio undo", "Tempo"), "Tempo");
    }

    #[test]
    fn a_missing_context_falls_back_to_the_plain_sentence() {
        assert_eq!(say_ctx_in(Language::Japanese, "a context that is not there", "Practice"), "練習");
    }

    #[test]
    fn tags_name_languages() {
        assert_eq!(language_of_tag("en_GB"), Some(Language::English));
        assert_eq!(language_of_tag("ja-JP"), Some(Language::Japanese));
        assert_eq!(language_of_tag("ja_JP:en_US"), Some(Language::Japanese));
        assert_eq!(language_of_tag("xx"), Some(Language::Pseudo));
        assert_eq!(language_of_tag("es-MX"), None);
    }

    #[test]
    fn search_loses_accents_and_case() {
        assert_eq!(search_fold("Según Côte"), "segun cote");
        assert_eq!(search_fold("カノン"), "カノン");
        assert_eq!(search_fold("かのん"), "カノン");
        assert_eq!(search_fold("Ｋａｎｏｎ　Ｄ"), "kanon d");
    }
}
