//! Makes a film of a piece: every frame drawn off the screen, in order, and
//! the sound played into memory instead of the speakers. Neither keeps time
//! with a clock, so a slow computer takes longer but never drops a frame.
//!
//! The film goes to whoever asked for it over a connection on this computer:
//! first the sound, a whole WAV file with its length before it (eight bytes,
//! the smallest first), then each frame from the top down, four bytes to a
//! pixel (red, green, blue, unused), until the last.

use std::io::Write;
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::mpsc::{channel, sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use macroquad::prelude::*;
use miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
use rustysynth::SoundFont;

use crate::audio::{record, Take};
use crate::midi::Score;
use crate::render::gfx::{alpha, draw_into, smooth};
use crate::render::palette::{Palette, SOFT};
use crate::render::piano::PianoLayout;
use crate::render::scene::{Scene, Show};
use crate::render::sheet::{SheetLayout, SheetRenderer};
use crate::render::sheet_model::engrave;
use crate::render::wallpaper::Paper;
use crate::render::words::{Fonts, Weight};
use crate::render::theme::{theme, wear, Theme};
use crate::settings::Settings;

/// the shorter side of a film, in points, so a small film and a large one
/// show the same picture
const SHORT_SIDE: f32 = 810.0;
/// how tall the strip with the name of the piece is
const TITLE: f32 = 78.0;
/// before the first note, and after the last
const LEAD: f32 = 2.0;
const TAIL: f32 = 3.0;
const SOUND_RATE: u32 = 48_000;
/// what may be asked for, in pixels a side
const SIZES: std::ops::RangeInclusive<u32> = 240..=4320;
/// frames waiting to be sent
const WAITING: usize = 3;
/// a frame is drawn over and over until this much of a moment is gone, then
/// the window gets its turn
const TURN: Duration = Duration::from_millis(45);

/// Paint one picture over another, solid. Ordinary drawing would let the last
/// frame show through wherever something see-through was drawn.
const COPY_VERTEX: &str = "#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying highp vec2 uv;
varying lowp float strength;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    uv = texcoord;
    strength = color0.a / 255.0;
}";
const COPY_FRAGMENT: &str = "#version 100
varying highp vec2 uv;
varying lowp float strength;
uniform sampler2D Texture;
void main() {
    gl_FragColor = vec4(texture2D(Texture, uv).rgb, strength);
}";

/// Shows a picture as it is, or all of it equally faint. What was drawn with
/// see-through paint leaves holes in it that would let through what is behind.
pub fn opaque() -> Result<Material, String> {
    let over = BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha));
    let params = MaterialParams { pipeline_params: PipelineParams { color_blend: Some(over), ..Default::default() }, ..Default::default() };
    load_material(ShaderSource::Glsl { vertex: COPY_VERTEX, fragment: COPY_FRAGMENT }, params).map_err(|e| e.to_string())
}

/// what somebody wants filmed
pub struct Order {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// write the name of the piece at the top
    pub title: bool,
    /// the page of music above the notes; not said, as in the player
    pub sheet_music: Option<bool>,
    /// a passage of it, in seconds; otherwise all of it
    pub part: Option<(f32, f32)>,
}

impl Order {
    /// why this can't be made
    fn problem(&self) -> Option<&'static str> {
        if !SIZES.contains(&self.width) || !SIZES.contains(&self.height) || self.width % 2 != 0 || self.height % 2 != 0 {
            Some("a film is 240 to 4320 pixels each way, in even numbers")
        } else if !(10..=120).contains(&self.fps) {
            Some("a film has 10 to 120 frames a second")
        } else {
            None
        }
    }
}

/// what is filmed, and how it looks
pub struct Subject {
    pub score: Score,
    /// suggested for its notes, where it has none of its own
    pub fingers: Vec<u8>,
    pub title: String,
    pub subtitle: String,
    pub look: Settings,
    pub theme: Theme,
    pub palette: Palette,
    pub paper: Option<Paper>,
}

pub struct Film {
    subject: Subject,
    title: bool,
    sheet: SheetRenderer,
    bars: Vec<f32>,
    scene: Scene,
    large: RenderTarget,
    target: RenderTarget,
    copying: Material,
    /// pixels to a point
    scale: f32,
    fps: u32,
    /// where the music is on the first frame, on every one, and where it ends
    start: f32,
    moments: Vec<f32>,
    to: f32,
    done: u32,
    pub frames: u32,
}

impl Film {
    pub fn new(mut subject: Subject, order: &Order) -> Result<Film, String> {
        if let Some(why) = order.problem() {
            return Err(why.into());
        }
        subject.look.sheet_music = order.sheet_music.unwrap_or(subject.look.sheet_music);
        let duration = subject.score.duration;
        let (from, to) = order.part.unwrap_or((0.0, duration));
        let (from, to) = (from.clamp(0.0, duration), to.clamp(0.0, duration));
        if to - from < 0.1 {
            return Err("there is nothing between those two moments".into());
        }
        let start = from - lead(from);
        // drawn twice as large and made smaller, which smooths every edge. The
        // graphics card's own way would smooth again after every shape
        let large = render_target(order.width * 2, order.height * 2);
        large.texture.set_filter(FilterMode::Linear);
        let target = render_target(order.width, order.height);
        let eng = engrave(&subject.score);
        // it takes longer where the player takes their time
        let easing = subject.look.manner(&subject.score, false).cover.play(&subject.score).easing;
        let frames = ((from - start + easing.lasts(from, to) + TAIL) * order.fps as f32).round() as u32;
        Ok(Film {
            title: order.title,
            bars: eng.bar_times().to_vec(),
            sheet: SheetRenderer::new(eng),
            subject,
            scene: Scene::default(),
            large,
            target,
            copying: opaque()?,
            scale: order.width.min(order.height) as f32 / SHORT_SIDE,
            fps: order.fps,
            start,
            moments: easing.moments(start, to, 1.0 / order.fps as f32, frames as usize),
            to,
            done: 0,
            frames,
        })
    }

    /// what to play while it is shown
    fn sound(&self) -> Take {
        let (look, score) = (&self.subject.look, &self.subject.score);
        Take {
            from: self.start.max(0.0),
            to: self.to,
            before: (-self.start).max(0.0),
            after: TAIL,
            hands: (look.left_hand, look.right_hand),
            manner: look.manner(score, false),
            voicing: look.voicing(look.reverb_for(&score.asks)),
        }
    }

    /// draw the next frame, in what the app wore when it was asked for
    fn draw(&mut self, fonts: &Fonts) {
        let worn = theme();
        wear(self.subject.theme);
        self.draw_frame(fonts);
        wear(worn);
    }

    fn draw_frame(&mut self, fonts: &Fonts) {
        let clock = self.done as f32 / self.fps as f32;
        let t = self.moments.get(self.done as usize).copied().unwrap_or(self.start + clock);
        let size = vec2(self.target.texture.width(), self.target.texture.height()) / self.scale;
        let subject = &self.subject;
        // a title over the falling notes slides away after a while; on a page
        // of music it belongs at the top
        let titled = if !self.title { 0.0 } else if subject.look.sheet_music { 1.0 } else { ((7.0 - clock) / 1.5).clamp(0.0, 1.0) };
        let show = Show {
            size,
            palette: subject.palette,
            paper: subject.paper.clone(),
            before: None,
            darken: subject.look.darken,
            look: &subject.look,
            score: &subject.score,
            fingers: &subject.fingers,
            bars: &self.bars,
            fonts,
            t,
            clock,
            dt: 1.0 / self.fps as f32,
            held: &[],
            expected: &[],
            top: 0.0,
            yours: None,
        };
        let (scene, sheet, title) = (&mut self.scene, &mut self.sheet, self.title);
        draw_into(&self.large, self.scale * 2.0, || {
            let piano = PianoLayout::new(size.x, size.y, subject.look.keys_for(&subject.score));
            let layout = subject.look.sheet_music.then(|| SheetLayout::new(if title { TITLE } else { 26.0 }, size.x, size.y, &sheet.eng));
            scene.draw(&show, &piano, layout.as_ref().map(|layout| (sheet, layout)));
            if titled > 0.0 {
                let margin = (size.x * 0.0334).clamp(20.0, 48.0);
                let lift = TITLE * (1.0 - smooth(0.0, 1.0, titled));
                if layout.is_none() {
                    draw_rectangle(0.0, -lift, size.x, TITLE, theme().page);
                    draw_rectangle(0.0, TITLE - lift - 1.0, size.x, 1.0, theme().line);
                }
                let name = fonts.fit(&subject.title, 30.0, Weight::Semi, size.x - margin * 2.0);
                let end = margin + fonts.draw(&name, margin, 49.0 - lift, 30.0, Weight::Semi, theme().ink) + 14.0;
                if end + fonts.width(&subject.subtitle, 18.0, Weight::Regular) < size.x - margin {
                    fonts.draw(&subject.subtitle, end, 49.0 - lift, 18.0, Weight::Regular, alpha(theme().ink, SOFT));
                }
            }
        });
        let (w, h) = (self.target.texture.width(), self.target.texture.height());
        draw_into(&self.target, 1.0, || {
            gl_use_material(&self.copying);
            let whole = DrawTextureParams { dest_size: Some(vec2(w, h)), flip_y: true, ..Default::default() };
            draw_texture_ex(&self.large.texture, 0.0, 0.0, WHITE, whole);
            gl_use_default_material();
        });
        self.done += 1;
    }

    /// the frame just drawn, from the top down
    fn read(&self) -> Vec<u8> {
        let mut picture = self.target.texture.get_texture_data();
        let row = picture.width as usize * 4;
        let rows = picture.height as usize;
        let (top, bottom) = picture.bytes.split_at_mut(rows / 2 * row);
        for (above, below) in top.chunks_exact_mut(row).zip(bottom.chunks_exact_mut(row).rev()) {
            above.swap_with_slice(below);
        }
        picture.bytes
    }

    /// one frame of it, `at` seconds in, for looking at
    pub fn still(&mut self, at: f32, fonts: &Fonts) -> Image {
        self.done = (at * self.fps as f32) as u32;
        self.draw(fonts);
        // pictures here are kept from the bottom up
        let mut bytes = self.target.texture.get_texture_data().bytes;
        bytes.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        Image { bytes, width: self.target.texture.width() as u16, height: self.target.texture.height() as u16 }
    }
}

/// a film being made
pub struct Shoot {
    /// who asked for it, and the number they gave their request
    pub by: String,
    pub id: Option<serde_json::Value>,
    pub title: String,
    film: Film,
    /// a frame that found no room
    held_back: Option<Vec<u8>>,
    out: Option<SyncSender<Vec<u8>>>,
    began: Option<Instant>,
    /// how the sending ended, once it has
    ended: Receiver<Result<(), String>>,
}

pub enum Progress {
    Going,
    Done,
    Failed(String),
}

impl Shoot {
    /// start sending to a program that listens on `port` of this computer
    pub fn start(by: String, id: Option<serde_json::Value>, film: Film, port: u16, sound_font: Arc<SoundFont>) -> Shoot {
        let (out, frames) = sync_channel::<Vec<u8>>(WAITING);
        let (end, ended) = channel();
        let (score, take) = (film.subject.score.clone(), film.sound());
        std::thread::spawn(move || {
            let _ = end.send(send(port, &score, &take, &sound_font, frames));
        });
        Shoot { by, id, title: film.subject.title.clone(), film, held_back: None, out: Some(out), began: None, ended }
    }

    /// 0..1 of the way there
    pub fn along(&self) -> f32 {
        self.film.done as f32 / self.film.frames.max(1) as f32
    }

    /// a guess, once there is something to go by
    pub fn seconds_left(&self) -> Option<f32> {
        let taken = self.began?.elapsed().as_secs_f32();
        (taken > 1.5 && self.film.done > WAITING as u32 + 1).then(|| taken * (1.0 / self.along() - 1.0))
    }

    /// draw as many frames as fit in one turn, unless they are still waiting
    /// to be sent
    pub fn go_on(&mut self, fonts: &Fonts) -> Progress {
        let began = Instant::now();
        while let Some(out) = &self.out {
            let frame = match self.held_back.take() {
                Some(frame) => frame,
                None if self.film.done >= self.film.frames => {
                    // nothing more to come: that is how the other end knows
                    self.out = None;
                    break;
                }
                None => {
                    self.film.draw(fonts);
                    self.film.read()
                }
            };
            match out.try_send(frame) {
                Ok(()) => {
                    self.began.get_or_insert(began);
                    if began.elapsed() >= TURN {
                        break;
                    }
                }
                Err(TrySendError::Full(frame)) => {
                    self.held_back = Some(frame);
                    break;
                }
                Err(TrySendError::Disconnected(_)) => {
                    self.out = None;
                    break;
                }
            }
        }
        match self.ended.try_recv() {
            Ok(Ok(())) => Progress::Done,
            Ok(Err(why)) => Progress::Failed(why),
            Err(_) => Progress::Going,
        }
    }
}

/// the sound, and then the frames as they are made
fn send(port: u16, score: &Score, take: &Take, sound_font: &Arc<SoundFont>, frames: Receiver<Vec<u8>>) -> Result<(), String> {
    let lost = |_| "nobody took the film".to_string();
    let there = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut to = TcpStream::connect_timeout(&there, Duration::from_secs(5)).map_err(lost)?;
    // a program that stops reading altogether is given up on
    to.set_write_timeout(Some(Duration::from_secs(60))).map_err(lost)?;
    let wav = wav(&record(score, sound_font, SOUND_RATE, take)?);
    to.write_all(&(wav.len() as u64).to_le_bytes()).and_then(|()| to.write_all(&wav)).map_err(lost)?;
    for frame in frames {
        to.write_all(&frame).map_err(lost)?;
    }
    to.flush().map_err(lost)
}

/// 16 bit stereo, with the few words in front that say so
fn wav(samples: &[i16]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(SOUND_RATE.to_le_bytes());
    out.extend((SOUND_RATE * 4).to_le_bytes());
    out.extend(4u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    out
}

/// a passage starts at once; a whole piece takes a breath first
fn lead(from: f32) -> f32 {
    if from > 0.0 { 0.0 } else { LEAD }
}
