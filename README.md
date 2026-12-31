# Utakey

A calm, elegant falling-notes piano player for macOS, Windows and Debian, written in Rust.

The app opens on Home: the piece you are in the middle of with the bar where
you stopped, all the others and how far you have got in each, and the week in
practice. Drop a MIDI or MusicXML file
anywhere in the window and it joins them. Open a piece and there is a full
88-key piano along the bottom, coloured bars falling towards the keys; when a
bar reaches its key the key lights and the note sounds. Above, the sheet music
follows along in a small engraved score, with a band of lime over the moment
that sounds, turning the page a bar early — click it anywhere to jump there.

Everything there is to set is in one place, Settings: on Home from the side, and
beside the music while it plays, so what you change shows at once.

Two more places are on Home. **Piano** is an instrument to sit down at: choose a
piano, its room and its tone, and play it with a MIDI keyboard, the mouse or the
typing keys. The **Studio** is for songs of your own: record or draw notes, write
chords and have the piano play them, and save the song as MIDI or as sound.

It is made to be added to. [Extensions](#extensions) can follow what you play,
show panels, write on the music, bring sounds, pieces and wallpapers, or hand the
player over to an AI agent, and a new one starts with a click.

## Getting it

The [releases](https://github.com/jviars/Utakey/releases) have it ready
to run. The app was called Subarashi Player before, and so are the files of
version 0.1.

- **Mac** (Apple silicon, macOS 11 or later): unzip it and drag the app into
  Applications. It isn't signed with an Apple certificate, so the first time macOS
  refuses to open it; allow it under System Settings → Privacy & Security → Open
  Anyway.
- **Windows** (64-bit, 10 or later): unzip it anywhere and open
  `Utakey.exe`. It isn't signed either: choose More info → Run anyway.
- **Debian** (12 or later, 64-bit PC): `sudo apt install ./utakey_*.deb`,
  from the folder it is in.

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
- Piano: every piano you have in a row, with tone, touch, room and reverb beside it.
  Pedals and other controls of a MIDI keyboard work as the standard has them, half
  pedalling included, and each can be given another part to play: move it once and
  choose. What you just played can be kept as a song without having pressed record
- Studio: a piano roll with a line of chords and one of parts above it, and loudness
  and pedal below. Record with a count-in, on top of what is there; put notes on the
  beat, by as much as you like; change a chord and its notes come along. Playing
  patterns, from ballads to stride, play the chords you wrote; find one by tapping its
  rhythm, or save bars of your own as one. Any piece can be opened there as a copy
- Trouble spots: bars you often get wrong are marked under the timeline. Click
  one and it goes round until it sits
- Speed trainer: a loop starts slowly and gets faster each time you play it well
- Record yourself, hear it back, and see your notes over those of the piece, with
  the wrong ones in coral. A recording can become a piece of its own
- Transpose any piece up to an octave up or down, sheet music included
- Practice tooling: drag over bars in the sheet music to loop them (with
  auto-restart after a chosen number of mistakes), a bar counted in before the
  music, bookmarks within a piece, a metronome that follows the time
  signature, speed from 25% to 150%
- Reverb: the piano stands in a room, a hall, a church or nothing at all, and you
  choose how much of it you hear. It works with every piano sound. A MIDI file that
  asks for reverb of its own gets it, until you choose something else
- All three pedals of a MIDI piano: sustain, sostenuto and soft. Without one, hold
  Tab. Those written in a piece are followed, or not if you'd rather
- Made for a steady 60 frames a second. On a slower computer, choose Fast under
  Settings → Look → Graphics; the player offers it when it falls behind
- Labels your way: note names in English or fixed-do or movable-do, scale
  numbers, octave numbers, finger hints where the file carries them — written
  on the falling bars or on the keys themselves, or not at all
- Sheet music can be hidden, leaving only the falling notes
- A library that remembers: progress per piece in bars and seconds, "last
  played" in friendly words, practice minutes charted across the week. The …
  beside a piece shows its best grade, the time put in and every graded pass,
  and renames or removes it
- Add music by dropping a file anywhere, or choosing one — it is copied into the
  library, so moving the original breaks nothing. MIDI files, and MusicXML
  (`.musicxml`, `.xml`, `.mxl`) as MuseScore, Finale, Sibelius and Dorico export
  it, with its fingering, clefs and spelling. Repeats are played out; of a score
  for piano and others only the piano part is opened
- Four easy pieces to start with, on Home until you have some of your own
- Removed a piece by mistake? Undo brings it back with its history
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
- Notes fall as fast as you like without the music changing speed, paler where it
  is quiet, with faint lines where bars begin
- Note effects: ripples, petals, dust — and weather: mist, rain, snow
- SoundFont synthesis (bundled TimGM6mb), sample-accurate sequencing. Other
  pianos can be downloaded under Sound, free ones from
  [FreePats](https://freepats.zenvoid.org), from an upright to a concert grand; or
  load a SoundFont of your own
- Light, dark, or in colours of your own, and most of what is on Home and in the
  player's top row can be put away
- Full screen, where the top bar steps aside while you play; on a Mac a menu bar
  with everything in it, and a window whose controls sit beside its buttons

## Extensions

An extension is a folder, passed on as one `.spext` file. **Packs** bring
themes, wallpapers, hand colours, piano sounds and pieces. **Integrations** are
programs in any language that follow the music and your playing. They can show
panels and pages of their own, put buttons in the player's top row, write and draw
on the notes, light keys, play sounds, set up practice, change the colours, hide
parts of the app and make films. **Extensions**, on Home, shows them all; each has
a page there with pictures and its settings, and says what it may do before it runs.

To write one, press **New** on Home, then **New extension**: you get one that
works, in Python, that starts again whenever you save.
[The guide](examples/README.md) explains everything there is.

These come with the player, in `extensions/`, and are off until you switch them
on. All but MP3 to MIDI need Python 3.8 or later on the computer.

- **Chord names** writes the name of each chord over the falling notes, names what
  you hold down, and lists the chords of a piece.
- **Chord ideas** suggests the next chord for a song in the Studio, or another one
  in its place, with a word on what it does. Hear it first, then click it in.
- **Ear training** plays intervals, chords and melodies to recognise. What you
  miss comes back.
- **Daily goal** keeps count of today's minutes on Home, and suggests the passage
  most worth another look.
- **MP3 to MIDI** turns a recording of a piano into a piece to practise, with bars,
  a key and a part for each hand. Drop an MP3, WAV, FLAC, M4A or OGG on the window,
  or choose it under **New song**. Two models can listen, Transkun (58 MB) and
  ByteDance's (154 MB); one is downloaded the first time you use it, and the
  recording never leaves the computer. It is best with a piano on its own.
- **Video export** turns a piece, or only its loop, into an MP4 that looks the
  way the player looks: 1080p, 1440p, 4K or tall, at 30 or 60 frames a second,
  with or without the title and the sheet music at the top.
  It needs [ffmpeg](https://ffmpeg.org). The film goes in Movies (Videos on
  Windows and Linux).
- **AI agents** lets Claude Code, or any agent that speaks the Model Context
  Protocol, do in the player what you can do while it is open: play, loop bars, set
  up practice, read the score, your history and your recordings, write on the
  music, change every setting, add pieces and write new ones, and look at the
  window and click in it. What an extension may do is still only yours to allow.
  Turn it on, then choose **Connect Claude Code** or **Connect another agent**
  beneath it. It listens only on this computer, and
  only to who has the key it keeps in its own folder.

## Building

```
cargo build --release
cargo run
```

The logo in `assets/branding` is the app's face: on a tile with round corners as
the icon, white or black as the computer is set, and with nothing behind it
inside the app. On a Mac the icon in the Dock changes while the app is open; when
it is closed it follows the icon style in System Settings, under Appearance. Windows
builds embed the icon in the exe automatically, and
`sh packaging/make_macos_app.sh` produces a real `Utakey.app`
with the icon in the Dock and the extensions inside. On Windows,
`sh packaging/make_windows_zip.sh` in Git Bash makes the zip (on a Mac too, with
mingw-w64), and on Debian `sh packaging/make_deb.sh` makes the package. GitHub can
do and test both when asked to (`.github/workflows/packages.yml`). Regenerate every icon from a new master with
`python3 packaging/make_icons.py` (needs Pillow).

Movement (`src/motion.rs`) follows the Mac's "Reduce motion" setting: with
it on, everything goes where it goes at once.

`sh packaging/make_spext.sh extensions/video-export` packs an extension's
folder into one `.spext` file, in `packaging/dist/`, as **Pack it** does on the
page of one you are writing.

MP3 to MIDI runs a program of its own, from `programs/mp3-to-midi`. The packages
above build it too; to have it in a checkout, run `sh packaging/build_programs.sh`,
which fetches the newer Rust it needs.

Everything needed is bundled: the Canon in D, the pieces to start with, the soundfont, the music and
interface fonts. It takes Rust 1.87+, and on Debian `libasound2-dev`,
`libwayland-dev` and `pkg-config`.

Settings live beside your other app settings (`~/Library/Application
Support/Utakey` on macOS, `%APPDATA%\Utakey` on Windows,
`~/.config/Utakey` on Debian),
extensions in an `extensions` folder there. What Subarashi Player kept in its own
folder is moved there the first time Utakey opens.

`cargo test` runs the tests. `src/harness.rs` lists environment variables that
make the app run by itself and write a screenshot; `tools/make_wallpapers.py`
draws the wallpapers again (needs NumPy and Pillow).

## Bundled song

Canon in D by Johann Pachelbel — the three violins and the cello each get
their own staff, so the sheet music reads like a little score. The MIDI comes
from the Mutopia Project (CC BY 4.0); see `assets/ATTRIBUTION.md` for every
bundled asset and its license.
