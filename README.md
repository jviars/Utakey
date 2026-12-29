# Subarashi Player

A calm, elegant falling-notes piano player for macOS and Windows, written in Rust.

A full 88-key piano sits along the bottom of the screen. Coloured bars, one for
each note, fall towards the keys; when a bar reaches its key the key lights and
the note sounds. Longer bars are longer notes. Above, the sheet music follows
along in a small engraved score, colouring the notes already played and turning
the page a bar early — click it anywhere to jump to that moment.

The controls fade away while the music plays and return when the mouse moves.
The music comes first.

## Features

- Full 88-key piano with key lighting, one falling bar per note
- Each hand in its own colour; either hand can be turned off (sound and picture)
- Play, pause, scrub anywhere; arrow keys nudge, space toggles
- Engraved sheet music (Bravura/SMuFL): one staff per voice, follows the
  playback, page turns a bar early, click-to-jump
- Eight procedural wallpapers — or your own picture — with darken and blur
- Note styles: solid, shaded, glass
- Five colour pairs, deep green + coral and gold by default
- Note effects: ripples, petals, dust — and weather: mist, rain, snow
- SoundFont synthesis (bundled TimGM6mb), sample-accurate sequencing
- Load your own MIDI files with the folder button — each voice gets its own staff
- Extensions: theme packs (wallpapers and colour pairs) drop in today;
  integration extensions (AI support, uploaders, editor support) have their
  architecture — see `examples/README.md` and `src/extension.rs`

## Building

```
cargo build --release
cargo run
```

Everything needed is bundled: the Canon in D, the soundfont, the music and
interface fonts. Rust 1.87+ on macOS or Windows; no other dependencies.

Settings live beside your other app settings (`~/Library/Application
Support/SubarashiPlayer` on macOS, `%APPDATA%\SubarashiPlayer` on Windows),
extensions in an `extensions` folder there.

## Bundled song

Canon in D by Johann Pachelbel — the three violins and the cello each get
their own staff, so the sheet music reads like a little score. The MIDI comes
from the Mutopia Project (CC BY 4.0); see `assets/ATTRIBUTION.md` for every
bundled asset and its license.
