# Subarashi Player

A calm, elegant falling-notes piano player for macOS and Windows, written in Rust.

The app opens into your library: the pieces you play, how far each one has
travelled, and the week in practice. Drop a MIDI file anywhere in the window
and it joins the shelf. Open a piece and you are in the room itself — a full
88-key piano along the bottom, coloured bars falling towards the keys; when a
bar reaches its key the key lights and the note sounds. Above, the sheet music
follows along in a small engraved score, colouring the notes already played and
turning the page a bar early — click it anywhere to jump to that moment.

The controls fade away while the music plays and return when the mouse moves.
The music comes first.

## Features

- Practice, not just playback: connect a MIDI keyboard and the app listens —
  melody practice waits for the correct notes before the music moves on,
  rhythm practice scores your timing as it flows, recital scores a full
  performance of notes, timing and durations
- A results card after each attempt — a grade, your accuracy, hits, misses
  and extra notes — with the history kept per piece in the library
- No keyboard yet? The typing keys play (Z X C… the low octave, Q W E… the
  one above, shift octaves with the comma and period keys), and so does the
  mouse on the keys themselves
- Lighted-keyboard output: keys light on supported hardware for the notes
  the music is waiting for
- Practice tooling: loops over a hard passage (with auto-restart after a
  chosen number of mistakes), bookmarks within a piece, a metronome that
  follows the time signature, tempo control from a third to full speed
- Labels your way: note names in English or fixed-do or movable-do, scale
  numbers, octave numbers, finger hints where the file carries them — written
  on the falling bars or on the keys themselves, or not at all
- Sheet music can be hidden entirely for a pure falling-notes room
- A library that remembers: progress per piece in bars and seconds, "last
  played" in friendly words, practice minutes charted across the week,
  grades earned in practice
- Add music by dropping a MIDI file anywhere, or choosing one — it is copied
  into the library, so moving the original breaks nothing
- Search your pieces; open one and continue where you left off
- Full 88-key piano with key lighting, one falling bar per note
- Each hand in its own colour; either hand can be turned off (sound and picture)
- Play, pause, scrub anywhere; arrow keys nudge, space toggles, escape returns
  to the library
- Engraved sheet music (Bravura/SMuFL): a staff per voice in multi-track
  files, a grand staff for single-track piano pieces; follows the playback,
  page turns a bar early, click-to-jump
- Single-track files get their hands split intelligently, at the widest
  silent gap in the keyboard's middle
- Eight procedural wallpapers — moss, misty hills, pines, still water, dunes,
  afternoon, marbled ink, plain — or your own picture, with darken and blur
- Note styles: solid, shaded, glass
- Five colour pairs, deep green + coral and gold by default
- Note effects: ripples, petals, dust — and weather: mist, rain, snow
- SoundFont synthesis (bundled TimGM6mb), sample-accurate sequencing
- Extensions: theme packs (wallpapers and colour pairs) drop in today;
  integration extensions (AI support, uploaders, editor support) have their
  architecture — see `examples/README.md` and `src/extension.rs`

## Building

```
cargo build --release
cargo run
```

The logo in `assets/branding` is the app's face: the window icon is baked
in at launch, Windows builds embed it in the exe automatically, and
`sh packaging/make_macos_app.sh` produces a real `Subarashi Player.app`
with the icon in the Dock. Regenerate every icon from a new master with
`python3 packaging/make_icons.py` (needs Pillow).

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
