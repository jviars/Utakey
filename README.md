# Subarashi Player

A calm, elegant falling-notes piano player for macOS and Windows, written in Rust.

The app opens on Home: the piece you are in the middle of with the bar where
you stopped, all the others and how far you have got in each, and the week in
practice. Drop a MIDI file
anywhere in the window and it joins them. Open a piece and there is a full
88-key piano along the bottom, coloured bars falling towards the keys; when a
bar reaches its key the key lights and the note sounds. Above, the sheet music
follows along in a small engraved score, with a band of lime over the moment
that sounds, turning the page a bar early — click it anywhere to jump there.

Everything there is to set is in one place, Settings: on Home from the side, and
beside the music while it plays, so what you change shows at once.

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
- Practice tooling: drag over bars in the sheet music to loop them (with
  auto-restart after a chosen number of mistakes), a bar counted in before the
  music, bookmarks within a piece, a metronome that follows the time
  signature, speed from 25% to 150%
- The sustain pedal of a MIDI keyboard holds the notes you play
- Labels your way: note names in English or fixed-do or movable-do, scale
  numbers, octave numbers, finger hints where the file carries them — written
  on the falling bars or on the keys themselves, or not at all
- Sheet music can be hidden, leaving only the falling notes
- A library that remembers: progress per piece in bars and seconds, "last
  played" in friendly words, practice minutes charted across the week. The …
  beside a piece shows its best grade, the time put in and every graded pass,
  and renames or removes it
- Add music by dropping a MIDI file anywhere, or choosing one — it is copied
  into the library, so moving the original breaks nothing
- Search your pieces; open one and continue where you left off
- Full 88-key piano with key lighting, one falling bar per note
- Each hand in its own colour; either hand can be turned off (sound and picture)
- Play, pause, scrub anywhere; arrow keys nudge, space toggles, escape returns
  to the library
- Engraved sheet music (Bravura/SMuFL): a staff per voice in multi-track
  files, a grand staff for single-track piano pieces; follows the playback,
  page turns a bar early, click-to-jump; notes spelled for the key, with the
  sharps, flats and naturals a bar needs
- Single-track files get their hands split intelligently, at the widest
  silent gap in the keyboard's middle
- Black notes on white paper, or one of eight wallpapers — moss, misty hills,
  pines, still water, dunes, afternoon, marbled ink, plain — or your own picture,
  with shading, darkness and blur. Each brings hand colours that suit it
- Falling notes with slanted ends, like the bars in the logo, or straight ones;
  solid, shaded or glass
- Or pick the hand colours yourself
- Note effects: ripples, petals, dust — and weather: mist, rain, snow
- SoundFont synthesis (bundled TimGM6mb), sample-accurate sequencing
- Extensions, passed on as one `.spext` file: theme packs add wallpapers and
  colour pairs, integrations are programs in any language that follow and
  control the player. Add them under Extensions in Settings; `examples/README.md`
  shows how to write one

## Two extensions of our own

Both are in `extensions/`, and both need Python 3.8 or later on the computer.

- **Video export** turns a piece, or only its loop, into an MP4 that looks the
  way the player looks: 1080p, 1440p, 4K or tall, at 30 or 60 frames a second,
  with or without the title and the sheet music at the top.
  It needs [ffmpeg](https://ffmpeg.org). The film goes in Movies (Videos on
  Windows and Linux).
- **AI agents** lets Claude Code, or any agent that speaks the Model Context
  Protocol, use the player while it is open: play, jump, loop bars, set up
  practice, read the score and your history, change the look, add pieces and
  write new ones. Turn it on, then choose **Connect Claude Code** or **Connect
  another agent** beneath it. It listens only on this computer, and
  only to who has the key it keeps in its own folder.

## Building

```
cargo build --release
cargo run
```

The logo in `assets/branding` is the app's face: on a white tile with round
corners as the icon, and with nothing behind it inside the app. Windows
builds embed the icon in the exe automatically, and
`sh packaging/make_macos_app.sh` produces a real `Subarashi Player.app`
with the icon in the Dock. Regenerate every icon from a new master with
`python3 packaging/make_icons.py` (needs Pillow).

Movement (`src/motion.rs`) follows the Mac's "Reduce motion" setting: with
it on, everything goes where it goes at once.

`sh packaging/make_spext.sh extensions/video-export` packs an extension's
folder into one `.spext` file, in `packaging/dist/`.

Everything needed is bundled: the Canon in D, the soundfont, the music and
interface fonts. Rust 1.87+ on macOS or Windows; no other dependencies.

Settings live beside your other app settings (`~/Library/Application
Support/SubarashiPlayer` on macOS, `%APPDATA%\SubarashiPlayer` on Windows),
extensions in an `extensions` folder there.

`cargo test` runs the tests. `src/harness.rs` lists environment variables that
make the app run by itself and write a screenshot; `tools/make_wallpapers.py`
draws the wallpapers again (needs NumPy and Pillow).

## Bundled song

Canon in D by Johann Pachelbel — the three violins and the cello each get
their own staff, so the sheet music reads like a little score. The MIDI comes
from the Mutopia Project (CC BY 4.0); see `assets/ATTRIBUTION.md` for every
bundled asset and its license.
