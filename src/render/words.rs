//! Setting type. Sharps, flats and naturals come from the music font, since
//! the interface font hasn't got them. Japanese comes from the fonts bundled
//! for it; Korean, Greek and so on come from a font the computer has already.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use macroquad::prelude::*;

use super::gfx::pixels_per_point;

#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    Regular,
    Medium,
    /// titles, and whatever is chosen
    Semi,
}

pub const REGULAR: &[u8] = include_bytes!("../../assets/fonts/inter-v21-latin-regular.ttf");
pub const MEDIUM: &[u8] = include_bytes!("../../assets/fonts/inter-v21-latin-500.ttf");
pub const MUSIC: &[u8] = include_bytes!("../../assets/Bravura.otf");
pub const JP_REGULAR: &[u8] = include_bytes!("../../assets/fonts/noto-sans-jp-regular.otf");
pub const JP_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/noto-sans-jp-medium.otf");

#[derive(Clone)]
pub struct Fonts {
    regular: Font,
    medium: Font,
    jp_regular: Font,
    jp_medium: Font,
    pub music: Font,
    borrowed: Rc<RefCell<Borrowed>>,
}

/// Where a letter comes from
#[derive(Clone, Copy, PartialEq, Debug)]
enum Source {
    Ours,
    Music,
    /// the Japanese font that comes with the app
    Japanese,
    /// which of the computer's own fonts
    Theirs(usize),
}

/// Fonts that come with the computer, the first that has a letter being used
const THEIRS: &[&str] = if cfg!(target_os = "macos") {
    &[
        "/System/Library/Fonts/HelveticaNeue.ttc",
        "/System/Library/Fonts/ヒラギノ角ゴシック W4.ttc",
        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    ]
} else if cfg!(windows) {
    &[
        "C:/Windows/Fonts/segoeui.ttf",
        "C:/Windows/Fonts/YuGothM.ttc",
        "C:/Windows/Fonts/malgun.ttf",
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/msgothic.ttc",
    ]
} else {
    &[
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
    ]
};

/// What was found in them so far. None is opened before a letter needs it.
#[derive(Default)]
struct Borrowed {
    known: HashMap<char, Source>,
    letters: HashMap<usize, HashSet<u32>>,
    fonts: HashMap<usize, Font>,
}

/// every letter there is in a font
fn letters_in(font: &[u8]) -> HashSet<u32> {
    let mut all = HashSet::new();
    if let Some(map) = ttf_parser::Face::parse(font, 0).ok().and_then(|face| face.tables().cmap) {
        for table in map.subtables.into_iter().filter(|t| t.is_unicode()) {
            table.codepoints(|c| {
                if table.glyph_index(c).is_some_and(|glyph| glyph.0 != 0) {
                    all.insert(c);
                }
            });
        }
    }
    all
}

impl Borrowed {
    fn source(&mut self, ch: char) -> Source {
        if ch.is_ascii() {
            return Source::Ours;
        }
        if is_accidental(ch) {
            return Source::Music;
        }
        if let Some(known) = self.known.get(&ch) {
            return *known;
        }
        // Chinese has letters that the Japanese font lacks
        if is_japanese(ch) && ttf_parser::Face::parse(JP_REGULAR, 0).is_ok_and(|face| face.glyph_index(ch).is_some()) {
            self.known.insert(ch, Source::Japanese);
            return Source::Japanese;
        }
        let ours = ttf_parser::Face::parse(REGULAR, 0).is_ok_and(|face| face.glyph_index(ch).is_some());
        let mut theirs = || {
            (0..THEIRS.len()).find(|i| {
                let letters = self.letters.entry(*i).or_insert_with(|| std::fs::read(THEIRS[*i]).map(|font| letters_in(&font)).unwrap_or_default());
                letters.contains(&(ch as u32))
            })
        };
        let source = if ours { Source::Ours } else { theirs().map_or(Source::Ours, Source::Theirs) };
        self.known.insert(ch, source);
        source
    }

    /// one of the computer's fonts, opened when it is first asked for
    fn font(&mut self, which: usize) -> Option<Font> {
        if let Some(font) = self.fonts.get(&which) {
            return Some(font.clone());
        }
        let loaded = std::fs::read(THEIRS[which]).ok().and_then(|bytes| load(&bytes));
        match &loaded {
            Some(font) => _ = self.fonts.insert(which, font.clone()),
            // it can't be used after all, so don't come back to it
            None => {
                self.letters.insert(which, HashSet::new());
                self.known.retain(|_, source| *source != Source::Theirs(which));
            }
        }
        loaded
    }
}

fn load(bytes: &[u8]) -> Option<Font> {
    let mut font = load_ttf_font_from_bytes(bytes).ok()?;
    font.set_filter(FilterMode::Linear);
    Some(font)
}

/// Letters are drawn from a copy at least twice their size, so they can sit
/// between pixels without going soft. The library counts the window's own
/// pixels by itself, even when something else is being drawn on.
fn raster(size: f32) -> (u16, f32) {
    let finer = pixels_per_point().clamp(2.0, 4.0) / screen_dpi_scale();
    let pixels = (size * finer).round().max(1.0);
    (pixels as u16, size / pixels)
}

/// how much nearer to each other the letters of a title stand
fn closer(size: f32, weight: Weight) -> f32 {
    match weight {
        Weight::Semi => -size * ((size - 12.0) * 0.0018).clamp(0.0, 0.03),
        _ => 0.0,
    }
}

/// Some letters of one font, ready to be drawn
struct Letters {
    text: String,
    font: Font,
    /// the same for all that share a font
    kind: usize,
    at: Vec2,
    raster: (u16, f32),
    color: Color,
}

thread_local! {
    /// letters that wait for the shapes, while they do
    static WAITING: RefCell<Option<Vec<Letters>>> = const { RefCell::new(None) };
}

/// The graphics chip is told what to draw in steps, and going from shapes to
/// letters or back is another one. A page of music does so hundreds of times,
/// and telling takes far longer than drawing. So within `draw` the letters wait
/// until all the shapes are there: only for what no shape is meant to cover.
pub fn letters_last(draw: impl FnOnce()) {
    if WAITING.with_borrow(Option::is_some) {
        return draw();
    }
    WAITING.set(Some(Vec::new()));
    draw();
    let mut waiting = WAITING.take().unwrap_or_default();
    waiting.sort_by_key(|letters| letters.kind);
    for letters in &waiting {
        letters.draw();
    }
}

impl Letters {
    /// gives how wide they were
    fn draw(&self) -> f32 {
        let (font_size, font_scale) = self.raster;
        draw_text_ex(&self.text, self.at.x, self.at.y, TextParams { font: Some(&self.font), font_size, font_scale, color: self.color, ..Default::default() }).width
    }

    /// now, or when the shapes are done
    fn set(self) -> f32 {
        WAITING.with_borrow_mut(|waiting| match waiting {
            Some(waiting) => {
                let width = measure_text(&self.text, Some(&self.font), self.raster.0, self.raster.1).width;
                waiting.push(self);
                width
            }
            None => self.draw(),
        })
    }
}

const MUSIC_KIND: usize = 2;

/// one glyph of the music font, sized so that an em is exactly `em` tall
pub fn glyph(music: &Font, ch: char, x: f32, y: f32, em: f32, color: Color) {
    Letters { text: ch.into(), font: music.clone(), kind: MUSIC_KIND, at: vec2(x, y), raster: raster(em), color }.set();
}

fn is_accidental(c: char) -> bool {
    matches!(c, '♯' | '♭' | '♮')
}

/// kana, kanji and the punctuation that belongs with them. Japanese and
/// Chinese share many of these; while Japanese is the only CJK language the
/// app has, they are always drawn with Japanese shapes rather than whichever
/// system font happens to be first.
fn is_japanese(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x30ff
        | 0x3400..=0x4dbf
        | 0x4e00..=0x9fff
        | 0xf900..=0xfaff
        | 0xff00..=0xff9f
    )
}

fn has_japanese(text: &str) -> bool {
    text.chars().any(is_japanese)
}

/// the text in stretches that share a font
fn runs<'a>(text: &'a str, borrowed: &RefCell<Borrowed>) -> Vec<(&'a str, Source)> {
    let mut borrowed = borrowed.borrow_mut();
    let mut all = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let source = borrowed.source(first);
        let end = rest.find(|c| borrowed.source(c) != source).unwrap_or(rest.len());
        let (run, after) = rest.split_at(end);
        rest = after;
        all.push((run, source));
    }
    all
}

impl Fonts {
    pub fn load() -> Fonts {
        let ours = |bytes| load(bytes).expect("a bundled font must load");
        Fonts { regular: ours(REGULAR), medium: ours(MEDIUM), jp_regular: ours(JP_REGULAR), jp_medium: ours(JP_MEDIUM), music: ours(MUSIC), borrowed: Rc::default() }
    }

    fn face(&self, source: Source, weight: Weight) -> Font {
        let theirs = match source {
            Source::Ours => None,
            Source::Music => return self.music.clone(),
            Source::Japanese => return if weight == Weight::Regular { self.jp_regular.clone() } else { self.jp_medium.clone() },
            Source::Theirs(which) => self.borrowed.borrow_mut().font(which),
        };
        theirs.unwrap_or_else(|| match weight {
            Weight::Regular => self.regular.clone(),
            Weight::Medium | Weight::Semi => self.medium.clone(),
        })
    }

    pub fn width(&self, text: &str, size: f32, weight: Weight) -> f32 {
        let (font_size, font_scale) = raster(size);
        let set: f32 = runs(text, &self.borrowed)
            .into_iter()
            .map(|(run, source)| measure_text(run, Some(&self.face(source, weight)), font_size, font_scale).width)
            .sum();
        set + if has_japanese(text) { 0.0 } else { closer(size, weight) * text.chars().count() as f32 }
    }

    /// `y` is the line the letters stand on. Returns how wide the text was
    pub fn draw(&self, text: &str, x: f32, y: f32, size: f32, weight: Weight, color: Color) -> f32 {
        let (font_size, font_scale) = raster(size);
        let closer = if has_japanese(text) { 0.0 } else { closer(size, weight) };
        let mut at = x;
        for (run, source) in runs(text, &self.borrowed) {
            // accidentals are drawn around their middle, letters above the line
            let lift = if source == Source::Music { size * 0.34 } else { 0.0 };
            let font = self.face(source, weight);
            let kind = match source {
                Source::Ours => (weight != Weight::Regular) as usize,
                Source::Music => MUSIC_KIND,
                Source::Japanese => MUSIC_KIND + 1,
                Source::Theirs(which) => MUSIC_KIND + 2 + which,
            };
            let set = |run: &str, at: f32| Letters { text: run.into(), font: font.clone(), kind, at: vec2(at, y - lift), raster: (font_size, font_scale), color }.set();
            if weight != Weight::Semi {
                at += set(run, at);
                continue;
            }
            // a second impression a hair to the side makes the letters bolder
            for letter in run.split_inclusive(|_| true) {
                set(letter, at + size * 0.026);
                at += set(letter, at) + closer;
            }
        }
        at - x
    }

    /// centred on `cx`, and vertically on `cy` by the height of the capitals
    pub fn centred(&self, text: &str, cx: f32, cy: f32, size: f32, weight: Weight, color: Color) {
        let width = self.width(text, size, weight);
        self.draw(text, cx - width / 2.0, cy + size * 0.36, size, weight, color);
    }

    /// the text, or as much of it as fits followed by an ellipsis
    pub fn fit(&self, text: &str, size: f32, weight: Weight, room: f32) -> String {
        if self.width(text, size, weight) <= room {
            return text.to_string();
        }
        let mut kept: String = text.to_string();
        while kept.pop().is_some() {
            let short = format!("{}…", kept.trim_end());
            if self.width(&short, size, weight) <= room {
                return short;
            }
        }
        String::new()
    }

    /// the text broken into lines no wider than `room`
    pub fn wrap(&self, text: &str, size: f32, weight: Weight, room: f32) -> Vec<String> {
        if !has_japanese(text) {
            let mut lines: Vec<String> = Vec::new();
            for word in text.split_whitespace() {
                let longer = lines.last().map(|line| format!("{line} {word}")).filter(|line| self.width(line, size, weight) <= room);
                match (longer, lines.last_mut()) {
                    (Some(longer), Some(line)) => *line = longer,
                    _ => lines.push(word.to_string()),
                }
            }
            return lines;
        }

        // Japanese has no spaces between words. Unicode's line-break rules
        // break between characters where that is allowed, and keep closing
        // punctuation and small kana with what came before them.
        let points: Vec<usize> = unicode_linebreak::linebreaks(text).map(|(at, _)| at).collect();
        let mut lines = Vec::new();
        let mut start = 0;
        while start < text.len() {
            while text[start..].chars().next().is_some_and(char::is_whitespace) {
                start += text[start..].chars().next().map_or(0, char::len_utf8);
                if start >= text.len() {
                    return lines;
                }
            }
            let mut best = None;
            let mut first = None;
            for &end in points.iter().filter(|end| **end > start) {
                if first.is_none() {
                    first = Some(end);
                }
                let piece = text[start..end].trim_end();
                if !piece.is_empty() && self.width(piece, size, weight) <= room {
                    best = Some(end);
                } else if !piece.is_empty() {
                    break;
                }
            }
            let Some(end) = best.or(first) else { break };
            let line = text[start..end].trim_end();
            if !line.is_empty() {
                lines.push(line.to_string());
            }
            start = end;
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accidentals_are_set_apart() {
        let borrowed = RefCell::<Borrowed>::default();
        assert_eq!(runs("Waltz in C♯ minor", &borrowed), [("Waltz in C", Source::Ours), ("♯", Source::Music), (" minor", Source::Ours)]);
        assert!(runs("", &borrowed).is_empty());
    }

    #[test]
    fn letters_we_have_are_ours_and_nothing_is_opened_for_them() {
        let borrowed = RefCell::<Borrowed>::default();
        assert_eq!(runs("Für Elise, Gymnopédie “1” – …", &borrowed).len(), 1);
        assert!(borrowed.borrow().letters.is_empty());
    }

    #[test]
    fn the_bundled_japanese_fonts_open_and_cover_it() {
        for font in [JP_REGULAR, JP_MEDIUM] {
            let face = ttf_parser::Face::parse(font, 0).expect("the bundled Japanese font parses");
            for ch in "練習します。ピアノ漢字かなカナ".chars() {
                assert!(face.glyph_index(ch).is_some(), "the font has no {ch}");
                assert_eq!(Borrowed::default().source(ch), Source::Japanese);
            }
        }
    }

    #[test]
    fn simplified_chinese_is_not_left_to_the_japanese_font() {
        for ch in "们这说爱欢乐钢华东".chars() {
            assert_ne!(Borrowed::default().source(ch), Source::Japanese, "{ch}");
        }
    }

    #[test]
    fn japanese_never_breaks_away_from_closing_marks() {
        let text = "ピアノを（練習）します。でも、小さいゃは前です";
        let breaks: Vec<usize> = unicode_linebreak::linebreaks(text).map(|(at, _)| at).collect();
        for mark in "。、）ゃ".chars() {
            let at = text.find(mark).unwrap();
            assert!(!breaks.contains(&at), "breaks before {mark}: {breaks:?}");
        }
        let open = text.find('（').unwrap() + '（'.len_utf8();
        assert!(!breaks.contains(&open), "breaks just after （: {breaks:?}");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn letters_we_lack_are_borrowed() {
        for word in ["사랑", "Дождь", "Dvořák"] {
            let borrowed = RefCell::<Borrowed>::default();
            for ch in word.chars().filter(|c| !c.is_ascii() && *c != 'á') {
                assert!(matches!(borrowed.borrow_mut().source(ch), Source::Theirs(_)), "nothing has {ch}");
            }
        }
        // what nobody has falls back to ours
        assert_eq!(Borrowed::default().source('\u{10fffd}'), Source::Ours);
    }
}
