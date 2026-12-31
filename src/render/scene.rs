//! The picture itself, from the back to the front, without any controls. The
//! window shows it with controls on top; a film is made of nothing else.

use macroquad::prelude::*;

use super::effects::{draw_air, make_puff, NoteEffects};
use super::falling::{draw_bar_lines, draw_falling, draw_octaves, key_lights, FallField, NoteLook};
use super::gfx::{alpha, wash, Shape};
use super::palette::Palette;
use super::piano::{draw_keyboard, KeyLight, KeyWords, PianoLayout};
use super::sheet::{SheetLayout, SheetRenderer};
use super::wallpaper::{shade, Paper};
use super::words::Fonts;
use super::theme::theme;
use crate::midi::Score;
use crate::settings::{AirEffect, NoteEffect, NoteStyle, Settings};

/// how long a note takes to fall, in seconds, unless you want it otherwise
const FALL_SECONDS: f32 = 3.6;

/// everything one frame shows
pub struct Show<'a> {
    pub size: Vec2,
    pub palette: Palette,
    pub paper: Option<Paper>,
    /// the wallpaper that is giving way to it, and how much of that is left
    pub before: Option<(Paper, f32)>,
    /// how dark the wallpaper is made
    pub darken: f32,
    pub look: &'a Settings,
    pub score: &'a Score,
    /// a finger for each of its notes, if those are to be suggested
    pub fingers: &'a [u8],
    /// when its bars begin
    pub bars: &'a [f32],
    pub fonts: &'a Fonts,
    /// where the music is
    pub t: f32,
    /// ordinary time, for what moves whether or not the music does
    pub clock: f32,
    pub dt: f32,
    /// the keys under your fingers, and those the music waits for
    pub held: &'a [u8],
    pub expected: &'a [u8],
    /// where the page ends and the notes begin, when there is no sheet music
    pub top: f32,
    /// a recording of yours, to see beside the piece
    pub yours: Option<Yours<'a>>,
}

/// What you played lies over the piece, which is faint; or while you listen to
/// the piece, the other way round.
pub struct Yours<'a> {
    pub score: &'a Score,
    /// which of its notes the piece hasn't got
    pub wrong: &'a [bool],
    pub in_front: bool,
}

impl Show<'_> {
    /// where the notes are at any moment, coming from beneath `ceiling`
    pub fn field(&self, piano: &PianoLayout, ceiling: f32) -> FallField {
        FallField::new(piano, FALL_SECONDS / self.look.note_speed.clamp(0.5, 2.0), ceiling)
    }
}

/// what the picture remembers from one frame to the next
pub struct Scene {
    effects: NoteEffects,
    puff: Texture2D,
}

impl Default for Scene {
    fn default() -> Self {
        Scene { effects: NoteEffects::default(), puff: make_puff() }
    }
}

impl Scene {
    pub fn draw(&mut self, show: &Show, piano: &PianoLayout, sheet: Option<(&mut SheetRenderer, &SheetLayout)>) {
        let Show { palette, look, score, fonts, t, .. } = *show;
        let ceiling = sheet.as_ref().map_or(show.top, |(_, s)| s.area.y + s.area.h);
        // only this space wears the wallpaper; all around it is the page
        let air = Rect::new(0.0, ceiling, show.size.x, piano.top - ceiling);
        clear_background(theme().page);
        Shape::new(air, 0.0).fill(palette.ground);
        if let Some(paper) = &show.paper {
            paper.paint(&Shape::new(air, 0.0), WHITE);
        }
        if let Some((paper, left)) = &show.before {
            paper.paint(&Shape::new(air, 0.0), alpha(WHITE, *left));
        }
        shade(air, look.shading, show.darken, palette.ground);
        if show.paper.is_some() {
            // the picture gives way where the notes land and are read
            let h = (air.h * 0.34).min(260.0);
            let (none, some) = (alpha(palette.ground, 0.0), alpha(palette.ground, if palette.is_light() { 0.5 } else { 0.62 }));
            wash(Rect::new(air.x, piano.top - h, air.w, h), [none, none, some, some]);
        }

        let extras = look.quality.extras();
        let field = show.field(piano, ceiling);
        if look.octave_lines {
            draw_octaves(piano, &field, &palette);
        }
        if look.bar_lines {
            draw_bar_lines(show.bars, t, piano, &field, &palette);
        }
        let hands = (look.left_hand, look.right_hand);
        draw_air(if extras { look.air_effect } else { AirEffect::None }, show.clock, air, palette.is_light(), &self.puff);
        let words = Some((look.note_labels, fonts));
        let notes = NoteLook { palette, style: look.note_style, shape: look.note_shape, hands, words, loudness: look.show_loudness, shadows: extras, faint: false, wrong: &[], fingers: &[] };
        let faint = NoteLook { style: NoteStyle::Solid, words: None, loudness: false, faint: true, ..notes };
        // whatever sounds is in front, and lights the keys
        let (score, fingers) = match &show.yours {
            None => (score, show.fingers),
            Some(yours) if yours.in_front => {
                draw_falling(score, t, &field, piano, &faint);
                (yours.score, &[][..])
            }
            Some(yours) => {
                draw_falling(yours.score, t, &field, piano, &NoteLook { wrong: yours.wrong, ..faint });
                (score, show.fingers)
            }
        };
        let wrong = show.yours.as_ref().filter(|yours| yours.in_front).map_or(&[][..], |yours| yours.wrong);
        draw_falling(score, t, &field, piano, &NoteLook { wrong, fingers, ..notes });
        self.effects.draw(score, t, piano, &palette, if extras { look.note_effect } else { NoteEffect::None }, hands, show.dt, &self.puff);

        let mut lights = key_lights(score, t, hands);
        for pitch in show.held {
            lights[*pitch as usize] = Some(KeyLight { on: 1.0, hand: None });
        }
        // the keys the music waits for breathe, by ordinary time: its own stands still
        let breath = 0.45 + 0.55 * (show.clock * 2.4).sin().abs();
        for pitch in show.expected {
            lights[*pitch as usize] = Some(KeyLight { on: breath, hand: None });
        }
        let words = KeyWords { fonts, kind: look.key_labels, key_sig: score.key_sig };
        draw_keyboard(piano, &lights, &palette, Some(&words));

        // the page, over the notes that haven't come down from it yet
        if ceiling > 0.0 {
            draw_rectangle(0.0, 0.0, show.size.x, ceiling, theme().page);
            draw_rectangle(0.0, ceiling - 1.0, show.size.x, 1.0, theme().line);
        }
        if let Some((pages, layout)) = sheet {
            pages.follow(t, layout, show.dt);
            pages.draw(layout, Some(t), hands, fonts);
        }
    }
}
