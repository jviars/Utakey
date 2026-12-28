use macroquad::prelude::*;
use std::sync::Arc;

use subarashi_player::app::{draw_wallpaper, App};
use subarashi_player::audio::AudioEngine;
use subarashi_player::events::EventBus;
use subarashi_player::render::falling::{draw_falling, key_lights, FallField};
use subarashi_player::render::piano::{draw_keyboard, PianoLayout};

fn window_conf() -> Conf {
    Conf {
        window_title: "Subarashi Player".to_owned(),
        window_width: 1440,
        window_height: 900,
        window_resizable: true,
        ..Default::default()
    }
}

/// Render one frame of the app. Kept separate so the screenshot harness and
/// the real loop share exactly the same painting.
fn paint(app: &mut App) {
    let sw = screen_width();
    let sh = screen_height();
    let layout = PianoLayout::new(sw, sh);
    let field = FallField::new(&layout, app.fall_seconds);
    let t = app.position();

    if let Some(tex) = app.wallpaper_texture() {
        draw_wallpaper(&tex, app.settings.darken);
    } else {
        clear_background(Color::new(0.05, 0.2, 0.12, 1.0));
    }

    let pair = app.registry.color_pair(&app.settings.color_pair_id).unwrap().pair;
    draw_falling(
        &app.song.score,
        t,
        &field,
        &layout,
        &pair,
        app.settings.note_style,
        (app.settings.left_hand, app.settings.right_hand),
    );
    let lights = key_lights(&app.song.score, t);
    draw_keyboard(&layout, &lights, &pair, sh);
}

#[macroquad::main(window_conf)]
async fn main() {
    env_logger_init();
    let sf_bytes: &[u8] = include_bytes!("../assets/TimGM6mb.sf2");
    let mut cursor = std::io::Cursor::new(sf_bytes);
    let sound_font = Arc::new(rustysynth::SoundFont::new(&mut cursor).expect("soundfont must parse"));
    let bus = EventBus::new();
    let audio = AudioEngine::new(sound_font).expect("audio must start");
    let mut app = App::new(audio, bus);

    // self-verification harness: SUBARASHI_SHOT=/path.png SUBARASHI_SEEK=30
    // renders a few frames at a chosen moment, writes the frame, exits.
    let shot = std::env::var("SUBARASHI_SHOT").ok();
    if let Some(seek) = std::env::var("SUBARASHI_SEEK").ok().and_then(|s| s.parse::<f32>().ok()) {
        app.seek(seek);
    }

    if shot.is_none() {
        app.audio.play();
    }

    let mut frame = 0;
    loop {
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
            break;
        }

        paint(&mut app);

        frame += 1;
        if let Some(path) = &shot {
            if frame == 12 {
                get_screen_data().export_png(path);
                eprintln!("wrote {path}");
                break;
            }
        }

        next_frame().await
    }
}

fn env_logger_init() {
    // keep stderr quiet unless asked; extensions and errors report there
}
