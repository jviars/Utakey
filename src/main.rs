use std::sync::Arc;

use macroquad::prelude::*;

use subarashi_player::app::{App, Screen};
use subarashi_player::audio::AudioEngine;
use subarashi_player::cards;
use subarashi_player::chrome::{Chrome, HEADER};
use subarashi_player::events::EventBus;
use subarashi_player::extension::is_extension;
use subarashi_player::harness::{self, Harness};
use subarashi_player::input::InputNote;
use subarashi_player::keys;
use subarashi_player::landing::{add_file, Landing};
use subarashi_player::menu;
use subarashi_player::pane::Pane;
use subarashi_player::render::piano::PianoLayout;
use subarashi_player::render::scene::{Scene, Show};
use subarashi_player::render::sheet::SheetLayout;
use subarashi_player::render::words::Fonts;
use subarashi_player::ui::Ui;

/// the letter rows that play notes; `input.rs` knows which
const TYPING_KEYS: [KeyCode; 29] = [
    KeyCode::Q, KeyCode::W, KeyCode::E, KeyCode::R, KeyCode::T, KeyCode::Y, KeyCode::U, KeyCode::I, KeyCode::O, KeyCode::P,
    KeyCode::Key2, KeyCode::Key3, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key9, KeyCode::Key0,
    KeyCode::Z, KeyCode::X, KeyCode::C, KeyCode::V, KeyCode::B, KeyCode::N, KeyCode::M,
    KeyCode::S, KeyCode::D, KeyCode::G, KeyCode::H, KeyCode::J,
];

/// how fast the arrow keys wind the song, in seconds per second
const WINDING: f32 = 6.0;

fn window_conf() -> Conf {
    let (window_width, window_height) = harness::size().unwrap_or((1440, 900));
    Conf {
        window_title: "Subarashi Player".to_owned(),
        window_width,
        window_height,
        window_resizable: true,
        high_dpi: true,
        sample_count: 4,
        icon: Some(miniquad::conf::Icon {
            small: *include_bytes!("../assets/branding/icon16.rgba"),
            medium: *include_bytes!("../assets/branding/icon32.rgba"),
            big: *include_bytes!("../assets/branding/icon64.rgba"),
        }),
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
    let mut scene = Scene::default();
    let mut harness = Harness::new();
    harness.set_up(&mut app, &mut pane);
    if harness.still(&mut app, &ui) {
        return;
    }

    loop {
        let dt = get_frame_time().min(0.05);
        ui.begin(dt, harness.pointer(dt));
        app.wallpapers.begin_frame();
        app.portraits.busy = false;
        app.audio.set_mute_mask(!app.settings.left_hand as u32 | (!app.settings.right_hand as u32) << 1);
        app.serve_extensions();
        app.go_on_filming(&ui.fonts);
        let (sw, sh) = (screen_width(), screen_height());
        cards::announce(&app, &mut ui, sw, sh);
        menu::announce(&app, &mut ui, sw, sh);
        pane.announce(&app, &mut ui, sw, sh);
        // a card in front of everything has the keyboard to itself
        let free = !cards::showing(&app);
        let leaves = free && app.menu.is_none() && !ui.typing() && keys::pressed(KeyCode::Escape);
        if free && keys::command() && keys::pressed(KeyCode::Comma) {
            pane.toggle();
        }
        pane.prepare(&mut app, &ui.fonts, ui.time, dt, sw, sh);

        let dropped: Vec<_> = get_dropped_files().into_iter().filter_map(|f| f.path).collect();
        match app.screen {
            Screen::Library => {
                dropped.iter().for_each(|path| add_file(&mut app, path));
                // whatever is played on the piano here means nothing
                app.input.drain();
                if leaves {
                    pane.close();
                }
                landing.update_and_draw(&mut app, &mut pane, &mut ui, sw, sh);
            }
            Screen::Player => {
                for path in &dropped {
                    if is_extension(path) {
                        app.add_extension(path);
                    } else {
                        app.import_and_open(path);
                    }
                }
                let music = pane.music_width(sw);
                let piano = PianoLayout::new(music, sh);
                chrome.announce(&app, &mut ui, sw, sh);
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
                if leaves && app.results.take().is_none() && !pane.close() {
                    app.go_home();
                }

                // first what the music is waiting for, then what you played:
                // the other way round, a key could land before anyone listens
                app.update_practice();
                app.process_input();
                app.tick_practice(dt);

                let gliding = app.glide(dt);
                let t = chrome.scrubbed().unwrap_or(gliding);
                let sheet = app.settings.sheet_music.then(|| SheetLayout::new(HEADER + 8.0, music, sh, &app.sheet.eng));
                let show = Show {
                    size: vec2(music, sh),
                    palette: app.palette(),
                    paper: app.paper(),
                    look: &app.settings,
                    score: &app.song.score,
                    fonts: &ui.fonts,
                    t,
                    clock: ui.time,
                    dt,
                    held: &app.practice.held_pitches(),
                    expected: &app.practice.expected_pitches(t),
                    top: HEADER,
                };
                scene.draw(&show, &piano, sheet.as_ref().map(|layout| (&mut app.sheet, layout)));
                chrome.update_and_draw(&mut app, &mut pane, &mut ui, &piano, sheet.as_ref(), sw, music);
            }
        }
        pane.update_and_draw(&mut app, &mut ui, sw, sh);
        chrome.results(&mut app, &mut ui, sw, sh);
        menu::update_and_draw(&mut app, &mut ui, sw, sh);
        if let Some((text, strength)) = app.notice() {
            // clear of the keys, and of Settings beside the music
            let (room, foot) = match app.screen {
                Screen::Library => (sw, sh - 28.0),
                Screen::Player => (pane.music_width(sw), PianoLayout::new(pane.music_width(sw), sh).top - 24.0),
            };
            ui.toast(text, strength, room / 2.0, foot, room);
        }
        cards::update_and_draw(&mut app, &mut ui, sw, sh);
        ui.end();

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
