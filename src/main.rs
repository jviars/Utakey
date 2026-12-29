use macroquad::prelude::*;
use std::sync::Arc;

use subarashi_player::app::{draw_wallpaper, App, Screen};
use subarashi_player::input::{typing_key_to_pitch, InputNote};
use subarashi_player::landing::Landing;
use subarashi_player::audio::AudioEngine;
use subarashi_player::chrome::Chrome;
use subarashi_player::events::EventBus;
use subarashi_player::render::effects::{draw_air, make_puff, NoteEffects};
use subarashi_player::render::falling::{draw_falling, key_lights, FallField};
use subarashi_player::render::piano::{draw_key_labels, draw_keyboard, PianoLayout};
use subarashi_player::render::sheet::SheetLayout;
use subarashi_player::ui::{Ui, UiFonts};

/// every typing key that makes a note — captured for press and release
const TYPING_KEYS: [KeyCode; 24] = [
    KeyCode::Q, KeyCode::W, KeyCode::E, KeyCode::R, KeyCode::T, KeyCode::Y, KeyCode::U, KeyCode::I, KeyCode::O, KeyCode::P,
    KeyCode::Key2, KeyCode::Key3, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key9, KeyCode::Key0,
    KeyCode::Z, KeyCode::X, KeyCode::C, KeyCode::V, KeyCode::B, KeyCode::N, KeyCode::M,
];

const TYPING_BLACK_KEYS: [KeyCode; 5] = [KeyCode::S, KeyCode::D, KeyCode::G, KeyCode::H, KeyCode::J];

fn window_conf() -> Conf {
    Conf {
        window_title: "Subarashi Player".to_owned(),
        window_width: 1440,
        window_height: 900,
        window_resizable: true,
        icon: Some(miniquad::conf::Icon {
            small: *include_bytes!("../assets/branding/icon16.rgba"),
            medium: *include_bytes!("../assets/branding/icon32.rgba"),
            big: *include_bytes!("../assets/branding/icon64.rgba"),
        }),
        ..Default::default()
    }
}

/// Render the scene itself: wallpaper, falling notes, keys, sheet music.
/// Everything that is not chrome.
fn paint_scene(app: &mut App, note_fx: &mut NoteEffects, puff: &Texture2D, label_font: &Font, t: f32, sw: f32, sh: f32) {
    let layout = PianoLayout::new(sw, sh);

    if let Some(tex) = app.wallpaper_texture() {
        draw_wallpaper(&tex, app.settings.darken);
    } else {
        clear_background(Color::new(0.05, 0.2, 0.12, 1.0));
    }

    let pair = app.registry.color_pair(&app.settings.color_pair_id).unwrap().pair;
    // mist sits deep in the scene, behind the falling notes
    if app.settings.air_effect == subarashi_player::settings::AirEffect::Mist {
        draw_air(app.settings.air_effect, t, sw, sh, puff);
    }
    let ceiling = if app.settings.sheet_music {
        SheetLayout::new(sw, sh, true, app.sheet.as_ref().map(|s| s.eng.staff_mean_pitch.len()).unwrap_or(2)).strip_h
    } else {
        0.0
    };
    let field = FallField::new(&layout, app.fall_seconds, ceiling);
    draw_falling(
        &app.song.score,
        t,
        &field,
        &layout,
        &pair,
        app.settings.note_style,
        (app.settings.left_hand, app.settings.right_hand),
        ceiling,
        (app.settings.note_labels, label_font),
    );
    // rain and snow fall in front of the notes
    if app.settings.air_effect != subarashi_player::settings::AirEffect::Mist {
        draw_air(app.settings.air_effect, t, sw, sh, puff);
    }
    let mut lights = key_lights(&app.song.score, t, (app.settings.left_hand, app.settings.right_hand));
    // keys you are holding glow steady; keys the music is waiting for breathe
    for pitch in app.practice.held_pitches() {
        lights[pitch as usize] = Some(subarashi_player::render::piano::KeyLight { on: 1.0, hand: None });
    }
    let pulse = 0.55 + 0.45 * (t * 2.4).sin().abs();
    for pitch in app.practice.expected_pitches(t) {
        lights[pitch as usize] = Some(subarashi_player::render::piano::KeyLight { on: pulse, hand: None });
    }
    draw_keyboard(&layout, &lights, &pair, sh);
    draw_key_labels(&layout, app.settings.key_labels, app.song.score.key_sig, label_font);
    note_fx.draw(
        &app.song.score,
        t,
        &layout,
        &pair,
        app.settings.note_effect,
        (app.settings.left_hand, app.settings.right_hand),
        get_frame_time(),
    );

    if app.settings.sheet_music {
        if let Some(sheet) = &mut app.sheet {
            let sl = SheetLayout::new(sw, sh, true, sheet.eng.staff_mean_pitch.len());
            sheet.follow(t, &sl);
            let ink = Color::new(0.92, 0.88, 0.78, 1.0);
            sheet.draw(&sl, t, sw, &pair, ink, get_frame_time());
        }
    }
}

fn load_fonts() -> UiFonts {
    UiFonts {
        inter: load_ttf_font_from_bytes(include_bytes!("../assets/fonts/inter-v21-latin-regular.ttf")).expect("inter"),
        inter_light: load_ttf_font_from_bytes(include_bytes!("../assets/fonts/inter-v21-latin-300.ttf")).expect("inter light"),
        inter_medium: load_ttf_font_from_bytes(include_bytes!("../assets/fonts/inter-v21-latin-500.ttf")).expect("inter medium"),
        cormorant: load_ttf_font_from_bytes(include_bytes!("../assets/fonts/cormorant-garamond-v21-latin-500.ttf")).expect("cormorant"),
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let sf_bytes: &[u8] = include_bytes!("../assets/TimGM6mb.sf2");
    let mut cursor = std::io::Cursor::new(sf_bytes);
    let sound_font = Arc::new(rustysynth::SoundFont::new(&mut cursor).expect("soundfont must parse"));
    let bus = EventBus::new();
    let audio = AudioEngine::new(sound_font).expect("audio must start");
    let bravura = load_ttf_font_from_bytes(include_bytes!("../assets/Bravura.otf")).expect("bravura must load");
    let mut app = App::new(audio, bus, bravura);
    app.connect_devices();
    app.apply_practice_setup();

    let fonts = load_fonts();
    let mut ui = Ui::new(fonts);
    let mut chrome = Chrome::new();
    let mut note_fx = NoteEffects::new();
    let puff = make_puff();

    // self-verification harness: SUBARASHI_SHOT=/path.png SUBARASHI_SEEK=30
    // renders a few frames at a chosen moment, writes the frame, exits.
    let shot = std::env::var("SUBARASHI_SHOT").ok();
    if let Some(seek) = std::env::var("SUBARASHI_SEEK").ok().and_then(|s| s.parse::<f32>().ok()) {
        app.seek(seek);
    }

    if std::env::var("SUBARASHI_PLAYER").is_ok() || shot.is_some() {
        app.audio.play();
    }

    if std::env::var("SUBARASHI_SETTINGS").is_ok() {
        chrome.settings_open = true;
        chrome.drawer_snap();
    }

    // scripted input for the harness: timed synthetic key presses
    let mut script: Vec<(f32, u8, bool)> = Vec::new();
    if let Ok(spec) = std::env::var("SUBARASHI_INPUT") {
        for part in spec.split(',') {
            if let Some((t, rest)) = part.split_once('=') {
                if let Ok(time) = t.trim().parse::<f32>() {
                    let mut num = String::new();
                    for ch in rest.chars() {
                        if ch.is_ascii_digit() {
                            num.push(ch);
                        } else if (ch == '+' || ch == '-') && !num.is_empty() {
                            if let Ok(pitch) = num.parse::<u8>() {
                                script.push((time, pitch, ch == '+'));
                            }
                            num.clear();
                        }
                    }
                }
            }
        }
        script.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    }
    let mut script_i = 0;
    let mut script_wall = 0f32;
    // the autopilot plays for you: when the music waits, it presses the
    // expected keys after a short human-ish pause, holds, releases
    let autopilot = std::env::var("SUBARASHI_AUTOPILOT").is_ok();
    let mut pilot_wait_since: Option<f32> = None;
    let mut pilot_release_at: Option<f32> = None;
    let mut pilot_wall = 0f32;
    if let Ok(mode) = std::env::var("SUBARASHI_MODE") {
        app.settings.practice_mode = match mode.trim() {
            "melody" => subarashi_player::practice::PracticeMode::Melody,
            "rhythm" => subarashi_player::practice::PracticeMode::Rhythm,
            "recital" => subarashi_player::practice::PracticeMode::Recital,
            _ => subarashi_player::practice::PracticeMode::Watch,
        };
        app.apply_practice_setup();
    }
    if std::env::var("SUBARASHI_PRACTICE_UI").is_ok() {
        chrome.practice_open = true;
        chrome.drawer_snap();
    }

    let mut landing = Landing::new();

    // the harness can open straight into the player for scene screenshots
    if std::env::var("SUBARASHI_PLAYER").is_ok() {
        app.screen = Screen::Player;
    }
    // …or open one piece directly: SUBARASHI_OPEN=file.abcd1234
    if let Ok(id) = std::env::var("SUBARASHI_OPEN") {
        if !app.open_piece(id.trim()) {
            eprintln!("no such piece {}", id);
        }
    }
    // …or stock the library with a few files: SUBARASHI_IMPORT=a.mid,b.mid
    if let Ok(list) = std::env::var("SUBARASHI_IMPORT") {
        for path in list.split(',') {
            let p = std::path::Path::new(path.trim());
            match app.import_midi(p) {
                Some(id) => eprintln!("imported {} as {}", path, id),
                None => eprintln!("could not import {}", path),
            }
        }
    }

    let mut frame = 0;
    loop {
        let dt = get_frame_time().min(0.05);
        ui.begin(dt);

        // hand mutes follow the settings every frame — cheap atomics
        let mask = (!app.settings.left_hand as u32) | ((!app.settings.right_hand as u32) << 1);
        app.audio.set_mute_mask(mask);

        let sw = screen_width();
        let sh = screen_height();

        match app.screen {
            Screen::Library => {
                // escape closes the search first, the app second
                if is_key_pressed(KeyCode::Escape) && ui.active.is_none() {
                    app.flush();
                    break;
                }
                landing.update_and_draw(&mut app, &mut ui, sw, sh);
            }
            Screen::Player => {
                // ---- gather your playing ----
                // typing rows as a little piano, comma and period shift the octave
                if app.settings.virtual_piano {
                    if is_key_pressed(KeyCode::Comma) {
                        app.base_octave = (app.base_octave - 1).clamp(1, 7);
                    }
                    if is_key_pressed(KeyCode::Period) {
                        app.base_octave = (app.base_octave + 1).clamp(1, 7);
                    }
                    for key in TYPING_KEYS.iter().chain(TYPING_BLACK_KEYS.iter()) {
                        if is_key_pressed(*key) {
                            if let Some(pitch) = typing_key_to_pitch(*key, app.base_octave) {
                                app.input.push_local(InputNote { pitch, vel: 92, on: true });
                            }
                        }
                        if is_key_released(*key) {
                            if let Some(pitch) = typing_key_to_pitch(*key, app.base_octave) {
                                app.input.push_local(InputNote { pitch, vel: 0, on: false });
                            }
                        }
                    }
                }

                // the on-screen keys themselves are playable — press, hold, slide
                let piano = PianoLayout::new(sw, sh);
                if is_mouse_button_pressed(MouseButton::Left) && !ui.click_used {
                    let (mx, my) = mouse_position();
                    if let Some(pitch) = piano.key_at(mx, my, sh) {
                        app.mouse_key = Some(pitch);
                        app.input.push_local(InputNote { pitch, vel: 92, on: true });
                        ui.mouse_pressed = false;
                        ui.click_used = true;
                    }
                }
                if app.mouse_key.is_some() {
                    if is_mouse_button_down(MouseButton::Left) {
                        // sliding across the keys plays glissando
                        let (mx, my) = mouse_position();
                        if let Some(pitch) = piano.key_at(mx, my, sh) {
                            if Some(pitch) != app.mouse_key {
                                if let Some(old) = app.mouse_key {
                                    app.input.push_local(InputNote { pitch: old, vel: 0, on: false });
                                }
                                app.input.push_local(InputNote { pitch, vel: 92, on: true });
                                app.mouse_key = Some(pitch);
                            }
                        }
                    } else if let Some(old) = app.mouse_key.take() {
                        app.input.push_local(InputNote { pitch: old, vel: 0, on: false });
                    }
                }

                // ---- commands ----
                if is_key_pressed(KeyCode::Space) {
                    app.toggle_play();
                }
                let t = app.position();
                if is_key_down(KeyCode::Right) {
                    app.practice_seek(t + 0.08);
                }
                if is_key_down(KeyCode::Left) {
                    app.practice_seek(t - 0.08);
                }
                if is_key_pressed(KeyCode::Escape) {
                    if app.results.is_some() {
                        app.results = None;
                    } else {
                        app.go_home();
                    }
                }

                // scripted presses land by the wall clock, as a player's would —
                // song time is no use here: it freezes while it waits for you
                script_wall += dt;
                while script_i < script.len() && script[script_i].0 <= script_wall {
                    let (_, pitch, on) = script[script_i];
                    app.input.push_local(InputNote { pitch, vel: 92, on });
                    script_i += 1;
                }

                // the practice state is computed first, then your playing is
                // judged against it — otherwise a press lands in a frame
                // where nobody is waiting for it yet
                app.update_practice();

                // the autopilot flies the melody-practice waits end to end
                if autopilot {
                    pilot_wall += dt;
                    let waiting = app.practice.expected_pitches(app.position());
                    if !waiting.is_empty() {
                        if pilot_wait_since.is_none() {
                            pilot_wait_since = Some(pilot_wall);
                        }
                        if pilot_wall - pilot_wait_since.unwrap() > 0.18 && pilot_release_at.is_none() {
                            for pitch in &waiting {
                                app.input.push_local(InputNote { pitch: *pitch, vel: 92, on: true });
                            }
                            pilot_release_at = Some(pilot_wall + 0.35);
                        }
                    } else {
                        pilot_wait_since = None;
                    }
                    if let Some(rel) = pilot_release_at {
                        if pilot_wall >= rel {
                            for pitch in app.practice.held_pitches() {
                                app.input.push_local(InputNote { pitch, vel: 0, on: false });
                            }
                            pilot_release_at = None;
                            pilot_wait_since = None;
                        }
                    }
                }

                app.process_input();

                // scene first (at the scrubbed position when dragging), chrome on top
                let scene_t = chrome.scene_position(&app);
                paint_scene(&mut app, &mut note_fx, &puff, &ui.fonts.inter.clone(), scene_t, sw, sh);
                chrome.update_and_draw(&mut app, &mut ui, &piano, sw, sh);

                // practice and progress accrue while the music plays
                app.tick_practice(dt);
            }
        }

        frame += 1;
        if let Some(path) = &shot {
            let want: u32 = std::env::var("SUBARASHI_FRAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(12);
            if frame == want {
                get_screen_data().export_png(path);
                eprintln!("wrote {path}");
                eprintln!(
                    "state: pos={:.2} wall={:.2} script_i={} hits={} misses={} extras={} waiting={:?} held_frames={}",
                    app.position(),
                    script_wall,
                    script_i,
                    app.practice.pass.hits,
                    app.practice.pass.misses,
                    app.practice.pass.extras,
                    app.practice.waiting_on,
                    app.audio.clock.hold_frame(),
                );
                break;
            }
        }

        next_frame().await
    }
    app.flush();
}
