//! Something you can set that an extension thought of: a switch, a slider, one
//! of a few choices, or a line of words. The player draws them, always in the
//! same way: among an extension's settings, on the card of an action, and in a
//! panel of its own.

use macroquad::prelude::*;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::say;
use crate::render::palette::SOFT;
use crate::render::words::Weight;
use crate::ui::Ui;

#[derive(Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// one of a few; the first unless `default` says otherwise
    #[default]
    Options,
    Switch,
    Slider,
    Text,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Field {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub options: Vec<String>,
    /// what it starts out as
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub min: f32,
    #[serde(default = "hundred")]
    pub max: f32,
    #[serde(default = "one")]
    pub step: f32,
    /// written after the number of a slider
    #[serde(default)]
    pub unit: String,
}

fn hundred() -> f32 {
    100.0
}

fn one() -> f32 {
    1.0
}

/// as many options as there is room for
pub const MOST_OPTIONS: usize = 12;
/// more than this many stand two to a row
const BESIDE: usize = 4;
/// how much may be typed in a field
const LONGEST: usize = 200;

impl Field {
    /// it has to fit where it is drawn
    pub fn wrong(&self) -> Option<&'static str> {
        let short = |text: &str| (1..=40).contains(&text.chars().count());
        if self.id.is_empty() || !short(&self.label) {
            return Some(say("needs an id and a short label"));
        }
        match self.kind {
            Kind::Options if !(2..=MOST_OPTIONS).contains(&self.options.len()) || !self.options.iter().all(|o| short(o)) => Some(say("needs two to twelve short options")),
            Kind::Slider if self.min >= self.max || self.step <= 0.0 => Some(say("needs a min below its max, and a step above 0")),
            _ if self.default.as_ref().is_some_and(|d| !self.fits(d)) => Some(say("has a default it can't be set to")),
            _ => None,
        }
    }

    /// could it be set to this?
    pub fn fits(&self, value: &Value) -> bool {
        match self.kind {
            Kind::Options => value.as_str().is_some_and(|v| self.options.iter().any(|o| o == v)),
            Kind::Switch => value.is_boolean(),
            Kind::Slider => value.as_f64().is_some_and(|v| (self.min as f64 - 0.001..=self.max as f64 + 0.001).contains(&v)),
            Kind::Text => value.as_str().is_some_and(|v| v.chars().count() <= LONGEST),
        }
    }

    /// what it is set to: what was kept, if that is still possible, or what it
    /// starts out as
    pub fn value(&self, kept: Option<&Value>) -> Value {
        let start = match self.kind {
            Kind::Options => json!(self.options.first()),
            Kind::Switch => json!(false),
            Kind::Slider => json!(self.min),
            Kind::Text => json!(""),
        };
        kept.filter(|v| self.fits(v)).or(self.default.as_ref()).cloned().unwrap_or(start)
    }

    /// the nearest number it can stand on
    fn nearest(&self, along: f32) -> f32 {
        let value = self.min + along * (self.max - self.min);
        let steps = ((value - self.min) / self.step).round();
        // a tenth stays 0.1, not 0.100000001
        let tidy = ((self.min + steps * self.step) * 1000.0).round() / 1000.0;
        tidy.clamp(self.min, self.max)
    }

    fn in_words(&self, value: f32) -> String {
        let number = if self.step.fract() == 0.0 && self.min.fract() == 0.0 { crate::i18n::fixed(value, 0) } else { crate::i18n::fixed(value, 1) };
        // "80%", but "20 minutes"
        let gap = if self.unit.chars().next().is_some_and(char::is_alphabetic) { " " } else { "" };
        format!("{number}{gap}{}", self.unit)
    }

    /// how tall its control is, without its name
    fn control(&self) -> f32 {
        match self.kind {
            Kind::Options if self.options.len() > BESIDE => Ui::choices_height(self.options.len()),
            _ => 38.0,
        }
    }
}

/// how tall one will be, `w` wide
pub fn height(ui: &Ui, field: &Field, w: f32) -> f32 {
    let control = match field.kind {
        Kind::Switch => 40.0,
        Kind::Options => 24.0 + field.control() + 10.0,
        Kind::Slider => 58.0,
        Kind::Text => 74.0,
    };
    let hint = if field.hint.is_empty() { 0.0 } else { ui.fonts.wrap(&field.hint, 13.0, Weight::Regular, w).len() as f32 * 19.0 + 2.0 };
    control + hint + 6.0
}

/// Draw one in `room`, from `y` down. `key` tells it from all the others in the
/// window. Gives where the next thing can go, and what it was just set to.
pub fn draw(ui: &mut Ui, field: &Field, value: &Value, key: &str, (x, w): (f32, f32), y: f32) -> (f32, Option<Value>) {
    let mut set = None;
    let mut y = y;
    match field.kind {
        Kind::Switch => {
            let on = value.as_bool().unwrap_or(false);
            if ui.switch(Rect::new(x, y, w, 38.0), &field.label, on) {
                set = Some(json!(!on));
            }
            y += 40.0;
        }
        _ => {
            ui.text(&field.label, x, y + 14.0, 14.0, Weight::Regular, 1.0);
            y += 24.0;
        }
    }
    match field.kind {
        Kind::Switch => {}
        Kind::Options => {
            let names: Vec<&str> = field.options.iter().map(String::as_str).collect();
            let current = field.options.iter().position(|o| Some(o.as_str()) == value.as_str()).unwrap_or(0);
            let chosen = if names.len() > BESIDE { ui.choices(x, y, w, &names, current) } else { ui.segments(Rect::new(x, y, w, 38.0), &names, current) };
            set = chosen.map(|i| json!(field.options[i]));
            y += field.control() + 10.0;
        }
        Kind::Slider => {
            let now = value.as_f64().map_or(field.min, |v| v as f32);
            ui.text_right(&field.in_words(now), x + w, y - 10.0, 14.0, Weight::Regular, SOFT);
            let along = (now - field.min) / (field.max - field.min);
            if let Some(moved) = ui.slider(key, x, y + 12.0, w, along) {
                let to = field.nearest(moved);
                set = (to != now).then(|| json!(to));
            }
            y += 34.0;
        }
        Kind::Text => {
            let mut words = value.as_str().unwrap_or_default().to_string();
            ui.text_field(key, Rect::new(x, y, w, 40.0), &mut words, "", None);
            let words: String = words.chars().take(LONGEST).collect();
            set = (Some(words.as_str()) != value.as_str()).then(|| json!(words));
            y += 50.0;
        }
    }
    if !field.hint.is_empty() {
        y = ui.paragraph(&field.hint, x, y - 4.0, w, 13.0, SOFT) + 2.0;
    }
    (y + 6.0, set)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(text: &str) -> Field {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn a_field_starts_out_sensibly_and_keeps_only_what_fits() {
        let size = field("id='size'\nlabel='Size'\noptions=['Small','Large']");
        assert_eq!((size.kind, size.wrong(), size.value(None)), (Kind::Options, None, json!("Small")));
        assert_eq!(size.value(Some(&json!("Large"))), json!("Large"));
        // an update may have taken the option away
        assert_eq!(size.value(Some(&json!("Huge"))), json!("Small"));

        let goal = field("id='goal'\nlabel='Goal'\nkind='slider'\nmin=5\nmax=60\nstep=5\ndefault=20\nunit='minutes'");
        assert_eq!((goal.wrong(), goal.value(Some(&json!(500)))), (None, json!(20)));
        assert_eq!((goal.nearest(0.5), goal.in_words(35.0).as_str()), (35.0, "35 minutes"));
        assert_eq!(field("id='a'\nlabel='A'\nkind='switch'\ndefault=true").value(None), json!(true));
    }

    #[test]
    fn what_would_not_fit_is_refused() {
        assert!(field("id='a'\nlabel='A'\noptions=['Only one']").wrong().is_some());
        assert!(field("id='a'\nlabel=''\nkind='switch'").wrong().is_some());
        assert!(field("id='a'\nlabel='A'\nkind='slider'\nmin=5\nmax=5").wrong().is_some());
        assert!(field("id='a'\nlabel='A'\nkind='switch'\ndefault='yes'").wrong().unwrap().contains("default"));
    }
}
