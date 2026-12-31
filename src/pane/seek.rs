//! Looking for a setting by what you would call it. What is typed above the
//! sections leaves only what fits, out of all of them at once, and that works
//! right where it was found.

use super::Tab;

/// What people call something that has another name here: by its label, by the
/// heading it is under, or by its section.
const ALSO: &[(&str, &str)] = &[
    ("Hide the top bar while playing", "focus toolbar header distraction"),
    ("Fill the screen", "full fullscreen window maximise"),
    ("Names beside the icons at the side", "sidebar menu navigation"),
    ("Keep the screen awake", "sleep dim display screensaver turn off"),
    ("Less motion", "reduce animation animations transitions accessibility still"),
    ("Graphics", "performance quality fps frame rate slow lag stutter smooth"),
    ("What Home shows", "library start page parts hide"),
    ("What the player's top row shows", "toolbar header buttons parts hide"),
    ("How to practise", "mode wait learn grade score lesson"),
    ("You play", "hands hand separate"),
    ("Speed", "tempo bpm slow fast slower faster rate"),
    ("Key", "transpose pitch semitone semitones scale higher lower"),
    ("Loop", "repeat section passage bars measures again"),
    ("Begin slowly and speed up", "trainer tempo gradually"),
    ("Start over after this many mistakes", "errors wrong restart"),
    ("Bookmarks", "marks moments remember"),
    ("Timing", "offset latency delay lag calibrate calibration sync bluetooth wireless late early"),
    ("Theme", "dark light mode night colour appearance system automatic"),
    ("Page", "background colour"),
    ("Here and now", "accent highlight colour"),
    ("Sheet music", "score notation staff staves"),
    ("Shape", "notes bars slanted"),
    ("Finish", "notes style"),
    ("Hand colours", "left right notes"),
    ("Written on the notes", "labels names letters solfege do re mi fingers fingering numbers"),
    ("Suggest fingers", "fingering finger numbers hints automatic"),
    ("Written on the keys", "labels names letters stickers"),
    ("How fast they fall", "note speed scroll zoom size length"),
    ("Paler when quiet", "loudness velocity dynamics volume"),
    ("Lines between the bars", "grid measures"),
    ("Lines between the octaves", "grid vertical"),
    ("When a note is played", "effects sparks particles animation"),
    ("Wallpaper", "background picture image photo"),
    ("In the air", "weather effects rain snow mist"),
    ("Darkness", "dim brightness wallpaper"),
    ("Volume", "loud quiet louder mute"),
    ("Tone, warm to bright", "equaliser eq treble bass timbre"),
    ("Play quiet pieces louder", "normalise volume loudness"),
    ("Piano", "sound instrument soundfont sf2 sample midi keyboard device connect usb bluetooth"),
    ("Play through", "midi out output digital piano usb bluetooth external device speaker sound"),
    ("More pianos", "download sound instrument soundfont grand upright"),
    ("Reverb", "echo room hall church space ambience"),
    ("Cover mode", "human humanise natural expression expressive feeling rubato swing realistic beautiful performance"),
    ("Follow a half-pressed pedal", "sustain damper half pedalling"),
    ("Strings that ring along", "resonance sympathetic hum"),
    ("Soft pedal makes notes rounder", "una corda felt mellow warm"),
    ("Pause before the reverb", "delay predelay echo"),
    ("Width of the reverb", "stereo wide mono echo"),
    ("Bass taken out of the reverb", "muddy mud low echo"),
    ("Advanced", "expert details fine more"),
    ("Pedals", "sustain damper"),
    ("My pedal is the wrong way round", "invert reverse polarity"),
    ("Metronome", "click beat tick time"),
    ("Count a bar in before the music", "lead countdown count"),
    ("Hands you hear", "mute silence left right"),
    ("Play with the typing keys", "computer keyboard qwerty letters"),
    ("Touch", "velocity sensitivity curve"),
    ("Pedals, knobs and buttons", "controller cc midi map assign learn"),
    ("Light up the keys on", "led lights lighted guide"),
    ("Keyboard", "midi"),
    ("Shortcuts", "keys hotkeys keyboard commands"),
    ("Your data", "files folder storage export import"),
    ("Back up", "save copy export move restore import computer"),
    ("Start over", "reset default defaults factory original"),
    ("About", "version credits licence thanks copyright who made"),
];

/// two ways to spell the same
const SPELT: [(&str, &str); 8] =
    [("colour", "color"), ("grey", "gray"), ("centre", "center"), ("practise", "practice"), ("licence", "license"), ("equaliser", "equalizer"), ("normalise", "normalize"), ("humanise", "humanize")];

/// A text in small letters and without accents, to look for things in. An accent
/// may be a letter of its own: that is how a Mac writes the names of files.
pub fn plain(text: &str) -> String {
    let letter = |c: char| match c {
        'à'..='å' => 'a',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    };
    text.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(letter).collect()
}

/// the words of a text made plain, each in every way it is spelled
fn words(text: &str) -> Vec<String> {
    let text = plain(text);
    let mut all = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        for (here, there) in SPELT {
            if word.contains(here) {
                all.push(word.replace(here, there));
            } else if word.contains(there) {
                all.push(word.replace(there, here));
            }
        }
        all.push(word.to_string());
    }
    all
}

/// what has to be named before something that was found
#[derive(Default, PartialEq, Debug)]
pub struct Names {
    pub section: Option<Tab>,
    pub heading: Option<String>,
}

#[derive(Default)]
pub struct Seek {
    /// each has to begin a word of what is found; none while nothing is sought
    wanted: Vec<String>,
    /// the section being gone through, and the heading in it
    section: Option<Tab>,
    heading: String,
    /// what of these has been written already
    named: (bool, bool),
    /// the last thing was one that fits, so that a remark on it belongs here
    pub near: bool,
    pub found: usize,
    /// the section whose name was clicked
    pub go: Option<Tab>,
}

impl Seek {
    pub fn of(text: &str) -> Self {
        // only as it was typed: what is looked through has every spelling
        let wanted = text.split_whitespace().filter_map(|word| words(word).pop()).collect();
        Seek { wanted, ..Default::default() }
    }

    pub fn is_on(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// what comes next belongs to this section
    pub fn enter(&mut self, section: Tab) {
        (self.section, self.named, self.near) = (Some(section), (false, false), false);
        self.heading.clear();
    }

    /// and to this group of it
    pub fn under(&mut self, heading: &str) {
        self.heading = heading.into();
        (self.named.1, self.near) = (false, false);
    }

    /// Is something with these names, hints and choices what is looked for? If
    /// so, gives what has to be written above it.
    pub fn look(&mut self, what: &[&str]) -> Option<Names> {
        self.near = self.fits(what);
        if !self.near {
            return None;
        }
        self.found += 1;
        let (section, heading) = std::mem::replace(&mut self.named, (true, true));
        Some(Names { section: self.section.filter(|_| !section), heading: (!heading && !self.heading.is_empty()).then(|| self.heading.clone()) })
    }

    fn fits(&self, what: &[&str]) -> bool {
        let section = self.section.map_or("", Tab::name);
        let mut there = Vec::new();
        for text in [section, &self.heading].iter().chain(what) {
            there.extend(words(text));
            there.extend(ALSO.iter().filter(|(name, _)| name == text).flat_map(|(_, also)| words(also)));
        }
        self.wanted.iter().all(|wanted| there.iter().any(|word| word.starts_with(wanted)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(typed: &str, section: Tab, heading: &str, what: &[&str]) -> bool {
        let mut seek = Seek::of(typed);
        seek.enter(section);
        seek.under(heading);
        seek.look(what).is_some()
    }

    #[test]
    fn accents_make_no_difference_however_they_are_written() {
        assert_eq!([plain("Élégie für Zoë"), plain("E\u{301}le\u{301}gie fu\u{308}r Zoe\u{308}")], ["elegie fur zoe", "elegie fur zoe"]);
    }

    #[test]
    fn a_setting_is_found_by_what_people_call_it() {
        for typed in ["tempo", "BPM", "spee", "slower"] {
            assert!(finds(typed, Tab::Practice, "", &["Speed"]), "{typed}");
        }
        assert!(finds("dark mode", Tab::Look, "Theme", &["Theme", "Light", "Dark"]));
        assert!(finds("transpose", Tab::Practice, "", &["Key"]));
        assert!(!finds("tempo", Tab::Sound, "", &["Volume"]));
        // the section and the heading count as well, and every word has to fit
        assert!(finds("sound volume", Tab::Sound, "", &["Volume"]));
        assert!(finds("reverb church", Tab::Sound, "Reverb", &["The piano stands in", "Church"]));
        assert!(!finds("volume church", Tab::Sound, "", &["Volume"]));
    }

    #[test]
    fn it_does_not_matter_how_it_is_spelled() {
        for typed in ["colour", "color", "colou", "COLOR"] {
            assert!(finds(typed, Tab::Look, "", &["Hand colours"]), "{typed}");
        }
        assert!(finds("license", Tab::About, "", &["Licence"]) && finds("practise", Tab::Practice, "", &["x"]));
        assert!(finds("fur elise", Tab::Look, "", &["Für Elise"]));
    }

    #[test]
    fn names_are_written_once_and_only_over_what_fits() {
        let mut seek = Seek::of("rain");
        seek.enter(Tab::Look);
        seek.under("Falling notes");
        assert_eq!(seek.look(&["Shape"]), None);
        seek.under("Wallpaper");
        assert_eq!(seek.look(&["In the air", "Rain"]), Some(Names { section: Some(Tab::Look), heading: Some("Wallpaper".into()) }));
        assert_eq!(seek.look(&["Rain again"]), Some(Names::default()));
        // a remark belongs to what was found right before it
        assert!(seek.near);
        assert!(seek.look(&["Blur"]).is_none());
        assert!(!seek.near);
        seek.enter(Tab::Sound);
        assert_eq!(seek.look(&["Rain"]), Some(Names { section: Some(Tab::Sound), heading: None }));
        assert_eq!(seek.found, 3);
    }

    #[test]
    fn nothing_is_sought_until_there_is_a_word() {
        assert!(!Seek::of("  ").is_on() && !Seek::of("…").is_on() && Seek::of("a").is_on());
    }
}
