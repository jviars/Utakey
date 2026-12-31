// on Windows, no terminal behind the window
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use macroquad::prelude::*;

use utakey::app::recording::Heard;
use utakey::app::{App, Screen};
use utakey::audio::AudioEngine;
use utakey::cards;
use utakey::chrome::{Chrome, HEADER, ROW};
use utakey::events::EventBus;
use utakey::harness::{self, Harness};
use utakey::input::{Input, InputNote};
use utakey::keys;
use utakey::cards::Card;
use utakey::landing::Landing;
use utakey::menu;
use utakey::menubar;
use utakey::motion::{Beat, Float, Motion};
use utakey::pane::{Pane, View};
use utakey::panels;
use utakey::recordings;
use utakey::render::gfx::let_go;
use utakey::render::piano::{is_black, PianoLayout};
use utakey::render::scene::{Scene, Show, Yours};
use utakey::render::sheet::SheetLayout;
use utakey::render::theme::theme;
use utakey::render::words::Fonts;
use utakey::settings::Settings;
use utakey::studio;
use utakey::ui::Ui;
use utakey::window;

/// the letter rows that play notes; `input.rs` knows which
const TYPING_KEYS: [KeyCode; 29] = [
    KeyCode::Q, KeyCode::W, KeyCode::E, KeyCode::R, KeyCode::T, KeyCode::Y, KeyCode::U, KeyCode::I, KeyCode::O, KeyCode::P,
    KeyCode::Key2, KeyCode::Key3, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key9, KeyCode::Key0,
    KeyCode::Z, KeyCode::X, KeyCode::C, KeyCode::V, KeyCode::B, KeyCode::N, KeyCode::M,
    KeyCode::S, KeyCode::D, KeyCode::G, KeyCode::H, KeyCode::J,
];

/// how fast the arrow keys wind the song, in seconds per second
const WINDING: f32 = 6.0;
/// a message that can be answered lies over everything but cards
const MESSAGE: u8 = 8;

/// opened as an app, rather than run from a terminal?
fn in_mac_app() -> bool {
    cfg!(target_os = "macos") && std::env::current_exe().is_ok_and(|path| path.components().any(|part| part.as_os_str() == "Contents"))
}

/// the icon of the window, dark where the windows around it are
fn icon() -> miniquad::conf::Icon {
    if window::dark_outside() {
        return miniquad::conf::Icon {
            small: *include_bytes!("../assets/branding/dark16.rgba"),
            medium: *include_bytes!("../assets/branding/dark32.rgba"),
            big: *include_bytes!("../assets/branding/dark64.rgba"),
        };
    }
    miniquad::conf::Icon {
        small: *include_bytes!("../assets/branding/icon16.rgba"),
        medium: *include_bytes!("../assets/branding/icon32.rgba"),
        big: *include_bytes!("../assets/branding/icon64.rgba"),
    }
}

fn window_conf() -> Conf {
    let settings = Settings::load();
    let (window_width, window_height) = harness::size().or_else(|| settings.window.filter(|w| window::fits(*w))).unwrap_or((1440, 900));
    let quality = settings.quality;
    Conf {
        window_title: "Utakey".to_owned(),
        window_width,
        window_height,
        window_resizable: true,
        high_dpi: quality.dense(),
        sample_count: quality.samples(),
        // a Mac app has a far better one of its own, which this would replace
        icon: (!in_mac_app()).then(icon),
        // what its .desktop file is called, so that a dock knows its icon
        platform: miniquad::conf::Platform { linux_wm_class: "utakey", ..Default::default() },
        ..Default::default()
    }
}

/// The letters of the typing keyboard. Where there is no music to start and
/// stop, the space bar is a pedal.
///
/// While you type in a field they are letters and nothing else, but for a key
/// that was down already: that one still has to come up.
fn type_keys(app: &mut App, alone: bool, typing: bool) {
    if app.settings.virtual_piano {
        for key in TYPING_KEYS {
            if keys::released(key) {
                app.input.typing_key(key, false, app.base_octave);
            }
        }
        if keys::released(KeyCode::Tab) || alone && keys::released(KeyCode::Space) {
            app.input.push(Input::Pedal(0));
        }
        if typing {
            return;
        }
        if keys::pressed(KeyCode::Comma) && !keys::command() {
            app.base_octave = (app.base_octave - 1).clamp(1, 6);
        }
        if keys::pressed(KeyCode::Period) {
            app.base_octave = (app.base_octave + 1).clamp(1, 6);
        }
        if keys::pressed(KeyCode::Tab) && !keys::command() {
            app.input.push(Input::Pedal(127));
        }
        if alone && keys::pressed(KeyCode::Space) {
            app.input.push(Input::Pedal(127));
        }
        for key in TYPING_KEYS {
            if keys::pressed(key) && !keys::command() {
                app.input.typing_key(key, true, app.base_octave);
            }
        }
    }
}

/// Those, and the piano on the screen. With no music to play along to, a key
/// is louder the further down you click it.
fn play_keys(app: &mut App, ui: &mut Ui, piano: &PianoLayout, alone: bool) {
    type_keys(app, alone, ui.typing());
    // press, hold and slide along the keys; what floats over them comes first
    let under_mouse = piano.key_at(ui.mouse.x, ui.mouse.y);
    let wanted = if ui.pressed(piano.rect) {
        under_mouse
    } else if app.mouse_key.is_some() && ui.down {
        under_mouse.or(app.mouse_key)
    } else {
        None
    };
    if wanted != app.mouse_key {
        if let Some(pitch) = app.mouse_key {
            app.input.push_local(InputNote { pitch, vel: 0, on: false });
        }
        if let Some(pitch) = wanted {
            let black = is_black(pitch) as u8 as f32;
            let down = (ui.mouse.y - piano.top) / (piano.rect.h * (1.0 - black * 0.39));
            let vel = if alone { 40.0 + 78.0 * down.clamp(0.0, 1.0) } else { 92.0 };
            app.input.push_local(InputNote { pitch, vel: vel as u8, on: true });
        }
        app.mouse_key = wanted;
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    // quitting goes through us, so nothing you did is lost
    prevent_quit();
    let sound_font = rustysynth::SoundFont::new(&mut std::io::Cursor::new(include_bytes!("../assets/upright-piano.sf2"))).expect("the bundled sounds must load");
    let sound_font = Arc::new(sound_font);
    let mut app = App::new(AudioEngine::new(&sound_font), sound_font, EventBus::new());
    app.connect_devices();
    app.apply_practice_setup();

    let mut ui = Ui::new(Fonts::load());
    let mut chrome = Chrome::default();
    let mut pane = Pane::default();
    let mut landing = Landing::default();
    let mut motion = Motion::default();
    let mut beat = Beat::default();
    let mut scene = Scene::default();
    let mut harness = Harness::new();
    if harness.pace() == 0.0 {
        motion.hold_still();
    }
    harness.set_up(&mut app, &mut pane);
    app.dress(f32::MAX);
    if harness.still(&mut app, &ui) {
        return;
    }

    loop {
        let dt = harness.step().unwrap_or_else(|| beat.even(get_frame_time()).min(0.05));
        // writing every frame down is slow, which says nothing about the computer
        if harness.step().is_none() {
            app.watch_pace(get_frame_time(), window::in_front());
        }
        harness.began();
        if ui.time == 0.0 {
            window::dress(ROW);
        }
        motion.be_still(app.settings.less_motion);
        motion.begin(dt * harness.pace());
        app.dress(motion.step());
        window::shade(theme().is_dark());
        let pointer = harness.pointer(dt);
        ui.begin(dt, motion.step(), app.hand.take(pointer, dt));
        app.wallpapers.begin_frame();
        app.portraits.busy = false;
        // which hand is silent is about the piece you practise
        let silent = !app.settings.left_hand as u32 | (!app.settings.right_hand as u32) << 1;
        app.audio.set_mute_mask(if app.is_lent() { 0 } else { silent });
        let (room, amount) = app.room_now();
        app.audio.set_room(room, amount);
        app.audio.set_tone(app.settings.tone);
        app.follow_keyboards();
        app.go_on_filming(&ui.fonts);
        app.tidy_up();
        app.follow_window();
        // what this frame is a picture of, whatever is clicked in it
        let screen = app.screen;
        pane.step(motion.step(), screen == Screen::Player);
        let (sw, sh) = (screen_width(), screen_height());
        cards::announce(&app, &mut ui, sw, sh);
        menu::announce(&app, &mut ui, sw, sh);
        pane.announce(&app, &mut ui, sw, sh);
        // where a message goes: clear of the keys, of Settings beside the music
        // and of the buttons to play and record in the Studio. How wide that is, and where its foot stands
        let (room, foot) = match screen {
            Screen::Library if app.is_lent() => (sw, sh - studio::page::FOOT - 20.0),
            Screen::Library => (sw, sh - 28.0),
            Screen::Player => (pane.music_width(sw), app.piano(pane.music_width(sw), sh).top - 24.0),
        };
        if let Some(told) = app.notice() {
            ui.announce_toast(MESSAGE, told.text, told.reply.name(), room / 2.0, foot, room);
        }
        // a card in front of everything has the keyboard to itself
        let free = !cards::showing(&app);
        let menus = menubar::menus(&app, &ui);
        window::show_menus(&menus);
        // Most keys reach the menu bar first and never come here. Should one
        // do both, it still counts once.
        let mut asked = window::picked();
        asked.extend(menubar::keyed(&menus));
        if free && keys::pressed(KeyCode::F11) {
            asked.push(menubar::Command::FullScreen);
        }
        asked.dedup();
        for command in asked {
            menubar::perform(command, &mut app, &mut pane, &mut ui);
        }
        let leaves = free && app.menu.is_none() && !ui.typing() && keys::pressed(KeyCode::Escape);
        pane.prepare(&mut app, &ui.fonts, ui.time, dt, motion.step(), sw, sh);

        let mut dropped: Vec<_> = get_dropped_files().into_iter().filter_map(|f| f.path).collect();
        dropped.extend(harness.dropped());
        match screen {
            Screen::Library => {
                ui.hide_mouse(false);
                let floor = Rect::new(sw * 0.3, 24.0, sw * 0.7 - 24.0, sh - 48.0);
                panels::announce(&app, &mut ui, floor);
                if let Some(piano) = landing.keys().filter(|_| free).cloned() {
                    play_keys(&mut app, &mut ui, &piano, true);
                } else if app.is_lent() && free {
                    type_keys(&mut app, false, ui.typing());
                }
                harness.press_keys(&mut app);
                app.listen_at_home();
                if app.is_lent() {
                    app.glide(dt);
                }
                motion.forget_player();
                landing.update_and_draw(&mut app, &mut pane, &mut ui, sw, sh);
                panels::update_and_draw(&mut app, &mut ui, floor);
            }
            Screen::Player => {
                let music = pane.music_width(sw);
                let piano = app.piano(music, sh);
                // the row at the top may be out of the way
                let header = chrome.step(&app, &pane, &ui, dt, piano.top);
                ui.hide_mouse(chrome.hides_mouse());
                chrome.announce(&app, &mut ui, sw, sh);
                // beside the notes, wherever those begin right now
                let air = Rect::new(16.0, chrome.ceiling + 16.0, music - 32.0, piano.top - chrome.ceiling - 32.0);
                panels::announce(&app, &mut ui, air);
                recordings::announce(&app, &mut ui, air);
                if free {
                    play_keys(&mut app, &mut ui, &piano, false);
                }
                harness.press_keys(&mut app);

                // the letters and the arrows are the field's while you type in one
                let keyed = free && !ui.typing();
                if keyed && keys::pressed(KeyCode::Space) {
                    app.toggle_play();
                }
                let winding = keys::down(KeyCode::Right) as i32 - keys::down(KeyCode::Left) as i32;
                if keyed && keys::shift() {
                    if keys::pressed(KeyCode::Right) || keys::pressed(KeyCode::Left) {
                        app.step_note(keys::pressed(KeyCode::Left));
                    }
                } else if keyed && winding != 0 {
                    chrome.wind(&mut app, &ui, winding as f32 * WINDING, dt);
                }
                // with Cmd they are lines of the menu bar already
                if keyed && !keys::command() {
                    for (key, command) in [(KeyCode::Up, menubar::Command::Faster), (KeyCode::Down, menubar::Command::Slower), (KeyCode::Home, menubar::Command::Beginning)] {
                        if keys::pressed(key) {
                            menubar::perform(command, &mut app, &mut pane, &mut ui);
                        }
                    }
                }

                // first what the music is waiting for, then what you played:
                // the other way round, a key could land before anyone listens
                app.update_practice();
                app.process_input();
                app.tick_practice(dt);

                let gliding = app.glide(dt);
                let t = chrome.scrubbed().unwrap_or(gliding);
                // the page slides out from behind the row at the top, and back
                let page = motion.page(app.settings.sheet_music);
                let sheet = (page > 0.0).then(|| {
                    let of = |width| SheetLayout::new(HEADER + 8.0, width, sh, &app.sheet.eng);
                    let whole = match pane.sliding(sw) {
                        Some((without, with, along)) => of(music).between(&of(without), &of(with), along),
                        None => of(music),
                    };
                    let hidden = ((whole.area.h + 8.0) * (1.0 - page)).round();
                    whole.raised(hidden + HEADER - header)
                });
                chrome.ceiling = sheet.as_ref().map_or(header, |s| s.area.y + s.area.h);
                let bars = app.sheet.eng.bar_times().to_vec();
                let mut expected = app.practice.expected_pitches(t);
                expected.extend(app.panels.lit(miniquad::date::now()));
                let (paper, palette) = (app.paper(), app.palette());
                let blend = motion.backdrop.blend(motion.step(), &app.settings.wallpaper_id, paper.as_ref(), palette, app.settings.darken);
                let wrong: Vec<bool> = app.comparing.iter().flat_map(|c| c.likeness.fits.iter().map(Option::is_none)).collect();
                let show = Show {
                    size: vec2(music, sh),
                    palette: blend.palette,
                    paper,
                    before: blend.before,
                    darken: blend.darken,
                    look: &app.settings,
                    score: &app.song.score,
                    fingers: app.song.fingers(&app.settings),
                    bars: &bars,
                    fonts: &ui.fonts,
                    t,
                    clock: ui.time,
                    dt,
                    held: &app.practice.held_pitches(),
                    expected: &expected,
                    top: header,
                    yours: app.comparing.as_ref().map(|c| Yours { score: &c.yours, wrong: &wrong, in_front: c.heard != Heard::Piece }),
                };
                let field = show.field(&piano, chrome.ceiling);
                scene.draw(&show, &piano, sheet.as_ref().map(|layout| (&mut app.sheet, layout)));
                panels::on_the_music(&app, &ui, &piano, &field, t, music);
                chrome.update_and_draw(&mut app, &mut pane, &mut ui, &piano, &field, sheet.as_ref(), sw, music);
                panels::update_and_draw(&mut app, &mut ui, air);
                recordings::beside_the_notes(&mut app, &mut ui, air);
            }
        }
        if screen == Screen::Player {
            // beside the music it slides out, and isn't a card
            motion.float(&mut ui, Float::Pane, 0, |_| {});
            pane.update_and_draw(&mut app, &mut ui, sw, sh);
        } else {
            motion.float(&mut ui, Float::Pane, pane.is_open() as u8, |ui| pane.update_and_draw(&mut app, ui, sw, sh));
        }
        motion.float(&mut ui, Float::Results, app.results.is_some() as u8, |ui| chrome.results(&mut app, ui, sw, sh));
        motion.float(&mut ui, Float::Menu, app.menu.is_some() as u8, |ui| menu::update_and_draw(&mut app, &mut pane, ui, sw, sh));
        if let Some(told) = app.notice() {
            ui.on_layer(MESSAGE);
            let answered = ui.toast(told.text, told.reply.name(), told.when, room / 2.0, foot, room);
            ui.on_layer(0);
            if answered {
                app.answer_notice();
            }
        }
        motion.float(&mut ui, Float::Card, cards::which(&app), |ui| cards::update_and_draw(&mut app, ui, sw, sh));
        // the free part of the top row moves the window
        let closes = app.menu.is_some() || screen == Screen::Library && pane.is_open();
        window::keep(HEADER, ui.on_something() || closes, if screen == Screen::Player { chrome.shown() } else { 1.0 });
        ui.end();

        // The frame is a whole picture now. What closes something, or leads to
        // another screen, comes only here, so that this can fade away.
        app.serve_extensions(&mut pane, &mut ui);
        if !dropped.is_empty() && matches!(app.card, Some(Card::NewSong)) {
            app.card = None;
        }
        cards::take(&mut app, dropped);
        let back = chrome.leaves();
        if leaves && app.full_screen && app.results.is_none() && !pane.is_open() {
            app.toggle_full_screen();
        } else if back || leaves && app.results.take().is_none() && !pane.step_back() {
            if screen == Screen::Player {
                pane.close();
                app.go_home();
            } else if app.gallery.is_some() {
                // from the page of one extension to all of them
                app.show_extensions(View::All);
            } else if app.is_lent() {
                app.step_out();
            } else if app.place.is_some() {
                app.show_pieces();
            }
        }
        let docked = app.screen == Screen::Player;
        let shown = [(!docked && pane.is_open()) as u8, app.results.is_some() as u8, app.menu.is_some() as u8, cards::which(&app)];
        motion.end(shown, if docked { app.song.piece_id.clone() } else { format!("{:?}{:?}{:?}{:?}", app.gallery, app.page, app.place, app.work().map(|w| &w.id)) });

        if app.unsaved && !ui.down && app.at_rest() {
            app.settings.save();
            app.unsaved = false;
        }
        if harness.finished(&app) || is_quit_requested() {
            break;
        }
        let_go();
        next_frame().await
    }
    app.quit();
}
