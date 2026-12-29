#!/usr/bin/env python3
"""AI agents: lets an agent such as Claude Code use Subarashi Player.

One file, two programs:

  agents.py         run by the player, as any extension is. It keeps a door
                    open on this computer and passes on what comes through it.
  agents.py serve   run by the agent, with where the door is. It speaks MCP,
                    the Model Context Protocol, on its input and output, and
                    knocks there.

The door is on the loopback address only, and what comes through must hold the
key in door.json, which nobody but you can read. Needs Python 3.8 or later.
"""

import json
import os
import queue
import secrets
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
# the player gives every extension a folder to write in; its own may be inside
# the app, where nothing may be changed
KEEP = Path(os.environ.get("SUBARASHI_DATA") or HERE)
DOOR = Path(sys.argv[2]) if len(sys.argv) > 2 else KEEP / "door.json"
VERSION = "1.1.0"
PATIENCE = 15


# ---- the side the player runs ----


class Bridge:
    def __init__(self):
        self.key = secrets.token_hex(24)
        self.speaking = threading.Lock()
        self.waiting = {}
        self.count = 0

    def send(self, request):
        print(json.dumps(request), flush=True)

    def ask(self, request):
        """one request to the player, and its answer"""
        answer = queue.Queue(1)
        with self.speaking:
            self.count += 1
            number = self.count
            self.waiting[number] = answer
            self.send({**request, "id": number})
        try:
            return answer.get(timeout=PATIENCE)
        except queue.Empty:
            return {"event": "error", "about": "The player didn't answer in time. If its window is minimised, ask the person to bring it back"}
        finally:
            self.waiting.pop(number, None)

    def open_door(self):
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(8)
        # made unreadable to others before there is anything in it to read
        new = DOOR.with_suffix(".new")
        new.unlink(missing_ok=True)
        with os.fdopen(os.open(new, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
            json.dump({"port": listener.getsockname()[1], "key": self.key}, file)
        os.replace(new, DOOR)
        threading.Thread(target=self.welcome, args=(listener,), daemon=True).start()

    def welcome(self, listener):
        while True:
            visitor, _ = listener.accept()
            threading.Thread(target=self.serve, args=(visitor,), daemon=True).start()

    def serve(self, visitor):
        with visitor, visitor.makefile("rw", encoding="utf-8", newline="\n") as line:
            visitor.settimeout(PATIENCE)
            try:
                asked = json.loads(line.readline(1 << 20))
                if not secrets.compare_digest(str(asked.get("key")), self.key):
                    return
                line.write(json.dumps(self.ask(asked["request"])) + "\n")
                line.flush()
            except (OSError, ValueError, KeyError, AttributeError):
                pass  # not somebody who knows how to talk to us

    def copy(self, what, words):
        if to_clipboard(what):
            self.send({"do": "say", "text": words})
        else:
            file = KEEP / "connect.txt"
            file.write_text(what + "\n", encoding="utf-8")
            self.send({"do": "say", "text": f"It couldn't be copied, so it is in {file}"})

    def run(self):
        self.open_door()
        try:
            for line in iter(sys.stdin.readline, ""):
                event = json.loads(line)
                waiting = self.waiting.get(event.get("id"))
                if waiting:
                    waiting.put(event)
                elif event.get("event") == "action" and event["action"] == "claude":
                    self.copy(claude_command(), "Copied. Paste it in a terminal and press Return")
                elif event.get("event") == "action" and event["action"] == "others":
                    self.copy(json.dumps({"mcpServers": {"subarashi-player": server()}}, indent=2), "Copied. Paste it in your agent's settings")
                elif event.get("event") == "shutdown":
                    break
        finally:
            DOOR.unlink(missing_ok=True)


def server():
    return {"command": sys.executable, "args": [str(HERE / "agents.py"), "serve", str(DOOR)]}


def claude_command():
    words = ["claude", "mcp", "add", "--scope", "user", "subarashi-player", "--", server()["command"], *server()["args"]]
    return subprocess.list2cmdline(words) if os.name == "nt" else " ".join(map(shlex.quote, words))


def to_clipboard(text):
    ways = {"darwin": [["pbcopy"]], "win32": [["clip"]]}.get(sys.platform, [["wl-copy"], ["xclip", "-selection", "clipboard"]])
    for way in ways:
        if shutil.which(way[0]):
            data = text.encode("utf-16" if sys.platform == "win32" else "utf-8")
            env = {**os.environ, "LC_CTYPE": "UTF-8"}
            return subprocess.run(way, input=data, env=env, check=False).returncode == 0
    return False


# ---- the side the agent runs ----


class Trouble(Exception):
    """something to tell the agent, in words it can act on"""


CLOSED = "Subarashi Player isn't open, or its AI agents extension is off. Ask the person to open the app and turn the extension on in Settings, under Extensions."


def player(do, **details):
    try:
        door = json.loads(DOOR.read_text(encoding="utf-8"))
        with socket.create_connection(("127.0.0.1", door["port"]), timeout=5) as connection:
            connection.settimeout(PATIENCE + 5)
            with connection.makefile("rw", encoding="utf-8", newline="\n") as line:
                line.write(json.dumps({"key": door["key"], "request": {"do": do, **details}}) + "\n")
                line.flush()
                answer = json.loads(line.readline())
    except (OSError, ValueError, KeyError):
        raise Trouble(CLOSED) from None
    if answer["event"] == "error":
        raise Trouble(answer["about"])
    answer.pop("id", None)
    answer.pop("event", None)
    return answer


NAMES = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "G#", "A", "Bb", "B"]
STEPS = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}


def note_name(pitch):
    return f"{NAMES[pitch % 12]}{pitch // 12 - 1}"


def pitch_of(name):
    """"C4" is middle C, 60"""
    if isinstance(name, int) and not isinstance(name, bool):
        pitch = name
    else:
        text = str(name).strip().replace("♯", "#").replace("♭", "b")
        letter, rest = text[:1].upper(), text[1:]
        octave = rest.lstrip("#b")
        bends = rest[: len(rest) - len(octave)]
        if letter not in STEPS or not octave.lstrip("-").isdigit():
            raise Trouble(f"“{name}” isn't a note. Write it like C4, F#3 or Bb5, or as a MIDI number")
        pitch = STEPS[letter] + bends.count("#") - bends.count("b") + 12 * (int(octave) + 1)
    if not 21 <= pitch <= 108:
        raise Trouble(f"“{name}” isn't on a piano, which goes from A0 to C8")
    return pitch


def round_all(value):
    if isinstance(value, float):
        return round(value, 2)
    if isinstance(value, dict):
        return {key: round_all(inner) for key, inner in value.items()}
    if isinstance(value, list):
        return [round_all(inner) for inner in value]
    return value


def day(seconds):
    return time.strftime("%Y-%m-%d", time.localtime(seconds)) if seconds else None


def find_piece(wanted):
    """a piece by its id, its title, or part of the title"""
    pieces = player("get", what="library")["pieces"]
    low = wanted.strip().lower()
    for fits in (lambda p: p["piece"] == wanted, lambda p: p["title"].lower() == low, lambda p: low in p["title"].lower()):
        found = [p for p in pieces if fits(p)]
        if len(found) == 1:
            return found[0]
        if found:
            raise Trouble("More than one piece fits: " + "; ".join(f"{p['title']} ({p['piece']})" for p in found) + ". Give the id")
    raise Trouble(f"There is no piece “{wanted}”. There is: " + "; ".join(p["title"] for p in pieces))


def score_of(piece=None):
    return player("get", what="score", **({"piece": find_piece(piece)["piece"]} if piece else {}))


def bar_start(score, bar):
    if not 1 <= bar <= len(score["bars"]):
        raise Trouble(f"“{score['title']}” has bars 1 to {len(score['bars'])}")
    return score["bars"][bar - 1]


def bar_end(score, bar):
    return score["bars"][bar] if bar < len(score["bars"]) else score["duration"]


def state():
    return round_all(player("get", what="state"))


def list_pieces():
    out = []
    for p in player("get", what="library")["pieces"]:
        out.append({
            "piece": p["piece"], "title": p["title"], "composer": p["composer"], "seconds": round(p["duration"]), "bars": p["bars"],
            "reached_seconds": round(p["reached"]), "last_played": day(p["last_played"]), "graded_attempts": len(p["attempts"]),
            "bars_that_go_wrong": p["trouble_bars"],
        })  # fmt: skip
    return out


def practice_history(piece=None):
    library = player("get", what="library")
    chosen = [find_piece(piece)] if piece else library["pieces"]
    minutes = lambda days: {day: round(seconds / 60, 1) for day, seconds in days.items()}  # noqa: E731
    return {
        "minutes_by_day_all_pieces": minutes(library["practice_seconds"]),
        "pieces": [{
            "title": p["title"],
            "minutes_by_day": minutes(p["practice_seconds"]),
            "attempts": [{
                "date": day(a["date"]), "mode": a["mode"], "grade": a["grade"], "accuracy_percent": round(a["accuracy"] * 100),
                "average_timing_error_ms": round(a["timing_ms"]),
            } for a in p["attempts"]],
        } for p in chosen],
    }  # fmt: skip


def recordings(piece=None, notes_of=None):
    piece = find_piece(piece)["piece"] if piece else state()["piece"]
    score = player("get", what="score", piece=piece)
    takes = player("get", what="recordings", piece=piece)["recordings"]
    bar_at = lambda t: max(1, sum(start <= t + 0.05 for start in score["bars"]))  # noqa: E731
    out = {
        "title": score["title"],
        "recordings": [{
            "number": i, "date": day(take["date"]), "from_bar": bar_at(take["from"]), "to_bar": bar_at(take["to"] - 0.1),
            "right_notes": take["right"], "of": take["wanted"], "notes_that_are_not_in_the_piece": take["extras"],
            "late_ms_on_average": round(take["late_ms"]), "half_steps_up": take["transpose"],
        } for i, take in enumerate(takes, 1)],
    }  # fmt: skip
    if notes_of is not None:
        if not 1 <= notes_of <= len(takes):
            raise Trouble(f"There are {len(takes)} recordings of “{score['title']}”")
        out["notes"] = [f"bar {bar_at(n['at'])}, {n['at']:.2f} s: {note_name(n['pitch'])} for {n['length']:.2f} s" for n in takes[notes_of - 1]["notes"][:MOST_NOTES]]
    return out


MOST_NOTES = 600
MOST_BARS = 24


def read_score(piece=None, from_bar=1, to_bar=None, hand="both"):
    score = score_of(piece)
    last = min(to_bar or from_bar + 7, len(score["bars"]))
    start = bar_start(score, from_bar)
    if last < from_bar:
        raise Trouble("to_bar comes before from_bar")
    cut = last - from_bar >= MOST_BARS
    last = min(last, from_bar + MOST_BARS - 1)
    metres = score["time_signatures"]
    said = ", ".join(f"{m['beats']}/{m['unit']}" + (f" from bar {m['bar']}" if m["bar"] > 1 else "") for m in metres)
    lines = [f"{score['title']}: {len(score['bars'])} bars in {said}, key signature {key_words(score['key_signature'])}. Beats count from 1."]
    for bar in range(from_bar, last + 1):
        start, end = bar_start(score, bar), bar_end(score, bar)
        beats = [m["beats"] for m in metres if m["bar"] <= bar][-1]
        a_beat = max(end - start, 0.001) / beats
        lines.append(f"\nBar {bar} (at {start:.1f} s)")
        for side, words in (("R", "right"), ("L", "left")):
            if hand not in ("both", words):
                continue
            notes = [n for n in score["notes"] if n["hand"] == side and start - 0.01 <= n["at"] < end - 0.01]
            notes.sort(key=lambda n: (round(n["at"], 2), n["pitch"]))
            told = ", ".join(f"{note_name(n['pitch'])} on {tidy((n['at'] - start) / a_beat + 1)} for {tidy(n['length'] / a_beat)}" + (f" with finger {n['finger']}" if n["finger"] else "") for n in notes)
            lines.append(f"  {words}: {told or 'rest'}")
    if cut:
        lines.append(f"\nAt most {MOST_BARS} bars at a time. Read on from bar {last + 1}.")
    return "\n".join(lines)


def tidy(beats):
    return f"{beats:.2f}".rstrip("0").rstrip(".")


def key_words(sharps):
    if not sharps:
        return "no sharps or flats"
    kind = "sharp" if sharps > 0 else "flat"
    return f"{abs(sharps)} {kind}{'s' if abs(sharps) > 1 else ''}"


def go(bar=None, seconds=None):
    if bar is not None and seconds is not None:
        raise Trouble("Give a bar or seconds, not both")
    if bar is not None:
        seconds = bar_start(score_of(), bar)
    if seconds is not None:
        player("seek", to=seconds)


def open_piece(piece, play=True, bar=None):
    player("open", piece=find_piece(piece)["piece"], paused=True)
    go(bar)
    if play:
        player("play")
    return state()


def play(bar=None, seconds=None):
    go(bar, seconds)
    player("play")
    return state()


def pause():
    player("pause")
    return state()


def go_to(bar=None, seconds=None):
    if bar is None and seconds is None:
        raise Trouble("Say where: a bar, or seconds")
    go(bar, seconds)
    return state()


def loop_bars(from_bar, to_bar):
    if to_bar < from_bar:
        raise Trouble("to_bar comes before from_bar")
    score = score_of()
    start = bar_start(score, from_bar)
    bar_start(score, to_bar)
    player("set_loop", **{"from": start, "to": bar_end(score, to_bar)})
    return state()


def clear_loop():
    player("clear_loop")
    return state()


def set_practice(speed_percent=None, **wants):
    if speed_percent is not None:
        player("set_speed", percent=speed_percent)
    if "mistakes_before_repeat" in wants:
        wants["mistakes"] = wants.pop("mistakes_before_repeat")
    if wants:
        player("set_practice", **wants)
    return state()


def get_look():
    return round_all(player("get", what="look"))


def set_look(**wants):
    player("set_look", **wants)
    return get_look()


def add_piece(path, title=None, composer=None):
    file = Path(path).expanduser()
    if not file.is_absolute():
        raise Trouble("Give the whole path of the file, from / on")
    names = {key: value for key, value in (("title", title), ("composer", composer)) if value}
    return player("add_piece", path=str(file), **names)


def write_piece(title, notes, composer="", beats_per_minute=90, time_signature="4/4", sharps_or_flats=0):
    data = midi_file(notes, beats_per_minute, time_signature, sharps_or_flats)
    with tempfile.TemporaryDirectory(prefix="subarashi-piece-") as folder:
        file = Path(folder) / "piece.mid"
        file.write_bytes(data)
        return player("add_piece", path=str(file), title=title, composer=composer or "Written by an AI agent")


def transpose(half_steps):
    player("transpose", by=half_steps)
    return state()


def write_on_music(notes):
    score = score_of()
    for note in notes:
        bar_start(score, note["bar"])
    player("set_marks", marks=notes)
    return "Written" if notes else "Wiped"


def light_keys(keys, seconds=10):
    player("light_keys", keys=[pitch_of(key) for key in keys], seconds=seconds)
    return "Lit"


def show_message(text):
    player("say", text=text)
    return "Shown"


# ---- writing a midi file ----

PER_BEAT = 480


def variable(number):
    out = [number & 0x7F]
    while number := number >> 7:
        out.insert(0, number & 0x7F | 0x80)
    return bytes(out)


def track(events):
    """events are (tick, order, bytes)"""
    body, last = b"", 0
    for tick, _, data in sorted(events):
        body += variable(tick - last) + data
        last = tick
    body += b"\x00\xff\x2f\x00"
    return b"MTrk" + len(body).to_bytes(4, "big") + body


def midi_file(notes, beats_per_minute, time_signature, sharps):
    try:
        beats, unit = (int(n) for n in time_signature.split("/"))
        power = {1: 0, 2: 1, 4: 2, 8: 3, 16: 4}[unit]
        assert 1 <= beats <= 32
    except (ValueError, KeyError, AssertionError):
        raise Trouble(f"“{time_signature}” isn't a time signature. Write it like 4/4, 3/4 or 6/8") from None
    a_beat = PER_BEAT * 4 // unit
    # the tempo in the file counts quarter notes, whatever the beat is
    a_quarter = round(60_000_000 / beats_per_minute * unit / 4)
    head = [
        (0, 0, b"\xff\x51\x03" + a_quarter.to_bytes(3, "big")),
        (0, 1, b"\xff\x58\x04" + bytes([beats, power, 24, 8])),
        (0, 2, b"\xff\x59\x02" + bytes([sharps & 0xFF, 0])),
    ]
    hands = {"right": [], "left": []}
    for note in notes:
        pitch = pitch_of(note["pitch"])
        bar, beat, length = note.get("bar", 1), note["beat"], note["beats"]
        if beat < 1:
            raise Trouble("Beats count from 1, the first beat of the bar")
        start = round(((bar - 1) * beats + beat - 1) * a_beat)
        # a hair short, so that the same key can be struck again
        end = max(start + 1, start + round(length * a_beat) - 10)
        loud = max(1, min(127, round(note.get("loudness", 0.6) * 127)))
        hand, channel = hands[note.get("hand", "right")], 0 if note.get("hand", "right") == "right" else 1
        hand += [(end, 0, bytes([0x80 | channel, pitch, 0])), (start, 1, bytes([0x90 | channel, pitch, loud]))]
    tracks = [head] + [events for events in hands.values() if events]
    return b"MThd" + (6).to_bytes(4, "big") + b"".join(n.to_bytes(2, "big") for n in (1, len(tracks), PER_BEAT)) + b"".join(map(track, tracks))


# ---- what the agent is told it can do ----


def kind(what, about, **more):
    return {"type": what, "description": about, **more}


def one_of(about, *options):
    return kind("string", about, enum=list(options))


PIECE = kind("string", "A piece in the library: its id, its title, or part of the title")
BAR = kind("integer", "A bar of the piece, counted from 1", minimum=1)
SECONDS = kind("number", "Seconds from the start of the piece", minimum=0)
LABELS = ["None", "English", "FixedDo", "MovableDo", "ScaleDegree"]

NOTE = {
    "type": "object",
    "properties": {
        "pitch": {"type": ["string", "integer"], "description": "Like C4 (middle C), F#3 or Bb5, or a MIDI number"},
        "bar": kind("integer", "Counted from 1", minimum=1),
        "beat": kind("number", "The beat of the bar it starts on, counted from 1. Halfway through beat 2 is 2.5", minimum=1),
        "beats": kind("number", "How many beats it is held", exclusiveMinimum=0),
        "hand": one_of("Who plays it. The part that lies lower on the keyboard becomes the left hand", "right", "left"),
        "loudness": kind("number", "From 0 to 1; 0.6 if left out", minimum=0, maximum=1),
    },
    "required": ["pitch", "bar", "beat", "beats"],
    "additionalProperties": False,
}

READS = {"readOnlyHint": True, "openWorldHint": False}
CHANGES = {"readOnlyHint": False, "destructiveHint": False, "openWorldHint": False}

# name: (what runs, what it does, its arguments, which of them it needs, hints)
TOOLS = {
    "get_state": (state, "What the player shows now: the piece, the position in seconds and bars, whether it is playing, and how practice is set up.", {}, [], READS),
    "list_pieces": (list_pieces, "The pieces in the library, with how far the person has got in each.", {}, [], READS),
    "practice_history": (practice_history, "Minutes practised each day, and the grade and accuracy of every graded attempt. For one piece, or all of them.", {"piece": PIECE}, [], READS),
    "recordings": (
        recordings,
        "What the person recorded of a piece, the latest first: which bars, how many notes were right, how late they came. With notes_of, also every note of one of them.",
        {"piece": PIECE, "notes_of": kind("integer", "The number of a recording in the list, to read what was played in it", minimum=1)},
        [],
        READS,
    ),
    "read_score": (
        read_score,
        f"The notes of a piece, bar by bar and hand by hand. The open piece if none is named. Up to {MOST_BARS} bars at a time, 8 if to_bar is left out.",
        {"piece": PIECE, "from_bar": BAR, "to_bar": BAR, "hand": one_of("Only one hand's notes", "both", "left", "right")},
        [],
        READS,
    ),
    "open_piece": (open_piece, "Open a piece in the player.", {"piece": PIECE, "play": kind("boolean", "Start playing it at once; true if left out"), "bar": BAR}, ["piece"], CHANGES),
    "play": (play, "Play the open piece, from where it is or from a bar or a time.", {"bar": BAR, "seconds": SECONDS}, [], CHANGES),
    "pause": (pause, "Pause.", {}, [], CHANGES),
    "go_to": (go_to, "Move to a bar or a time in the open piece.", {"bar": BAR, "seconds": SECONDS}, [], CHANGES),
    "loop_bars": (loop_bars, "Repeat these bars of the open piece over and over, the last one included.", {"from_bar": BAR, "to_bar": BAR}, ["from_bar", "to_bar"], CHANGES),
    "clear_loop": (clear_loop, "Stop repeating.", {}, [], CHANGES),
    "set_practice": (
        set_practice,
        "How the person practises. Only what is given changes.",
        {
            "mode": one_of("watch: it plays by itself. melody: it waits for each right note. rhythm: it flows and grades the timing. recital: the whole piece at full speed, graded", "watch", "melody", "rhythm", "recital"),
            "hands": one_of("Which hand the person plays; the player plays the other", "both", "left", "right"),
            "speed_percent": kind("number", "100 is the speed as written", minimum=25, maximum=150),
            "metronome": kind("boolean", "Click along on every beat"),
            "count_in": kind("boolean", "Click one bar before the music starts"),
            "mistakes_before_repeat": kind("integer", "In rhythm mode with a loop: how many mistakes send the person back to its start; 0 never does", minimum=0, maximum=20),
        },
        [],
        CHANGES,
    ),
    "transpose": (transpose, "Play the open piece higher or lower than written.", {"half_steps": kind("integer", "Up from what is written, below 0 for down; 0 is as written", minimum=-12, maximum=12)}, ["half_steps"], CHANGES),
    "write_on_music": (
        write_on_music,
        "Write short remarks beside the falling notes of the open piece, each at a bar: “lighter here”, “thumb under”. They replace the ones from before; an empty list wipes them.",
        {"notes": {"type": "array", "minItems": 0, "maxItems": 200, "items": {
            "type": "object",
            "properties": {"bar": BAR, "text": kind("string", "A word or two", maxLength=24)},
            "required": ["bar", "text"],
            "additionalProperties": False,
        }}},
        ["notes"],
        CHANGES,
    ),
    "light_keys": (
        light_keys,
        "Light up keys on the keyboard, to show a chord or a hand position. An empty list puts them out.",
        {"keys": {"type": "array", "items": {"type": ["string", "integer"], "description": "Like C4, F#3 or Bb5"}, "minItems": 0, "maxItems": 20}, "seconds": kind("number", "For how long; 10 if left out", minimum=0, maximum=600)},
        ["keys"],
        CHANGES,
    ),
    "get_look": (get_look, "How the player looks, with the names of the wallpapers and hand colours there are.", {}, [], READS),
    "set_look": (
        set_look,
        "Change how the player looks. Only what is given changes. Names of wallpapers and hand colours come from get_look.",
        {
            "wallpaper": kind("string", "The name of a wallpaper"),
            "hand_colours": kind("string", "The name of a pair of hand colours"),
            "shading": one_of("How the wallpaper is darkened", "Even", "Fade", "Edges"),
            "darken": kind("number", "How much", minimum=0, maximum=0.8),
            "blur": kind("number", "How blurred the wallpaper is", minimum=0, maximum=1),
            "note_style": one_of("The falling notes", "Solid", "Shaded", "Glass"),
            "note_shape": one_of("The ends of the falling notes", "Slanted", "Straight"),
            "note_effect": one_of("What happens where a note lands", "None", "Ripples", "Petals", "Dust"),
            "air_effect": one_of("What drifts through the air", "None", "Mist", "Rain", "Snow"),
            "sheet_music": kind("boolean", "Show the sheet music"),
            "note_speed": kind("number", "How fast the notes fall, 1 is normal. The music keeps its own speed", minimum=0.5, maximum=2),
            "bar_lines": kind("boolean", "Faint lines behind the falling notes where bars begin"),
            "show_loudness": kind("boolean", "Paler notes where the music is quiet"),
            "note_labels": one_of("Written on the falling notes", *LABELS, "FingerHints"),
            "key_labels": one_of("Written on the keys", *LABELS, "Octaves"),
        },
        [],
        CHANGES,
    ),
    "add_piece": (add_piece, "Add a MIDI or MusicXML file on this computer to the library. Returns its id.", {"path": kind("string", "The whole path of the file"), "title": kind("string", "Its title"), "composer": kind("string", "Its composer")}, ["path"], CHANGES),
    "write_piece": (
        write_piece,
        "Write a new piece note by note and add it to the library: an exercise, a warm-up, a simpler version of a hard passage. Returns its id, for open_piece.",
        {
            "title": kind("string", "Its title"),
            "composer": kind("string", "Its composer"),
            "beats_per_minute": kind("number", "90 if left out", minimum=20, maximum=300),
            "time_signature": kind("string", "Like 4/4, 3/4 or 6/8; 4/4 if left out"),
            "sharps_or_flats": kind("integer", "The key signature: 2 for two sharps, -3 for three flats", minimum=-7, maximum=7),
            "notes": {"type": "array", "items": NOTE, "minItems": 1, "maxItems": 5000, "description": "Every note, in any order"},
        },
        ["title", "notes"],
        CHANGES,
    ),
    "show_message": (show_message, "Show the person a short message in the player.", {"text": kind("string", "At most 200 characters", maxLength=200)}, ["text"], CHANGES),
}

ADVICE = (
    "Subarashi Player is a piano practice app on this computer: notes fall onto a keyboard, with sheet music above. "
    "Start with get_state or list_pieces. To set up practice of a hard spot: open_piece, loop_bars, then set_practice with a lower speed. "
    "practice_history, recordings and the bars_that_go_wrong in list_pieces show what went badly; write_piece makes an exercise for it, and write_on_music leaves a remark where it belongs. The person sees and hears everything you do in the player."
)


def described(name):
    _, about, properties, needs, hints = TOOLS[name]
    schema = {"type": "object", "properties": properties, "additionalProperties": False}
    if needs:
        schema["required"] = needs
    return {"name": name, "title": name.replace("_", " ").capitalize(), "description": about, "inputSchema": schema, "annotations": hints}


TYPES = {"string": str, "integer": int, "number": (int, float), "boolean": bool, "array": list, "object": dict}


def check(value, schema, where):
    """as much of JSON Schema as the tools above use"""
    kinds = schema["type"] if isinstance(schema["type"], list) else [schema["type"]]
    if not any(isinstance(value, TYPES[k]) and (k == "boolean" or not isinstance(value, bool)) for k in kinds):
        raise Trouble(f"{where} must be {' or '.join(kinds)}")
    if "enum" in schema and value not in schema["enum"]:
        raise Trouble(f"{where} must be one of {', '.join(schema['enum'])}")
    if "minimum" in schema and value < schema["minimum"] or "exclusiveMinimum" in schema and value <= schema["exclusiveMinimum"]:
        raise Trouble(f"{where} is too small")
    if "maximum" in schema and value > schema["maximum"]:
        raise Trouble(f"{where} is too large: at most {schema['maximum']}")
    if isinstance(value, dict) and "properties" in schema:
        for key in schema.get("required", []):
            if key not in value:
                raise Trouble(f"{where} needs “{key}”")
        for key, inner in value.items():
            if key not in schema["properties"]:
                raise Trouble(f"{where} has no “{key}”, only {', '.join(schema['properties']) or 'nothing'}")
            check(inner, schema["properties"][key], key)
    if isinstance(value, list):
        if not schema.get("minItems", 0) <= len(value) <= schema.get("maxItems", len(value)):
            raise Trouble(f"{where} must hold {schema.get('minItems', 0)} to {schema['maxItems']} items")
        for i, inner in enumerate(value):
            check(inner, schema["items"], f"{where}[{i}]")


# ---- MCP ----

META = "io.modelcontextprotocol/"
MODERN = ["2026-07-28"]
# from before every request said which version it was in
EARLIER = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
ME = {"name": "subarashi-player", "title": "Subarashi Player", "version": VERSION}


class Refused(Exception):
    def __init__(self, code, message, data=None):
        super().__init__(message)
        self.error = {"code": code, "message": message, **({"data": data} if data else {})}


class Server:
    def __init__(self):
        self.greeted = False

    def answer(self, method, params):
        """the result of one request, in the form its version of MCP has"""
        meta = params.get("_meta") if isinstance(params.get("_meta"), dict) else {}
        if method == "initialize":
            self.greeted = True
            wanted = params.get("protocolVersion")
            version = wanted if wanted in EARLIER else EARLIER[0]
            return {"protocolVersion": version, "capabilities": {"tools": {}}, "serverInfo": ME, "instructions": ADVICE}
        if method == "ping":
            return {}
        version = meta.get(META + "protocolVersion")
        if version is None and self.greeted:
            return self.work(method, params)
        if version is None or META + "clientCapabilities" not in meta:
            raise Refused(-32602, f"_meta needs {META}protocolVersion and {META}clientCapabilities, or begin with initialize")
        if version not in MODERN:
            raise Refused(-32022, "Unsupported protocol version", {"supported": MODERN, "requested": version})
        lasting = {"ttlMs": 3_600_000, "cacheScope": "public"}
        if method == "server/discover":
            result = {"supportedVersions": MODERN, "capabilities": {"tools": {}}, "instructions": ADVICE, "_meta": {META + "serverInfo": ME}, **lasting}
        else:
            result = {**self.work(method, params), **(lasting if method == "tools/list" else {})}
        return {"resultType": "complete", **result}

    def work(self, method, params):
        if method == "tools/list":
            return {"tools": [described(name) for name in TOOLS]}
        if method != "tools/call":
            raise Refused(-32601, f"Method not found: {method}")
        name, given = params.get("name"), params.get("arguments") or {}
        if name not in TOOLS:
            raise Refused(-32602, f"Unknown tool: {name}")
        try:
            check(given, described(name)["inputSchema"], name)
            result = TOOLS[name][0](**given)
            text, wrong = result if isinstance(result, str) else json.dumps(result, ensure_ascii=False), False
        except Trouble as why:
            text, wrong = str(why), True
        return {"content": [{"type": "text", "text": text}], "isError": wrong}

    def hear(self, line):
        """one line in; the line to say back, or None"""
        try:
            message = json.loads(line)
        except ValueError:
            return {"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "Parse error"}}
        if not isinstance(message, dict) or not isinstance(message.get("method"), str):
            return {"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "Invalid request"}}
        if "id" not in message:
            return None  # something we are told, not asked
        reply = {"jsonrpc": "2.0", "id": message["id"]}
        try:
            params = message.get("params") or {}
            if not isinstance(params, dict):
                raise Refused(-32602, "params must be an object")
            return {**reply, "result": self.answer(message["method"], params)}
        except Refused as why:
            return {**reply, "error": why.error}
        except Exception as why:
            print(f"{type(why).__name__}: {why}", file=sys.stderr)
            return {**reply, "error": {"code": -32603, "message": "Internal error"}}

    def run(self):
        for line in iter(sys.stdin.readline, ""):
            reply = self.hear(line) if line.strip() else None
            if reply:
                print(json.dumps(reply), flush=True)


if __name__ == "__main__":
    for stream in (sys.stdin, sys.stdout):
        stream.reconfigure(encoding="utf-8")
    if sys.argv[1:2] == ["serve"]:
        Server().run()
    else:
        Bridge().run()
