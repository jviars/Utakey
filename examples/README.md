# Extensions

An extension adds something to Utakey: a wallpaper, a piano sound,
a theme, pieces to play, or a program that listens to your playing, shows a
panel or a whole page, draws over the falling notes or takes over the controls. It is a folder with an
`extension.toml` in it, passed on as one `.utaext` file.

- **Packs** bring themes, wallpapers, hand colours, piano sounds and pieces.
  Nothing in them runs.
- **Integrations** are programs, in any language. They can bring all that a pack
  can as well.

This guide has three parts: [using extensions](#using-extensions),
[making one](#making-one) in five minutes, and [everything there
is](#the-manifest) to look up.

## Using extensions

Open **Extensions** from the side of Home; while you play, they are in Settings
as well. A few come with the player and wait there until you turn them on. To add
another, press **Add an extension** and choose the `.utaext` file, or drop it on
the window.

The first time you turn an integration on, the player shows what it asks to
do. Press an extension for its page: pictures of it, its settings, what it brings,
what it may do, and what it last said. **Remove** there takes it away with all it
brought.

What an integration may do is a limit on what the *player* does for it. It is
not a sandbox: the program can do whatever any program you run can do. Only
switch on what you trust.

## Making one

1. On Home, press **New**, then **New extension**, and choose where. The player writes a small extension that works, in a folder named
   after it, and uses it from there.
2. Open `main.py` in an editor. Change something and save. The player notices
   within a second and starts it again.
3. If it stops, its page says why. Anything you `print` shows there too.

It needs Python 3.8 or later, which comes with Apple's developer tools. The
folder holds:

| File | What it is |
| --- | --- |
| `extension.toml` | what the player knows about it |
| `main.py` | your program |
| `utakey.py` | talks to the player, so you don't have to |
| `GUIDE.md` | this guide |

A whole extension can be this short:

```python
#!/usr/bin/env python3
from utakey import Player

player = Player()
for event in player.events():
    if event["event"] == "graded" and event["accuracy"] > 0.95:
        player.say("Lovely!")
```

You already have a folder? At the foot of the Extensions page, press **Make
one**, then **Choose a folder**.

### With `utakey.py`

| | |
| --- | --- |
| `player.events()` | everything that happens, one thing at a time |
| `player.settings`, `player.data` | its settings as they are now; a folder of its own |
| `player.say(text)` | a short message at the bottom of the window |
| `player.state()`, `score()`, `library()`, `recordings()` | how things stand |
| `player.show_panel(title, blocks)`, `close_panel()` | a panel |
| `player.label(text)`, `marks([...])`, `light(keys)`, `draw([...])` | on the music and the keys |
| `player.wear(page, accent=...)`, `hide("week", ...)` | what the app looks like while it runs |
| `player.song()`, `edit_song(label, ...)` | the song that is open in the Studio |
| `player.play(notes)` | sound notes of its own |
| `player.save(name, value)`, `load(name)` | keep something for next time |
| `player.after(seconds, name)` | an event of your own, `timer`, in a while |
| `player.send(request, ...)` | any request in this guide, without waiting |
| `player.ask(request, ...)` | the same, and wait for the answer. Raises `Refused` if it can't be done |

### Passing it on

Press **Pack it** on the page of your extension. You get one `.utaext` file;
whoever drops that on the player has the extension too.

A `.utaext` file is a zip file with another name, so any zip program will do. The
`extension.toml` is at the top of it or in its only folder. The player refuses
one with links, passwords or names that lead outside it, with more than 4000
files, or with more than 512 MB in it once unpacked.

### To learn from

| | |
| --- | --- |
| `examples/twilight-pack` | a pack: a theme, a wallpaper and hand colours |
| `examples/gentle-coach` | the least an integration can be, without `utakey.py` |
| `extensions/chord-names` | words over the music, a panel, a list of buttons |
| `extensions/ear-training` | a game: sounds, keys to press, saved progress |
| `extensions/daily-goal` | cards on Home, charts, practice time |
| `extensions/chord-ideas` | a tab in the Studio that reads and changes the song there |
| `extensions/video-export` | films |
| `extensions/ai-agents` | hands the player over to another program |

## The manifest

```toml
[extension]
id = "my-helper"          # small letters, digits, - _ and .
name = "My helper"
version = "1.0.0"
kind = "integration"      # or "pack"
# the rest is optional
description = "What it is for, in a sentence."
author = "Your name"
icon = "icon.png"         # square, 256 by 256 or so
colour = "#7c5cff"        # its colour where extensions are listed, else one is chosen
pictures = ["one.png"]    # up to 3 of it at work, 960 by 600 or so, PNG or JPEG
```

### What it brings

Any number of each, in a pack or an integration. Files lie in the same folder.

```toml
[[themes]]
name = "Dusk"
page = "#151a2b"          # everything lies on this; light or dark
# optional: what is left out is worked out from the page
ink = "#f2efe9"           # words, and the buttons that matter most
accent = "#e8b04b"        # the bar you are in, and the keys that sound
side = "#1a2034"          # the bar at the side of Home, else as the page
panel = "#20273d"         # what stands out from the page a little
chosen = "#2a3250"        # the line you are on
line = "#262e47"          # between two parts
edge = "#39425f"          # around a button
idle = "#4b5475"          # what is switched off, or still to come

[[wallpapers]]
name = "Evening"
file = "evening.png"      # png or jpeg
# optional: colours that suit the picture
ink = "#101820"           # its darkest shade, to darken it with
left = "#ff9d80"          # left hand
right = "#ffe08a"         # right hand
darken = 0.2              # how dark it starts out, 0 to 0.8

[[color_pairs]]
name = "Ink & pearl"
left = "#7f9bb3"
right = "#ecf0f1"

[[sounds]]
name = "Old upright"
file = "upright.sf2"      # a SoundFont

[[pieces]]
title = "Evening song"
composer = "Me"
file = "evening.mid"      # MIDI or MusicXML

[[patterns]]              # a few bars for the Studio to play over other chords
name = "Slow gospel"
group = "Gospel"          # what it is listed under; the pack's name if left out
file = "slow-gospel.mid"  # up to 16 bars
chord = "C"               # what it is played over; left out, it is heard
```

A theme that can't be read, with words too close to the page, is left out, and the
page of the extension says so. Themes are chosen in Settings, under Look.

Pieces wait on Home under **To start with** until you add them. Patterns are
in the Studio, under **Patterns**. Write them over one chord, with the root at the
bottom: the left hand goes with the root of each new chord, and the right hand
moves to its nearest notes.

### The program

```toml
[integration]
engine = "process"
entry = "main.py"         # a program in this folder
capabilities = ["events.subscribe", "panel.show"]
```

On macOS and Linux the entry needs to be executable (`chmod +x`), with a `#!`
line if it is a script. On Windows a `.py` entry is run with the `py` launcher
that comes with Python; any other script needs a small `.cmd` file as the
`entry`. An app opened from the Finder doesn't have the `PATH` of your terminal,
so look for other programs where they are usually installed too.

| Capability | Lets it |
| --- | --- |
| `events.subscribe` | hear about playing, practice, loops and grades, and ask for the state |
| `events.notes` | hear every note of the music as it sounds |
| `events.keys` | hear which keys you play |
| `player.control` | play, pause, jump, loop, transpose, record, open pieces, set up practice |
| `library.read` | read your pieces, practice history and recordings |
| `score.read` | read the notes of your pieces |
| `studio.read` | read the songs in the Studio, hear what is chosen and changed there, and save the open one as a file |
| `studio.change` | open and begin songs in the Studio, and change the one that is open |
| `library.add` | add MIDI and MusicXML files to the library |
| `look.change` | read and change wallpaper, colours, effects and labels, dress the app in a theme and put parts of it away |
| `panel.show` | show panels |
| `music.mark` | write on the music, draw over the falling notes, light up keys |
| `sound.play` | play notes of its own |
| `video.frames` | have the player film a piece for it |
| `app.control` | use everything in the app that you can use: every menu, every setting, the window itself |
| `network` | nothing in the player, but say so if it uses the internet: people are told |

### Settings

They show on the page of the extension, drawn by the player.

```toml
[[settings]]
id = "goal"
label = "Minutes a day"
kind = "slider"           # options, switch, slider or text
min = 5
max = 60
step = 5
unit = "minutes"
default = 20
hint = "A sentence beneath it"

[[settings]]
id = "level"
label = "How hard"
options = ["Easy", "Medium", "Hard"]   # two to twelve; kind can be left out
```

The program finds them in `hello`, and hears `settings_changed` when you change
one.

### Actions

An action is something to choose from a menu.

```toml
[[actions]]
id = "export"
label = "Export as a video"     # what the menu says
about = "piece"                 # in the menu of every piece. "player" puts it
                                # in the player's; without it, it is on the
                                # extension's page
shortcut = "E"                  # with Shift and Command, or Control
bar = true                      # a small button in the player's top row too
icon = "outward"                # what is on that button
hint = "A sentence on the card" # the rest is optional
button = "Export"
takes = ["pdf"]                 # it is done with files that end like this

[[actions.choices]]             # up to six; the same kinds as settings
id = "size"
label = "Size"
options = ["1080p", "4K"]
```

With choices or a hint it opens a card first, and one that `takes` files has a
place for them there. A file like that also comes to the card when it is dropped
on the window or chosen under **New song**, unless the player itself can read it
or another extension that is on takes it first. Then the program hears:

```json
{"event": "action", "action": "export", "choices": {"size": "1080p"}, "piece": "bundled.canon", "title": "Canon in D", "composer": "Johann Pachelbel", "loop": [12, 20]}
```

and with files their whole paths, `"files": ["/music/waltz.mp3"]`.

On a Mac, actions are in the menu bar as well, under **Extensions**. The icons
there are to choose from: `tiles`, `home`, `folder`, `tune`, `sound`, `keys`,
`practice`, `picture`, `play`, `tick`, `plus`, `search`, `pencil`, `chart`,
`outward`, `fetch` and `note`.

## Talking to the player

The player starts the program and talks to it in lines of JSON: what happens
arrives on standard input, what you want goes to standard output, one object a
line. Flush after each one. What is written to standard error shows on the page
of the extension, and its last line is shown if the program stops.
`utakey.py` does all of this for you.

### What arrives

Times are in seconds, bars count from 1, and pitches are MIDI numbers: 60 is
middle C.

| `event` | With |
| --- | --- |
| `hello` | first of all: `protocol` (1), `version`, `capabilities` you were given, `settings`, and `data`, a folder of its own that stays when it is updated |
| `song_loaded` | `piece`, `title`, `duration`, `note_count`, `key_sig`, `time_sig` |
| `play`, `pause` | `at` |
| `seek` | `to` |
| `ended` | the piece is over |
| `went_home` | the piece was closed |
| `bar_played` | you got through a bar while being judged: `bar`, `hits`, `misses`, `extras` |
| `lap` | a loop has gone round: `from`, `to`, `speed`, and if you were judged `accuracy` and `clean` |
| `graded` | `piece`, `mode`, `grade`, `accuracy` (0 to 1), `timing_ms`, `speed` (percent) |
| `recorded` | you recorded yourself: `piece`, `from`, `to`, `right` of `wanted` notes, `extras`, `late_ms` |
| `loop_changed` | `from`, `to`, or nothing in them |
| `transposed` | `piece`, `by` how many half steps |
| `practised` | practice time was written down: `seconds`, `today` (all of today) and `day` |
| `studio_opened` | another song is open in the Studio: `song`, `title` |
| `studio_changed` | that song is different now: `song`, `step`, and the `label` of what was done |
| `studio_picked` | `picked`: something else is chosen in it |
| `studio_closed` | |
| `theme_changed` | |
| `note_on`, `note_off` | the music plays: `pitch`, `hand`, and `velocity` (0 to 1) |
| `key_down`, `key_up` | you play: `pitch`, and `velocity` |
| `pedal` | `down` |
| `action` | one of its actions was chosen: see above |
| `panel` | something in its panel was used: `panel`, `id`, `value` |
| `panel_closed` | you closed its `panel` |
| `settings_changed` | `settings`, all of them |
| `state`, `library`, `score`, `look`, `recordings`, `loaded` | the answer to `get` and `load` |
| `studio`, `songs`, `patterns`, `song_opened`, `song_edited` | answers about the Studio: see below |
| `piece_added` | `piece`, the id of what you added |
| `film_started`, `film_done` | see below |
| `done` | `id`: a request you numbered was carried out |
| `error` | `about`: what was wrong with a request |
| `shutdown` | finish up; the player is closing or you were switched off. What you `save` right away is still kept |

### What you can ask

```json
{"do": "play"}
{"do": "pause"}
{"do": "seek", "to": 42.5}
{"do": "open", "piece": "bundled.canon", "paused": true}
{"do": "go_home"}
{"do": "set_speed", "percent": 80}
{"do": "set_loop", "bars": [5, 8]}
{"do": "set_loop", "from": 12, "to": 20}
{"do": "clear_loop"}
{"do": "transpose", "by": -2}
{"do": "record"}
{"do": "record", "on": false}
{"do": "set_practice", "mode": "rhythm", "hands": "right", "metronome": true, "count_in": true, "mistakes": 3}
{"do": "set_look", "wallpaper": "Pines", "air_effect": "Snow", "note_shape": "Straight", "sheet_music": false, "note_speed": 0.8}
{"do": "add_piece", "path": "/full/path/to/piece.mid", "title": "Etude", "composer": "Me"}
{"do": "say", "text": "Shown for a moment at the bottom"}
{"do": "get", "what": "state"}
{"do": "get", "what": "score", "piece": "bundled.canon"}
{"do": "save", "key": "best", "value": {"score": 12}}
{"do": "load", "key": "best"}
{"do": "set", "goal": 30}
```

`get` answers `state`, `library`, `look`, `score` or `recordings`. The last two
are of the open piece unless you name another. `set_practice` and `set_look`
change only what you name; `look` lists the names there are to choose from.
`set` changes settings of its own. `save` keeps up to a megabyte in all, and
`null` forgets; larger things go in files in the `data` folder.

In the `state`, `place` says where in Home somebody is: `piano`, `studio` or nothing.
While a song is open in the Studio, that is what is on the piano: `song` is its id,
`piece` is `null`, and `play`, `pause`, `seek`, `set_loop`, `clear_loop` and `record`
are about it.

Put an `id` of your own on a request, a number or a word, and its answer carries
the same `id`: what you asked for, `done` or `error`. Without one you only hear
about errors.

### Panels

```json
{"do": "show_panel", "title": "Ear training", "place": "player", "blocks": [{"type": "big", "text": "7 of 10"}, {"type": "buttons", "buttons": [{"id": "again", "label": "Again", "primary": true}]}]}
{"do": "close_panel"}
```

You say what is in it and the player draws it, with the name of the extension on
it. Send it again to change it. `place` is `player` (beside the music), `home`,
`everywhere`, `side`, a small card at the side of Home, `studio`, a tab beside Edit
and Patterns in the Studio, or `page`: a whole page, with a line of its own in the
bar at the side of Home and an `icon` beside it if you name one. Up to three at once if you name them: `"panel": "scores"`.

| `type` | With |
| --- | --- |
| `heading` | `text` |
| `text` | `text`, and `"soft": true` for a quieter one |
| `big` | `text`, one large word or number, and `detail` beneath it |
| `progress` | `value` from 0 to 1, `label` |
| `bars` | a small chart: `values` (up to 31), `labels`, and a `goal` line across it |
| `rows` | `rows`, each two words: `["Best", "92%"]` |
| `list` | up to 60 `items`, each with `id`, `label` and `detail`. With `"play": true` there is a circle to press in front of it |
| `buttons` | `buttons`, each with `id`, `label`, and `primary` for the one most likely wanted |
| `field` | something to set: the same as a setting, with its `value`. Its own type goes in `kind` |
| `keys` | piano keys to play: `from`, `to`, keys that are `lit` or `wrong`, and `names` |
| `line` | |

A button or a field that is used comes back as `panel`, with its `id` and, for a
field, the new `value`. So does a line of a list; its `value` is `"play"` if the
circle in front was pressed. Keys that are played arrive as `key_down`, like those of
a piano.

### In the Studio

Songs in the Studio are written in beats, not in seconds. A beat is a quarter
note, whatever the metre, and the song begins at 0: in 4/4 the second bar is at 4.

```json
{"do": "get", "what": "studio"}
{"do": "get", "what": "studio", "notes": false}
{"do": "get", "what": "songs"}
{"do": "new_song", "title": "Sketch", "tempo": 90, "beats": 3, "unit": 4, "bars": 16, "key": "A minor"}
{"do": "open_song", "song": "1798647887189"}
{"do": "open_song", "piece": "bundled.canon"}
{"do": "close_song"}
{"do": "edit_song", "label": "Add a fifth", "add": [{"at": 0, "length": 2, "pitch": 67, "velocity": 0.6, "hand": "R"}]}
{"do": "edit_song", "label": "Shape the ending", "clear": [28, 32], "remove": [12, 13], "set": [{"id": 14, "at": 24.5, "velocity": 0.4}]}
{"do": "edit_song", "label": "Another chord", "chords": [{"at": 4, "until": 8, "chord": "F#m7"}]}
{"do": "edit_song", "label": "Set it up", "title": "Rain", "tempo": 84, "key": "D major", "bars": 24, "parts": [{"at": 0, "name": "Verse"}], "pedal": [[0, 3.9], [4, 7.9]]}
{"do": "pick", "chord": 4}
{"do": "pick", "from": 0, "to": 16}
{"do": "pick", "notes": [3, 4, 5]}
{"do": "get", "what": "patterns"}
{"do": "play_pattern", "pattern": "Rolling eighths", "from": 0, "to": 16, "hands": "left"}
{"do": "play_pattern", "pattern": "Rolling eighths", "from": 0, "to": 16, "listen": true}
{"do": "export_song", "path": "/full/path/to/song.mid"}
```

`studio` describes the open song: `notes`, each with an `id` that stays the same as
long as the note is there; `chords`, those somebody `named` and those heard in the
notes; where its `bars` begin, and the same in seconds as `bar_seconds`; its `metres`, `parts`, `pedal` and `tempos`; how many
notes it has, `note_count`; and what is `picked`: `what` sort of thing, `from`, `to`
and the ids of its `notes`. `song` is `null` if none is open. With `"notes": false`
the notes are left out, which is enough for most and a lot less to send.

Everything in one `edit_song` is one step, called by its `label`, and one undo
takes it back. It is done whole or not at all. In this order: `clear` empties a
stretch, `remove` takes out notes, `set` changes what you name of a note, `add`
puts in new ones, and then come the `chords`. The notes under a chord go along to
the new one unless you say `"along": false`; a chord without a name, `"chord": null`,
is heard in the notes again. `parts` and `pedal` replace the ones there are. The
answer, `song_edited`, says if anything `changed`, the ids of the notes you `added`,
one for each and in the same order, and the `step` it is now. Two notes on one key at
one moment are one, so an id can be that of a note that was there.

Opening a `piece` makes a copy to work on; the piece stays as it is. `play_pattern`
has a playing pattern play the chords that are written in a stretch, in place of the
notes there; with `listen` it only sounds. `hands` is `both`, `left` or `right`.
`export_song` writes a `.mid`, or a `.wav` with the piano that is chosen, and
answers when the file is there; it leaves a file of that name alone unless you say
`"replace": true`.

### On the music

```json
{"do": "set_label", "text": "G7", "detail": "wants to go to C"}
{"do": "set_marks", "marks": [{"bar": 5, "text": "slower"}, {"at": 12.5, "text": "Am", "detail": "A minor", "place": "over"}, {"bar": 9, "text": "B", "place": "timeline"}]}
{"do": "light_keys", "keys": [60, 64, 67], "seconds": 2}
```

A label stands over the falling notes until you change it. Marks belong to a
moment, `at` or `bar`: `beside` comes down at the left with the notes, `over`
stands above them until the next, `timeline` is on the line at the top. Each
`set_marks` replaces the last one. Lit keys go out after `seconds`, or with the
next request. All of it is wiped when another piece opens, so send it again after
`song_loaded`.

### Drawing over the notes

```json
{"do": "draw", "shapes": [{"shape": "box", "from": {"at": 60.5, "pitch": 60}, "to": {"at": 62.5, "pitch": 72}, "colour": "#6cb6ff", "strength": 0.2, "round": 10}, {"shape": "line", "from": {"at": 61, "pitch": 50}, "to": {"at": 63, "pitch": 60}, "width": 3}, {"shape": "dot", "at": {"at": 61, "pitch": 50}, "size": 7}, {"shape": "text", "at": {"x": 0.5, "y": 0.2}, "text": "Softly", "size": 22}]}
{"do": "draw", "shapes": []}
```

Shapes over the space the notes fall through: a `box` (with an `edge` it is only
an outline that wide), a `line`, a `dot` or `text`. A place is a moment, `at`, and
a `pitch`, and then the shape comes down with the notes; or `x` and `y`, from 0 to
1 across and down that space, and then it stands still. You can mix the two. A
pitch of 60.5 lies between two keys. Without a `colour` it has the one of lines on
the wallpaper. Each `draw` replaces the last one, with up to 1000 shapes, and all
of them go when another piece opens.

### The look of the app

```json
{"do": "set_theme", "theme": {"page": "#10172a", "accent": "#6cb6ff"}}
{"do": "set_theme", "theme": null}
{"do": "hide", "parts": ["names", "timeline"]}
```

`set_theme` dresses the whole app, with the same colours as a theme in the
manifest. `hide` puts parts of it away: `card`, `search`, `recent` and `week` on Home;
`names`, `record` and `timeline` in the player's top row, and `score` over its notes. Both last as long as the
extension is on, and what the person chose comes back by itself. Settings says
whose colours these are, and what the person chooses there always wins.

### Sounds

```json
{"do": "play_notes", "notes": [{"pitch": 60}, {"pitch": 64, "at": 0.5, "length": 1.5, "velocity": 0.6}]}
{"do": "stop_notes"}
```

They sound on the piano you have chosen, at most 512 at a time, `at` seconds
from now.

### Films

```json
{"do": "film", "port": 50123, "width": 1920, "height": 1080, "fps": 60, "title": true, "sheet_music": false, "from": 12, "to": 20}
```

The player films the piece looking the way the player looks now. Listen on
`port` of this computer first; the player connects and sends, one after the other:

1. eight bytes, the smallest first: how long the sound is
2. the sound, a whole WAV file
3. every frame from the top row down, four bytes to a pixel: red, green, blue
   and one to ignore

`film_started` says how many `frames` there are and how many `seconds` they last,
`film_done` that all are sent. An `error` means it failed or was stopped. Sizes go
from 240 to 4320 pixels each way, in even numbers, at 10 to 120 frames a second.
`piece`, `title`, `sheet_music`, `from` and `to` are optional; without
`sheet_music` it is there if the player shows it. See `extensions/video-export`.

### Everything else

With `app.control` an extension can do what the person at the computer can do.
Ask for it only if that is what it is for: it is the first thing the player says
about it. This is how `extensions/ai-agents` works.

```json
{"do": "get", "what": "commands"}
{"do": "run", "command": "settings:look"}
{"do": "get", "what": "settings"}
{"do": "change", "settings": {"theme": "Dark", "octave_lines": false, "show_week": false}}
{"do": "set_theme", "theme": {"page": "#fbf6ec"}, "keep": true}
{"do": "edit_piece", "piece": "bundled.canon", "title": "Canon"}
{"do": "remove_piece", "piece": "my-piece"}
{"do": "get", "what": "starters"}
{"do": "add_starter", "piece": "bundled.canon"}
{"do": "bookmark", "bar": 12}
{"do": "use_recording", "number": 1, "action": "play"}
{"do": "hear", "what": "both"}
{"do": "add_file", "path": "/full/path/to/upright.sf2"}
{"do": "get", "what": "pianos"}
{"do": "download_piano", "piano": "Disklavier Grand"}
{"do": "get", "what": "extensions"}
{"do": "use_extension", "extension": "chord-names", "on": true}
{"do": "press_keys", "keys": [60, 64, 67], "seconds": 0.5}
{"do": "get", "what": "picture"}
{"do": "click", "x": 720, "y": 450}
{"do": "point", "x": 720, "y": 450}
{"do": "scroll", "x": 720, "y": 450, "down": 200}
{"do": "type", "text": "elise"}
{"do": "press_key", "key": "Escape"}
```

`commands` are the lines of the menus and `settings` every setting with what it
may be; `run` and `change` take their names. A theme with `keep` becomes the
person's own, in place of the one they put together before. `picture` writes what is in the window
to a file and says which. Places are in points from the top left of the window.

Some things stay with the person: whether an extension may be switched on, the
card that asks before something is removed for good, choosing files in the
system's own window, and the clipboard.

## What stays the same

`protocol` is 1, and what is in this guide goes on working while it is. New
events, new fields and new requests may come: leave alone what you don't know.
`theme-pack` is the older name of `pack`.
