# Extensions

An extension is a folder with an `extension.toml` in it, packed into one
`.spext` file to pass on. There are two kinds:

- **Theme packs** bring wallpapers and hand colours. Nothing in them runs.
- **Integrations** are programs that follow and control the player.

## Adding one

On Home, under **Extensions**, press **Add one** and choose the `.spext` file,
or drop it on the window. A folder can be dropped too, which is handy while you
are writing one. The player keeps its own copy. If something in it is wrong, the
list says what. The … beside an extension removes it.

An integration stays off until you switch it on. The first time, the player
shows what it asks to do.

The copies are kept in `~/Library/Application Support/SubarashiPlayer/extensions`
on macOS and `%APPDATA%\SubarashiPlayer\extensions` on Windows (**Show folder**).

## Packing one

```
sh packaging/make_spext.sh examples/twilight-pack
```

A `.spext` file is a zip file with another name, so any zip program will do. The
`extension.toml` is at the top of it or in its only folder. The player refuses
one with links, passwords or names that lead outside it, with more than 4000
files, or with more than 512 MB in it once unpacked.

## Theme packs

See `twilight-pack`.

```toml
[extension]
id = "my-pack"          # small letters, digits, - _ and .
name = "My Pack"
version = "1.0.0"
kind = "theme-pack"

[[wallpapers]]
name = "Evening"
file = "evening.png"    # png or jpeg, beside the manifest
# the rest is optional: colours that suit the picture
ink = "#101820"         # the darkest shade in the picture, to darken it with
left = "#ff9d80"        # left hand
right = "#ffe08a"       # right hand
darken = 0.2            # how dark it starts out, 0 to 0.8

[[color_pairs]]
name = "Ink & pearl"
left = "#7f9bb3"
right = "#ecf0f1"
```

## Integrations

See `gentle-coach`: thirty lines of Python that slow a piece down when it went
badly and speed it up when it went well. `extensions/` has two larger ones:
`video-export` and `ai-agents`.

```toml
[extension]
id = "my-helper"
name = "My helper"
version = "1.0.0"
kind = "integration"

[integration]
engine = "process"
entry = "helper.py"     # a program in this folder that can be run
capabilities = ["events.subscribe", "player.control"]
```

The player starts `entry` and talks to it in lines of JSON: what happens arrives
on standard input, what you want goes to standard output, one object a line.
Flush after each one. Anything written to standard error is kept, and its last
line is shown if the program stops.

The capabilities limit what the player will do for a program. They are not a
sandbox: the program itself can do whatever any program you run can do, and the
player says so before it is switched on. On macOS and Linux the entry needs to
be executable (`chmod +x`), with a `#!` line if it is a script. On Windows a `.py`
entry is run with the `py` launcher that comes with Python; any other script needs
a small `.cmd` file that runs it as the `entry`.

An app opened from the Finder doesn't have the `PATH` of your terminal, so look
for other programs where they are usually installed too.

### Actions

A program can put its own lines in the player's menus. Up to six rows of choices
come with one, each with two to four options.

```toml
[[actions]]
id = "export"
label = "Export as a video"     # what the menu says
about = "piece"                 # in the menu of every piece; leave it out for
                                # the extension's own menu
hint = "A sentence on the card" # the rest is optional
button = "Export"

[[actions.choices]]
id = "size"
label = "Size"
options = ["1080p", "4K"]
```

Choosing it shows a card with the choices, and the program then hears about it:

```json
{"event": "action", "action": "export", "choices": {"size": "1080p"}, "piece": "bundled.canon", "title": "Canon in D", "composer": "Johann Pachelbel", "loop": [12, 20]}
```

### Capabilities

| Capability | Lets it |
| --- | --- |
| `events.subscribe` | hear about playing, pausing and grades, and ask for the state |
| `events.notes` | hear every note as it sounds |
| `player.control` | play, pause, jump, change speed, set loops, open pieces |
| `library.read` | read your pieces and practice history |
| `score.read` | read the notes of your pieces |
| `library.add` | add MIDI files to the library |
| `look.change` | read and change wallpaper, colours, effects and labels |
| `video.frames` | have the player film a piece for it |

### What arrives

Times are in seconds.

| `event` | With |
| --- | --- |
| `hello` | `protocol` (1), `version`, `capabilities` you were given |
| `song_loaded` | `piece`, `title`, `duration`, `note_count`, `key_sig`, `time_sig` |
| `play`, `pause` | `at` |
| `seek` | `to` |
| `ended` | |
| `graded` | `piece`, `mode`, `grade`, `accuracy` (0 to 1), `timing_ms`, `speed` (percent) |
| `note_on` | `pitch`, `velocity`, `hand` |
| `theme_changed` | |
| `state`, `library`, `score`, `look` | the answer to `get` |
| `piece_added` | `piece`, the id of what you added |
| `action` | one of your actions was chosen: `action`, `choices`, and for a piece also `piece`, `title`, `composer` and `loop` |
| `film_started`, `film_done` | how a film you asked for is coming along: see below |
| `done` | `id`, a request you numbered was carried out |
| `error` | `about`, what was wrong with a request |
| `shutdown` | finish up; the player is closing or you were switched off |

### What you can ask

```json
{"do": "play"}
{"do": "pause"}
{"do": "seek", "to": 42.5}
{"do": "open", "piece": "bundled.canon", "paused": true}
{"do": "set_speed", "percent": 80}
{"do": "set_loop", "from": 12, "to": 20}
{"do": "clear_loop"}
{"do": "set_practice", "mode": "rhythm", "hands": "right", "metronome": true, "count_in": true, "mistakes": 3}
{"do": "set_look", "wallpaper": "Pines", "air_effect": "Snow", "note_shape": "Straight", "sheet_music": false}
{"do": "add_piece", "path": "/full/path/to/piece.mid", "title": "Etude", "composer": "Me"}
{"do": "say", "text": "Shown for a moment at the bottom"}
{"do": "get", "what": "state"}
{"do": "get", "what": "score", "piece": "bundled.canon"}
```

`get` answers `state`, `library`, `score` or `look`. The score is of the open
piece unless you name another. `set_practice` and `set_look` change only what you
name; `look` lists the names there are to choose from.

Put an `id` of your own on a request, a number or a word, and its answer carries
the same `id`: what you asked for, `done` or `error`. Without one you only hear
about errors.

### Making a film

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
