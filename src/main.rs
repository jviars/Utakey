// on Windows, no terminal behind the window
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use macroquad::prelude::*;

use subarashi_player::app::recording::Heard;
use subarashi_player::app::{App, Screen};
use subarashi_player::audio::AudioEngine;
use subarashi_player::cards;
use subarashi_player::chrome::{Chrome, HEADER, ROW};
use subarashi_player::events::EventBus;
use subarashi_player::extension::is_extension;
use subarashi_player::harness::{self, Harness};
use subarashi_player::input::InputNote;
use subarashi_player::keys;
use subarashi_player::landing::{add_file, Landing};
use subarashi_player::menu;
use subarashi_player::menubar;
use subarashi_player::motion::{Float, Motion};
use subarashi_player::pane::Pane;
use subarashi_player::panels;
use subarashi_player::recordings;
use subarashi_player::render::piano::PianoLayout;
use subarashi_player::render::scene::{Scene, Show, Yours};
use subarashi_player::render::sheet::SheetLayout;
use subarashi_player::render::theme::theme;
use subarashi_player::render::words::Fonts;
use subarashi_player::ui::Ui;
use subarashi_player::window;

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

fn window_conf() -> Conf {
    let (window_width, window_height) = harness::size().unwrap_or((1440, 900));
    Conf {
        window_title: "Subarashi Player".to_owned(),
        window_width,
        window_height,
        window_resizable: true,
        high_dpi: true,
        sample_count: 4,
        // a Mac app has a far better one of its own, which this would replace
        icon: (!in_mac_app()).then_some(miniquad::conf::Icon {
            small: *include_bytes!("../assets/branding/icon16.rgba"),
            medium: *include_bytes!("../assets/branding/icon32.rgba"),
            big: *include_bytes!("../assets/branding/icon64.rgba"),
        }),
        // what its .desktop file is called, so that a dock knows its icon
        platform: miniquad::conf::Platform { linux_wm_class: "subarashi-player", ..Default::default() },
        ..Default::default()
    }
}

fn load_fonts() -> Fonts {
    let load = |bytes: &[u8]| {
        let mut font = load_ttf_font_from_bytes(bytes).expect("a bundled font must load");
        font.set_filter(FilterMode::Linear);
        font
    };
    Fonts {
        regular: load(include_bytes!("../assets/fonts/inter-v21-latin-regular.ttf")),
        medium: load(include_bytes!("../assets/fonts/inter-v21-latin-500.ttf")),
        music: load(include_bytes!("../assets/Bravura.otf")),
    }
}

/// the letters of the typing keyboard and the piano on the screen
fn play_keys(app: &mut App, ui: &mut Ui, piano: &PianoLayout) {
    if app.settings.virtual_piano {
        if keys::pressed(KeyCode::Comma) && !keys::command() {
            app.base_octave = (app.base_octave - 1).clamp(1, 6);
        }
        if keys::pressed(KeyCode::Period) {
            app.base_octave = (app.base_octave + 1).clamp(1, 6);
        }
        for key in TYPING_KEYS {
            if keys::pressed(key) && !keys::command() {
                app.input.typing_key(key, true, app.base_octave);
            }
            if keys::released(key) {
                app.input.typing_key(key, false, app.base_octave);
            }
        }
    }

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
            app.input.push_local(InputNote { pitch, vel: 92, on: true });
        }
        app.mouse_key = wanted;
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    // quitting goes through us, so nothing you did is lost
    prevent_quit();
    let sound_font = rustysynth::SoundFont::new(&mut std::io::Cursor::new(include_bytes!("../assets/TimGM6mb.sf2"))).expect("the bundled sounds must load");
    let sound_font = Arc::new(sound_font);
    let mut app = App::new(AudioEngine::new(&sound_font), sound_font, EventBus::new());
    app.connect_devices();
    app.apply_practice_setup();

    let mut ui = Ui::new(load_fonts());
    let mut chrome = Chrome::default();
    let mut pane = Pane::default();
    let mut landing = Landing::default();
    let mut motion = Motion::default();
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
        let dt = harness.step().unwrap_or(get_frame_time().min(0.05));
        harness.began();
        if ui.time == 0.0 {
            window::dress(ROW);
        }
        motion.begin(dt * harness.pace());
        app.dress(motion.step());
        window::shade(theme().is_dark());
        let pointer = harness.pointer(dt);
        ui.begin(dt, motion.step(), app.hand.take(pointer, dt));
        app.wallpapers.begin_frame();
        app.portraits.busy = false;
        app.audio.set_mute_mask(!app.settings.left_hand as u32 | (!app.settings.right_hand as u32) << 1);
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
        // where a message goes: clear of the keys, and of Settings beside the
        // music. How wide that is, and where its foot stands
        let (room, foot) = match screen {
            Screen::Library => (sw, sh - 28.0),
            Screen::Player => (pane.music_width(sw), PianoLayout::new(pane.music_width(sw), sh).top - 24.0),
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

        let dropped: Vec<_> = get_dropped_files().into_iter().filter_map(|f| f.path).collect();
        match screen {
            Screen::Library => {
                ui.hide_mouse(false);
                let floor = Rect::new(sw * 0.3, 24.0, sw * 0.7 - 24.0, sh - 48.0);
                panels::announce(&app, &mut ui, floor);
                harness.press_keys(&mut app);
                app.listen_at_home();
                motion.forget_player();
                landing.update_and_draw(&mut app, &mut pane, &mut ui, sw, sh);
                panels::update_and_draw(&mut app, &mut ui, floor);
            }
            Screen::Player => {
                let music = pane.music_width(sw);
                let piano = PianoLayout::new(music, sh);
                // the row at the top may be out of the way
                let header = chrome.step(&app, &pane, &ui, dt, piano.top);
                ui.hide_mouse(chrome.hides_mouse());
                chrome.announce(&app, &mut ui, sw, sh);
                // beside the notes, wherever those begin right now
                let air = Rect::new(16.0, chrome.ceiling + 16.0, music - 32.0, piano.top - chrome.ceiling - 32.0);
                panels::announce(&app, &mut ui, air);
                recordings::announce(&app, &mut ui, air);
                if free {
                    play_keys(&mut app, &mut ui, &piano);
                }
                harness.press_keys(&mut app);

                if free && keys::pressed(KeyCode::Space) {
                    app.toggle_play();
                }
                let winding = keys::down(KeyCode::Right) as i32 - keys::down(KeyCode::Left) as i32;
                if free && winding != 0 {
                    chrome.wind(&mut app, &ui, winding as f32 * WINDING, dt);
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
                chrome.update_and_draw(&mut app, &mut pane, &mut ui, &piano, sheet.as_ref(), sw, music);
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
        motion.float(&mut ui, Float::Menu, app.menu.is_some() as u8, |ui| menu::update_and_draw(&mut app, ui, sw, sh));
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
        for path in &dropped {
            if screen == Screen::Library || is_extension(path) {
                add_file(&mut app, path);
            } else {
                app.import_and_open(path);
            }
        }
        let back = chrome.leaves();
        if leaves && app.full_screen && app.results.is_none() && !pane.is_open() {
            app.toggle_full_screen();
        } else if back || leaves && app.results.take().is_none() && !pane.close() && screen == Screen::Player {
            pane.close();
            app.go_home();
        }
        let docked = app.screen == Screen::Player;
        let shown = [(!docked && pane.is_open()) as u8, app.results.is_some() as u8, app.menu.is_some() as u8, cards::which(&app)];
        motion.end(shown, if docked { app.song.piece_id.clone() } else { String::new() });

        if app.unsaved && !ui.down {
            app.settings.save();
            app.unsaved = false;
        }
        if harness.finished(&app) || is_quit_requested() {
            break;
        }
        next_frame().await
    }
    app.quit();
}
