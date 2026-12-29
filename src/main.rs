use macroquad::prelude::*;
use std::sync::Arc;

use subarashi_player::app::{draw_wallpaper, App, Screen};
use subarashi_player::landing::Landing;
use subarashi_player::audio::AudioEngine;
use subarashi_player::chrome::Chrome;
use subarashi_player::events::EventBus;
use subarashi_player::render::effects::{draw_air, make_puff, NoteEffects};
use subarashi_player::render::falling::{draw_falling, key_lights, FallField};
use subarashi_player::render::piano::{draw_keyboard, PianoLayout};
use subarashi_player::render::sheet::SheetLayout;
use subarashi_player::ui::{Ui, UiFonts};

fn window_conf() -> Conf {
    Conf {
        window_title: "Subarashi Player".to_owned(),
        window_width: 1440,
        window_height: 900,
        window_resizable: true,
        ..Default::default()
    }
}

/// Render the scene itself: wallpaper, falling notes, keys, sheet music.
/// Everything that is not chrome.
fn paint_scene(app: &mut App, note_fx: &mut NoteEffects, puff: &Texture2D, t: f32, sw: f32, sh: f32) {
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
    );
    // rain and snow fall in front of the notes
    if app.settings.air_effect != subarashi_player::settings::AirEffect::Mist {
        draw_air(app.settings.air_effect, t, sw, sh, puff);
    }
    let lights = key_lights(&app.song.score, t, (app.settings.left_hand, app.settings.right_hand));
    draw_keyboard(&layout, &lights, &pair, sh);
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
                if is_key_pressed(KeyCode::Space) {
                    app.toggle_play();
                }
                let t = app.position();
                if is_key_down(KeyCode::Right) {
                    app.seek(t + 0.08);
                }
                if is_key_down(KeyCode::Left) {
                    app.seek(t - 0.08);
                }
                if is_key_pressed(KeyCode::Escape) {
                    app.go_home();
                }

                let piano = PianoLayout::new(sw, sh);

                // scene first (at the scrubbed position when dragging), chrome on top
                let scene_t = chrome.scene_position(&app);
                paint_scene(&mut app, &mut note_fx, &puff, scene_t, sw, sh);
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
                break;
            }
        }

        next_frame().await
    }
    app.flush();
}
