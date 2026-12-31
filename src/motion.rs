//! How things come and go: what floats over the window rises into place and
//! fades away, one screen gives way to the next, a wallpaper turns into
//! another. It is all over in a fifth of a second, and nothing waits for it:
//! what comes in can be clicked from the first moment.
//!
//! Nothing here knows what is in a card or a menu. Whatever comes in is drawn
//! in full, and the window as it was without it is laid over that, fainter
//! every frame. Whatever has gone is only a picture of itself, so nothing in
//! it can be clicked a second time.

use std::rc::Rc;

use macroquad::prelude::*;

use crate::film::opaque;
use crate::render::gfx::{alpha, let_go, mix, smooth, Shape};
use crate::render::palette::Palette;
use crate::render::theme::{theme, Theme};
use crate::render::wallpaper::Paper;
use crate::ui::{dimness, Ground, Ui};

/// seconds until something that floats is there, and until it is gone
const COMES: f32 = 0.18;
const GOES: f32 = 0.13;
/// from one screen, or one wallpaper, to the next
const TURNS: f32 = 0.26;
/// how far below its place something starts
const RISE: f32 = 12.0;
/// how fast what slides gets to its place; see `towards`
pub const SLIDES: f32 = 18.0;
/// A frame that took long, because a piece was read in it, mustn't swallow
/// the movement it began.
const LONGEST_STEP: f32 = 0.025;

/// quick at first, then settling
pub fn settle(along: f32) -> f32 {
    1.0 - (1.0 - along.clamp(0.0, 1.0)).powi(3)
}

/// `value` a step nearer to `to`, the faster the further it has to go
pub fn towards(value: f32, to: f32, step: f32, pace: f32) -> f32 {
    let next = value + (to - value) * (1.0 - (-pace * step).exp());
    if (to - next).abs() < 0.004 { to } else { next }
}

/// has the system been asked to keep things still?
#[cfg(target_os = "macos")]
fn wants_stillness() -> bool {
    use miniquad::native::apple::frameworks::*;
    // SAFETY: a question to a shared object of the system, on the main thread
    unsafe {
        let workspace: ObjcId = msg_send![class!(NSWorkspace), sharedWorkspace];
        let still: BOOL = msg_send![workspace, accessibilityDisplayShouldReduceMotion];
        still != NO
    }
}

#[cfg(not(target_os = "macos"))]
fn wants_stillness() -> bool {
    false
}

// ---- pictures of the window ----

/// The window as it was at some moment. It never leaves the graphics chip.
struct Picture(RenderTarget);

impl Picture {
    fn size() -> (u32, u32) {
        let (w, h) = miniquad::window::screen_size();
        (w as u32, h as u32)
    }

    fn new() -> Self {
        let (w, h) = Self::size();
        let target = render_target(w, h);
        target.texture.set_filter(FilterMode::Linear);
        Picture(target)
    }

    fn fits(&self) -> bool {
        let (w, h) = Self::size();
        (self.0.texture.width(), self.0.texture.height()) == (w as f32, h as f32)
    }

    /// everything drawn up to now
    fn take(&self) {
        use miniquad::gl::{glBindTexture, glGetIntegerv, GL_TEXTURE_2D};
        const TEXTURE_BINDING_2D: u32 = 0x8069;
        // `grab_screen` leaves its own texture bound without telling the
        // library, which would then write the next new letter of a font into
        // this picture: put back what was there.
        // SAFETY: called from the drawing thread, between frames' begin and end
        let_go();
        unsafe {
            get_internal_gl().flush();
            let mut bound = 0;
            glGetIntegerv(TEXTURE_BINDING_2D, &mut bound);
            self.0.texture.grab_screen();
            glBindTexture(GL_TEXTURE_2D, bound as u32);
        }
    }

    /// the part of it that was at `from`, put at `shape`
    fn lay(&self, copying: &Material, from: Rect, shape: Shape, strength: f32) {
        let (w, h) = (screen_width(), screen_height());
        // it was taken from the bottom row up
        let source = Rect::new(from.x / w, 1.0 - from.y / h, from.w / w, -from.h / h);
        gl_use_material(copying);
        shape.picture(&self.0.texture, source, alpha(WHITE, strength));
        gl_use_default_material();
    }

    fn lay_over_all(&self, copying: &Material, strength: f32) {
        let whole = Rect::new(0.0, 0.0, screen_width(), screen_height());
        self.lay(copying, whole, Shape::new(whole, 0.0), strength);
    }
}

// ---- coming and going ----

/// what may float over the window, one of each at a time
#[derive(Clone, Copy)]
pub enum Float {
    Pane,
    Results,
    Menu,
    Card,
}

/// which one of its kind each float shows, 0 for none
pub type Shown = [u8; 4];

#[derive(Default)]
struct Floating {
    which: u8,
    /// 0 when it begins to come in, 1 when it is there
    along: f32,
    /// where it was drawn in this frame, if it was
    ground: Option<Ground>,
}

struct Leaving {
    picture: Rc<Picture>,
    ground: Ground,
    along: f32,
}

/// The screen shows a frame at even intervals, and yet the clock says that this
/// one took a little less and the next a little more. Notes moved on by what
/// the clock says would tremble, so they move on by whole intervals.
pub struct Beat(f32);

impl Default for Beat {
    fn default() -> Self {
        Beat(1.0 / 60.0)
    }
}

impl Beat {
    /// how long this frame is shown, given how long it seemed to take
    pub fn even(&mut self, took: f32) -> f32 {
        let beats = (took / self.0).round();
        if beats <= 1.0 {
            // screens differ, and the window may be moved to another
            self.0 += (took.max(0.002) - self.0) * 0.05;
        }
        let whole = beats * self.0;
        // too far from a whole number of them, it did take what it seemed to
        if (1.0..=3.0).contains(&beats) && (took - whole).abs() < self.0 * 0.3 { whole } else { took }
    }
}

pub struct Motion {
    /// `None` if everything is to stay still
    copying: Option<Material>,
    /// what it was, for when things may move again
    resting: Option<Material>,
    /// asked for by the system, or by whoever takes pictures of the window
    held: bool,
    /// seconds this frame moves things on by
    step: f32,
    floats: [Floating; 4],
    leaving: [Option<Leaving>; 4],
    /// the window without what is coming in
    before: Option<Picture>,
    /// the screen that is giving way, and how far that has got
    turning: Option<(Rc<Picture>, f32)>,
    /// what the window showed last, to notice when that changes
    scene: Option<String>,
    /// how much of the sheet music is out, 0..1
    page: Option<f32>,
    pub backdrop: Backdrop,
}

impl Default for Motion {
    fn default() -> Self {
        Motion {
            copying: opaque().ok(),
            resting: None,
            held: wants_stillness(),
            step: 0.0,
            floats: Default::default(),
            leaving: Default::default(),
            before: None,
            turning: None,
            scene: None,
            page: None,
            backdrop: Backdrop::default(),
        }
    }
}

impl Motion {
    /// everything is where it goes at once, whatever is chosen in Settings
    pub fn hold_still(&mut self) {
        self.held = true;
        self.be_still(true);
    }

    /// The same as Settings have it, which may change while the app is open
    pub fn be_still(&mut self, still: bool) {
        let still = still || self.held;
        if still && self.copying.is_some() {
            self.resting = self.copying.take();
            (self.before, self.turning, self.leaving) = (None, None, Default::default());
        } else if !still && self.copying.is_none() {
            self.copying = self.resting.take();
        }
    }

    pub fn begin(&mut self, dt: f32) {
        // standing still is getting everywhere in one step
        self.step = if self.copying.is_some() { dt.min(LONGEST_STEP) } else { f32::MAX };
        // pictures of a window that has another size by now are no use
        if self.turning.as_ref().is_some_and(|(picture, _)| !picture.fits()) {
            self.turning = None;
        }
        for leaving in &mut self.leaving {
            if leaving.as_ref().is_some_and(|l| !l.picture.fits()) {
                *leaving = None;
            }
        }
    }

    pub fn step(&self) -> f32 {
        self.step
    }

    /// Draw something that floats, `which` of its kind, if there is one. It
    /// is `ui.rise` below its place while it comes in.
    pub fn float(&mut self, ui: &mut Ui, float: Float, which: u8, draw: impl FnOnce(&mut Ui)) {
        let i = float as usize;
        self.leave(ui, i);
        let floating = &mut self.floats[i];
        if which != floating.which {
            *floating = Floating { which, ..Default::default() };
        }
        floating.ground = None;
        if which == 0 {
            return;
        }
        floating.along = (floating.along + self.step / COMES).min(1.0);
        let missing = 1.0 - settle(floating.along);
        ui.ground = None;
        match &self.copying {
            Some(copying) if missing > 0.0 => {
                let before = self.before.take().filter(Picture::fits).unwrap_or_else(Picture::new);
                before.take();
                ui.rise = (missing * RISE).round();
                draw(ui);
                ui.rise = 0.0;
                before.lay_over_all(copying, missing);
                self.before = Some(before);
            }
            _ => draw(ui),
        }
        self.floats[i].ground = ui.ground.take();
    }

    /// the last of whatever was there before
    fn leave(&mut self, ui: &mut Ui, i: usize) {
        let (Some(copying), Some(leaving)) = (&self.copying, &mut self.leaving[i]) else { return };
        leaving.along += self.step / GOES;
        let left = 1.0 - leaving.along;
        if left <= 0.0 {
            self.leaving[i] = None;
            return;
        }
        let Ground { rect, radius, dims } = leaving.ground;
        if dims {
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), dimness(left));
        }
        // its shadow falls around it: under it, it would show through as grey
        let under = self.before.take().filter(Picture::fits).unwrap_or_else(Picture::new);
        under.take();
        ui.alpha = left;
        ui.sheet_shadow(rect, radius);
        ui.alpha = 1.0;
        let shape = Shape::new(rect, radius);
        under.lay(copying, rect, shape, 1.0);
        leaving.picture.lay(copying, rect, shape, left);
        self.before = Some(under);
    }

    /// Everything is drawn: lay the last of the old screen over the new one,
    /// and look for what has just been closed or left. `scene` is what the
    /// window is about; when it changes, the whole window does.
    pub fn end(&mut self, shown: Shown, scene: String) {
        let Some(copying) = &self.copying else { return };
        if let Some((picture, along)) = &mut self.turning {
            *along += self.step / TURNS;
            if *along < 1.0 {
                // it begins at once: a slow start would feel like a slow click
                picture.lay_over_all(copying, (1.0 - *along).powi(2));
            } else {
                self.turning = None;
            }
        }

        let picture = || {
            let picture = Picture::new();
            picture.take();
            Rc::new(picture)
        };
        let turns = self.scene.as_ref().is_some_and(|last| *last != scene);
        self.scene = Some(scene);
        let gone: Vec<usize> = (0..shown.len()).filter(|&i| shown[i] != self.floats[i].which).collect();
        if turns {
            self.turning = Some((picture(), 0.0));
            self.leaving = Default::default();
        } else if gone.iter().any(|&i| self.floats[i].ground.is_some()) {
            let picture = picture();
            for &i in &gone {
                if let Some(ground) = self.floats[i].ground {
                    self.leaving[i] = Some(Leaving { picture: picture.clone(), ground, along: 0.0 });
                }
            }
        }
        // a big picture isn't kept for the next time
        if self.floats.iter().all(|f| f.which == 0 || f.along >= 1.0) {
            self.before = None;
        }
    }

    /// how much of the sheet music is out, on its way in or out
    pub fn page(&mut self, wanted: bool) -> f32 {
        let to = wanted as u8 as f32;
        let along = towards(self.page.unwrap_or(to), to, self.step, SLIDES);
        self.page = Some(along);
        along
    }

    /// the player isn't there: next time it opens as it is set
    pub fn forget_player(&mut self) {
        self.page = None;
        self.backdrop = Backdrop::default();
    }
}

// ---- wallpapers ----

/// The wallpaper with its colours, turning into another when you choose one.
#[derive(Default)]
pub struct Backdrop {
    wanted: Option<(String, Palette)>,
    /// what the app wore in the last frame
    worn: Option<Theme>,
    /// what showed in the last frame
    last: Option<(Palette, f32, Option<Paper>)>,
    /// what is giving way, and how far that has got
    from: Option<(Palette, f32, Option<Paper>)>,
    along: f32,
}

/// the colours and the darkness between two wallpapers, and the one before
/// with how much of it is left
pub struct Blend {
    pub palette: Palette,
    pub darken: f32,
    pub before: Option<(Paper, f32)>,
}

impl Backdrop {
    pub fn blend(&mut self, step: f32, id: &str, paper: Option<&Paper>, palette: Palette, darken: f32) -> Blend {
        let wants = (id.to_string(), palette);
        // a theme takes the paper along on its own way over
        let dressing = self.worn.replace(theme()).is_some_and(|worn| worn != theme());
        if self.wanted.as_ref().is_some_and(|before| if dressing { before.0 != wants.0 } else { *before != wants }) {
            // from what shows, which may be half way already
            self.from = self.last.take();
            self.along = 0.0;
        }
        self.wanted = Some(wants);
        self.along = (self.along + step / TURNS).min(1.0);
        if self.along >= 1.0 {
            self.from = None;
        }
        let t = smooth(0.0, 1.0, self.along);
        let (palette, darken) = match &self.from {
            Some((old, dark, _)) => {
                let between = |a, b| mix(a, b, t);
                (Palette { ground: between(old.ground, palette.ground), left: between(old.left, palette.left), right: between(old.right, palette.right) }, dark + (darken - dark) * t)
            }
            None => (palette, darken),
        };
        self.last = Some((palette, darken, paper.cloned()));
        Blend { palette, darken, before: self.from.as_ref().and_then(|from| from.2.clone()).map(|paper| (paper, 1.0 - t)) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::gfx::rgb;

    #[test]
    fn frames_that_seem_uneven_are_moved_on_evenly() {
        for every in [1.0f32 / 50.0, 1.0 / 60.0, 1.0 / 75.0, 1.0 / 120.0, 1.0 / 144.0] {
            let mut beat = Beat::default();
            let mut took = |i: usize| beat.even(every + if i % 2 == 0 { 0.001 } else { -0.001 });
            (0..300).for_each(|i| _ = took(i));
            let steps: Vec<f32> = (0..100).map(&mut took).collect();
            assert!(steps.iter().all(|s| (s - every).abs() < 0.0001), "{every}: {steps:?}");
            // one that is shown twice counts twice, and a hiccup for what it was
            assert!((beat.even(every * 2.02) - every * 2.0).abs() < 0.0002);
            assert_eq!(beat.even(every * 9.5), every * 9.5);
        }
    }

    #[test]
    fn values_arrive_and_stay() {
        let mut value = 0.0;
        for _ in 0..40 {
            value = towards(value, 1.0, 1.0 / 60.0, 20.0);
        }
        assert_eq!(value, 1.0);
        assert_eq!(towards(0.0, 1.0, f32::MAX, 20.0), 1.0, "in one step when nothing may move");
        assert_eq!((settle(-1.0), settle(0.0), settle(1.0), settle(7.0)), (0.0, 0.0, 1.0, 1.0));
    }

    #[test]
    fn a_wallpaper_turns_into_the_next() {
        let (dark, light) = (Palette::new(0x000000, 0x111111, 0x222222), Palette::new(0xFFFFFF, 0x333333, 0x444444));
        let mut backdrop = Backdrop::default();
        let first = backdrop.blend(0.016, "a", None, dark, 0.4);
        assert!(first.palette == dark && first.darken == 0.4, "the first one is simply there");
        let half = backdrop.blend(TURNS / 2.0, "b", None, light, 0.0);
        assert!((half.palette.ground.r - 0.5).abs() < 0.01 && (half.darken - 0.2).abs() < 0.01);
        // back again before it has arrived: no jump
        let back = backdrop.blend(0.0, "a", None, dark, 0.4);
        assert!((back.palette.ground.r - 0.5).abs() < 0.01);
        let done = backdrop.blend(TURNS, "a", None, dark, 0.4);
        assert!(done.palette.ground == rgb(0) && done.darken == 0.4);
        // a slider that is dragged isn't a new wallpaper
        assert_eq!(backdrop.blend(0.001, "a", None, dark, 0.7).darken, 0.7);
    }
}
