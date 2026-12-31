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

import base64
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
VERSION = "1.3.0"
PATIENCE = 15
# making a sound file takes longer than anything else
MUCH_PATIENCE = 240


def patience(request):
    return MUCH_PATIENCE if request.get("do") == "export_song" else PATIENCE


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
            return answer.get(timeout=patience(request))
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


CLOSED = "Subarashi Player isn't open, or its AI agents extension is off. Ask the person to open the app and turn it on under Extensions, which is on Home."


def player(do, **details):
    try:
        door = json.loads(DOOR.read_text(encoding="utf-8"))
        with socket.create_connection(("127.0.0.1", door["port"]), timeout=5) as connection:
            connection.settimeout(patience({"do": do}) + 5)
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
    piece = find_piece(piece)["piece"] if piece else piece_now()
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


def song_now():
    """the song that is open in the Studio, if one is: it has the piano then"""
    here = state()
    return player("get", what="studio", notes=False) if here.get("song") else None


def piece_now():
    piece = state()["piece"]
    if not piece:
        raise Trouble("A song is open in the Studio, not a piece. Say which piece you mean")
    return piece


def go(bar=None, seconds=None):
    if bar is not None and seconds is not None:
        raise Trouble("Give a bar or seconds, not both")
    if bar is not None:
        song = song_now()
        if song and not 1 <= bar <= len(song["bar_seconds"]):
            raise Trouble(f"“{song['title']}” has bars 1 to {len(song['bar_seconds'])}")
        seconds = song["bar_seconds"][bar - 1] if song else bar_start(score_of(), bar)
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
    if song_now():
        player("set_loop", bars=[from_bar, to_bar])
        return state()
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


def draw_on_notes(shapes):
    score = None
    for shape in shapes:
        for spot in (shape.get(end) for end in ("from", "to", "at")):
            if spot and "key" in spot:
                key = spot.pop("key")
                # 60.5 is between two keys
                spot["pitch"] = key if isinstance(key, float) else pitch_of(key)
            if spot and "bar" in spot:
                score = score or score_of()
                spot["at"] = bar_start(score, spot.pop("bar"))
    player("draw", shapes=shapes)
    return "Drawn" if shapes else "Wiped"


def make_theme(page, keep=True, **colours):
    player("set_theme", theme={"page": page, **colours}, keep=keep)
    return "Done"


def light_keys(keys, seconds=10):
    player("light_keys", keys=[pitch_of(key) for key in keys], seconds=seconds)
    return "Lit"


def show_message(text):
    player("say", text=text)
    return "Shown"


# ---- everything else the person can do ----

WAITING = "The person is being asked on the screen, and only they can answer. Tell them, and try again once they have"


def told(answer):
    return WAITING if answer.get("waits_for_the_person") else "Done"


def get_settings():
    return player("get", what="settings")["settings"]


def change_settings(settings):
    player("change", settings=settings)
    return [s for s in get_settings() if s["name"] in settings]


def list_commands():
    return [{"command": c["command"], "is": f"{c['menu']} > {c['name']}", "on": c["on"], "can_be_run_now": c["can"]} for c in player("get", what="commands")["commands"]]


def run_command(command):
    player("run", command=command)
    return state()


def edit_piece(piece, title=None, composer=None):
    names = {key: value for key, value in (("title", title), ("composer", composer)) if value is not None}
    player("edit_piece", piece=find_piece(piece)["piece"], **names)
    return "Changed"


def remove_piece(piece):
    found = find_piece(piece)
    player("remove_piece", piece=found["piece"])
    return f"“{found['title']}” is removed. The command “undo” brings it back, for the next few seconds only"


def starter_pieces(add=None):
    pieces = player("get", what="starters")["pieces"]
    if add is None:
        return pieces
    for piece in pieces:
        if add in (piece["piece"], piece["title"]):
            player("add_starter", piece=piece["piece"])
            return f"“{piece['title']}” is in the library"
    raise Trouble("There is no such piece to add. Leave out “add” to see them")


def bookmark(bar=None, seconds=None, remove=False):
    where = {key: value for key, value in (("bar", bar), ("at", seconds)) if value is not None}
    player("bookmark", remove=remove, **where)
    here = piece_now()
    return {"bookmarks_at_seconds": round_all(find_piece(here)["bookmarks"])}


def use_recording(number, action, piece=None):
    player("use_recording", number=number, action=action, **({"piece": find_piece(piece)["piece"]} if piece else {}))
    return "Done"


def hear(what):
    player("hear", what=what)
    return "Done"


def press_keys(keys, seconds=0.5, loudness=0.7):
    player("press_keys", keys=[pitch_of(key) for key in keys], seconds=seconds, velocity=loudness)
    return "Pressed"


def play_notes(notes):
    player("play_notes", notes=[{"pitch": pitch_of(n["pitch"]), "at": n.get("at", 0), "length": n.get("length", 0.5), "velocity": n.get("loudness", 0.7)} for n in notes])
    return "Sounding"


def list_extensions():
    return player("get", what="extensions")["extensions"]


def use_extension(extension, on=None, settings=None, action=None, choices=None, piece=None, files=None):
    wants = {"on": on, "settings": settings, "action": action, "choices": choices, "piece": find_piece(piece)["piece"] if piece else None, "files": [str(Path(file).expanduser()) for file in files] if files else None}
    return told(player("use_extension", extension=extension, **{key: value for key, value in wants.items() if value is not None}))


def add_file(path):
    file = Path(path).expanduser()
    answer = player("add_file", path=str(file))
    return WAITING if answer.get("waits_for_the_person") else answer or "Added"


def pianos(download=None, stop=None):
    if download and stop:
        raise Trouble("Download one or stop one, not both at once")
    if download or stop:
        player("download_piano", piano=download or stop, stop=bool(stop))
    return player("get", what="pianos")["pianos"]


class Picture:
    """what the window looks like now"""

    def __init__(self):
        taken = player("get", what="picture")
        self.size = f"{taken['width']} by {taken['height']}"
        self.data = base64.b64encode(Path(taken["path"]).read_bytes()).decode()


def look():
    return Picture()


def click(x, y, to_x=None, to_y=None):
    if (to_x is None) != (to_y is None):
        raise Trouble("Give both to_x and to_y, or neither")
    player("click", x=x, y=y, **({} if to_x is None else {"to": [to_x, to_y]}))
    return Picture()


def point_at(x, y):
    player("point", x=x, y=y)
    return Picture()


def scroll(x, y, down):
    player("scroll", x=x, y=y, down=down)
    return Picture()


def type_text(text):
    player("type", text=text)
    return Picture()


def press_key(key):
    player("press_key", key=key)
    return Picture()


# ---- the Studio ----


class Bars:
    """where the bars of a song are. The player counts in quarter notes from the
    beginning, an agent in bars and their beats"""

    def __init__(self, song):
        self.starts = song["bars"]
        self.length = song["length"]
        self.metres = song["metres"]

    def metre(self, at):
        return [m for m in self.metres if m["at"] <= at + 1e-6][-1]

    def start(self, bar):
        """it may be one after the end"""
        if bar <= len(self.starts):
            return self.starts[bar - 1]
        last = self.metres[-1]
        return self.length + (bar - 1 - len(self.starts)) * last["beats"] * 4 / last["unit"]

    def place(self, bar, beat=1):
        start = self.start(bar)
        return start + (beat - 1) * 4 / self.metre(start)["unit"]

    def beats(self, bar, count):
        return count * 4 / self.metre(self.start(bar))["unit"]

    def said(self, at):
        """the bar and the beat of a place"""
        bar = max(1, len([s for s in self.starts if s <= at + 1e-6]))
        start = self.starts[bar - 1]
        return {"bar": bar, "beat": round((at - start) * self.metre(start)["unit"] / 4 + 1, 3)}


def the_song(notes=True):
    song = player("get", what="studio", notes=notes)
    if not song["song"]:
        raise Trouble("No song is open in the Studio. list_songs says which there are; open_song and new_song open one")
    return song, Bars(song)


def list_songs():
    songs = player("get", what="songs")["songs"]
    now = player("get", what="studio", notes=False)["song"]
    return {"open": now, "songs": [{"song": s["song"], "title": s["title"], "bars": s["bars"], "seconds": round(s["seconds"])} for s in songs]}


def open_song(song=None, piece=None):
    if piece:
        return player("open_song", piece=find_piece(piece)["piece"])
    if not song:
        raise Trouble("Say which song, or which piece to make a copy of")
    songs = player("get", what="songs")["songs"]
    low = song.strip().lower()
    found = [s for s in songs if s["song"] == song] or [s for s in songs if s["title"].lower() == low] or [s for s in songs if low in s["title"].lower()]
    if len(found) != 1:
        raise Trouble(("More than one song fits: " if found else f"There is no song “{song}”. There is: ") + "; ".join(f"{s['title']} ({s['song']})" for s in found or songs))
    player("open_song", song=found[0]["song"])
    return {"song": found[0]["song"], "title": found[0]["title"]}


def new_song(title, beats_per_minute=100, time_signature="4/4", bars=8, key=None):
    beats, unit = metre_of(time_signature)
    return player("new_song", title=title, tempo=beats_per_minute * 4 / unit, beats=beats, unit=unit, bars=bars, **({"key": key} if key else {}))


def read_song(from_bar=1, to_bar=None):
    song, bars = the_song()
    last = min(to_bar or from_bar + 7, from_bar + MOST_BARS - 1, len(bars.starts))
    if from_bar > last:
        raise Trouble(f"“{song['title']}” has bars 1 to {len(bars.starts)}")
    first, end = bars.start(from_bar), bars.start(last + 1)
    within = lambda at: first - 1e-6 <= at < end - 1e-6
    unit = bars.metre(first)["unit"]
    picked = song["picked"]
    return {
        "title": song["title"],
        "bars": len(bars.starts),
        "key": song["key"],
        "beats_per_minute": round(song["tempo"] * unit / 4, 1),
        "time_signature": "{beats}/{unit}".format(**bars.metre(first)),
        "parts": [{"bar": bars.said(p["at"])["bar"], "name": p["name"]} for p in song["parts"]],
        "chosen_by_the_person": picked if picked["what"] == "nothing" else {"what": picked["what"], "from": bars.said(picked["from"]), "to": bars.said(picked["to"]), "notes": picked["notes"][:200]},
        "chords": [{**bars.said(c["at"]), "chord": c["chord"], "in_the_key": c["numeral"]} for c in song["chords"] if within(c["at"])],
        "notes": [
            {
                "id": n["id"],
                "pitch": note_name(n["pitch"]),
                **bars.said(n["at"]),
                "beats": round(n["length"] * unit / 4, 3),
                "hand": "left" if n["hand"] == "L" else "right",
                "loudness": round(n["velocity"], 2),
            }
            for n in song["notes"]
            if within(n["at"])
        ],
    }


def edit_song(label, remove=None, clear_bars=None, change=None, add=None, chords=None, title=None, beats_per_minute=None, key=None, bars=None, parts=None):
    song, where = the_song()
    edit = {"label": label}
    unit = where.metre(0)["unit"]
    if remove:
        edit["remove"] = remove
    if clear_bars:
        edit["clear"] = [where.start(clear_bars["from_bar"]), where.start(clear_bars.get("to_bar", clear_bars["from_bar"]) + 1)]
    hands = {"left": "L", "right": "R"}
    there = {n["id"]: n for n in song["notes"]}
    edit["set"] = []
    for n in change or []:
        if n["id"] not in there:
            raise Trouble(f"There is no note {n['id']}. read_song gives their ids")
        now = where.said(there[n["id"]]["at"])
        bar, new = n.get("bar", now["bar"]), {"id": n["id"]}
        if "bar" in n or "beat" in n:
            new["at"] = where.place(bar, n.get("beat", now["beat"]))
        if "beats" in n:
            new["length"] = where.beats(bar, n["beats"])
        if "pitch" in n:
            new["pitch"] = pitch_of(n["pitch"])
        if "hand" in n:
            new["hand"] = hands[n["hand"]]
        if "loudness" in n:
            new["velocity"] = n["loudness"]
        edit["set"].append(new)
    edit["add"] = [
        {
            "at": where.place(n["bar"], n["beat"]),
            "length": where.beats(n["bar"], n["beats"]),
            "pitch": pitch_of(n["pitch"]),
            "velocity": n.get("loudness", 0.63),
            **({"hand": hands[n["hand"]]} if "hand" in n else {}),
        }
        for n in add or []
    ]
    edit["chords"] = []
    for c in chords or []:
        at = where.place(c["bar"], c.get("beat", 1))
        until = at + where.beats(c["bar"], c["beats"]) if "beats" in c else where.start(c["bar"] + 1)
        edit["chords"].append({"at": at, "until": until, "chord": c.get("chord"), "along": c.get("notes_go_along", True)})
    if title:
        edit["title"] = title
    if beats_per_minute:
        edit["tempo"] = beats_per_minute * 4 / unit
    if key:
        edit["key"] = key
    if bars:
        edit["bars"] = bars
    if parts is not None:
        edit["parts"] = [{"at": where.start(p["bar"]), "name": p["name"]} for p in parts]
    done = player("edit_song", **edit)
    # one for each in “add”, in the same order
    return {"changed": done["changed"], "ids_of_added_notes": done["added"]} if done["changed"] else "Nothing is different: the song was that way already"


def patterns():
    return [{"pattern": p["pattern"], "name": p["name"], "group": p["group"], "time_signature": f"{p['beats']}/{p['unit']}"} for p in player("get", what="patterns")["patterns"]]


def play_pattern(pattern, from_bar, to_bar, hands="both", listen=False):
    _, where = the_song(notes=False)
    if to_bar < from_bar:
        raise Trouble("to_bar comes before from_bar")
    player("play_pattern", pattern=pattern, **{"from": where.start(from_bar), "to": where.start(to_bar + 1)}, hands=hands, listen=listen)
    return "It sounds now; nothing is changed" if listen else "It is in the song. One undo takes it back"


def export_song(path, replace=False):
    player("export_song", path=str(Path(path).expanduser()), replace=replace)
    return "Saved"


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


def metre_of(time_signature):
    try:
        beats, unit = (int(n) for n in time_signature.split("/"))
        assert 1 <= beats <= 32 and unit in (1, 2, 4, 8, 16)
    except (ValueError, AssertionError):
        raise Trouble(f"“{time_signature}” isn't a time signature. Write it like 4/4, 3/4 or 6/8") from None
    return beats, unit


def midi_file(notes, beats_per_minute, time_signature, sharps):
    beats, unit = metre_of(time_signature)
    power = {1: 0, 2: 1, 4: 2, 8: 3, 16: 4}[unit]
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

CHANGED_NOTE = {
    "type": "object",
    "description": "Only what is given changes",
    "properties": {"id": kind("integer", "Its id, from read_song"), **NOTE["properties"]},
    "required": ["id"],
    "additionalProperties": False,
}
CHORD = {
    "type": "object",
    "properties": {
        "bar": NOTE["properties"]["bar"],
        "beat": NOTE["properties"]["beat"],
        "beats": kind("number", "How many beats it lasts; the rest of its bar from the first beat if left out", exclusiveMinimum=0),
        "chord": kind("string", "Like Am7, F#dim or C/E. Left out, the name goes and it is heard in the notes again"),
        "notes_go_along": kind("boolean", "The notes there are moved to the new chord; true if left out"),
    },
    "required": ["bar"],
    "additionalProperties": False,
}
SONG_BAR = kind("integer", "A bar of the song, counted from 1", minimum=1)

X = kind("number", "Points from the left of the window, as in the picture look gives", minimum=0)
Y = kind("number", "Points from the top", minimum=0)
COLOUR = kind("string", "Like #6cb6ff", pattern="^#[0-9a-fA-F]{6}$")
SPOT = {
    "type": "object",
    "description": "A place over the falling notes. With bar or at, and key, it comes down with the notes; with x and y it stands still",
    "properties": {
        "bar": BAR,
        "at": SECONDS,
        "key": {"type": ["string", "number"], "description": "Like C4 or F#3, or its MIDI number"},
        "x": kind("number", "0 is the left edge, 1 the right", minimum=0, maximum=1),
        "y": kind("number", "0 is the top, 1 where the notes land", minimum=0, maximum=1),
    },
    "additionalProperties": False,
}
KEYS = {"type": "array", "items": {"type": ["string", "integer"], "description": "Like C4, F#3 or Bb5"}, "minItems": 1, "maxItems": 20}

READS = {"readOnlyHint": True, "openWorldHint": False}
DELETES = {"readOnlyHint": False, "destructiveHint": True, "openWorldHint": False}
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
    "draw_on_notes": (
        draw_on_notes,
        "Draw shapes over the falling notes of the open piece: boxes, lines, dots and words. They replace the ones from before; an empty list wipes them.",
        {"shapes": {"type": "array", "minItems": 0, "maxItems": 1000, "items": {
            "type": "object",
            "properties": {
                "shape": one_of("What it is. A box and a line go from one place to another, a dot and text stand at one", "box", "line", "dot", "text"),
                "from": SPOT,
                "to": SPOT,
                "at": SPOT,
                "text": kind("string", "The words of a text", maxLength=120),
                "colour": COLOUR,
                "strength": kind("number", "How much covers what is behind it", minimum=0, maximum=1),
                "edge": kind("number", "Of a box: draw only its outline, this many points wide"),
                "round": kind("number", "Of a box: how round its corners are, in points"),
                "width": kind("number", "Of a line, in points"),
                "size": kind("number", "Of a dot or a text, in points"),
            },
            "required": ["shape"],
            "additionalProperties": False,
        }}},
        ["shapes"],
        CHANGES,
    ),
    "make_theme": (
        make_theme,
        "Dress the whole app in colours of your choosing. What you leave out is worked out from the page. It becomes the person's own theme, in place of the one they put together before, unless keep is false: then it goes when this extension is switched off. To choose a theme that is there already, or to go back, use change_settings with “theme”.",
        {
            "page": {**COLOUR, "description": "What everything lies on, very light or very dark, like #fbf6ec"},
            "ink": {**COLOUR, "description": "Words and the main buttons"},
            "accent": {**COLOUR, "description": "The bar that is played, and the keys that sound"},
            "side": {**COLOUR, "description": "The bar at the side of Home, which else has the colour of the page"},
            "panel": {**COLOUR, "description": "What stands out from the page a little"},
            "keep": kind("boolean", "Make it the person's own theme. True unless you say otherwise"),
        },
        ["page"],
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
            "octave_lines": kind("boolean", "Faint upright lines behind the falling notes where octaves begin"),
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
    # ---- everything else the person can do ----
    "get_settings": (get_settings, "Every setting of the app: what it is for, what it is set to, and what it can be set to. Volume, piano sound, MIDI devices, labels, colours and all the rest.", {}, [], READS),
    "change_settings": (
        change_settings,
        "Change any settings, by the names get_settings gives. Either all of them fit, or none is changed.",
        {"settings": kind("object", "For example {\"volume\": 60, \"wallpaper\": \"Night\", \"metronome\": true}")},
        ["settings"],
        CHANGES,
    ),
    "list_commands": (list_commands, "Every command in the app's menus, whether it is switched on, and whether it can be run right now.", {}, [], READS),
    "run_command": (run_command, "Run a command from the menus, by its id or its name: “record”, “undo”, “full_screen”, “loop_from”, “settings:look”.", {"command": kind("string", "As list_commands gives it")}, ["command"], CHANGES),
    "edit_piece": (edit_piece, "Change the title or the composer of a piece.", {"piece": PIECE, "title": kind("string", "The new title"), "composer": kind("string", "The new composer")}, ["piece"], CHANGES),
    "remove_piece": (remove_piece, "Remove a piece from the library, with its history and recordings. It can be undone for a few seconds only, so ask the person first.", {"piece": PIECE}, ["piece"], DELETES),
    "starter_pieces": (starter_pieces, "Pieces that come with the app or an extension and aren't in the library yet. With add, puts one there.", {"add": kind("string", "The id or the title of the one to add")}, [], CHANGES),
    "bookmark": (bookmark, "Mark a moment of the open piece, or take a mark away. Where the music is now, unless a bar or a time is given.", {"bar": BAR, "seconds": SECONDS, "remove": kind("boolean", "Take the mark there away")}, [], CHANGES),
    "use_recording": (
        use_recording,
        "Play one of the person's recordings back beside the piece, make a piece of its own from it, or delete it. Deleting can't be undone, so ask the person first.",
        {"number": kind("integer", "Its number in what recordings lists; 1 is the latest", minimum=1), "action": one_of("What to do with it", "play", "make_piece", "delete"), "piece": PIECE},
        ["number", "action"],
        DELETES,
    ),
    "hear": (hear, "While a recording plays back: hear only the person, the piece, or both. “nothing” puts the recording away.", {"what": one_of("What sounds", "you", "both", "piece", "nothing")}, ["what"], CHANGES),
    "press_keys": (press_keys, "Press keys on the piano as the person does. It counts as their playing: it is graded and recorded. To only let them hear something, use play_notes.", {"keys": KEYS, "seconds": kind("number", "How long they are held; 0.5 if left out", minimum=0.05, maximum=60), "loudness": kind("number", "From 0 to 1", minimum=0, maximum=1)}, ["keys"], CHANGES),
    "play_notes": (
        play_notes,
        "Let the person hear notes, without them counting as played: a chord, a scale, how a passage should sound. An empty list isn't possible; pause stops the music, not these.",
        {"notes": {"type": "array", "minItems": 1, "maxItems": 500, "items": {
            "type": "object",
            "properties": {
                "pitch": {"type": ["string", "integer"], "description": "Like C4, F#3 or Bb5, or a MIDI number"},
                "at": kind("number", "Seconds from now", minimum=0, maximum=600),
                "length": kind("number", "In seconds; 0.5 if left out", exclusiveMinimum=0),
                "loudness": kind("number", "From 0 to 1", minimum=0, maximum=1),
            },
            "required": ["pitch"],
            "additionalProperties": False,
        }}},
        ["notes"],
        CHANGES,
    ),
    "list_extensions": (list_extensions, "The extensions there are, whether they are on, their settings, and the actions they offer, such as making a video.", {}, [], READS),
    "use_extension": (
        use_extension,
        "Use another extension: run one of its actions, change its settings, or turn it on or off. Turning one on asks the person, on the screen.",
        {
            "extension": kind("string", "Its id"),
            "action": kind("string", "The id of one of its actions"),
            "choices": kind("object", "For the action, by their ids. What is left out stays as it was last"),
            "piece": PIECE,
            "files": kind("array", "For an action that takes files: their whole paths", items=kind("string", "A whole path")),
            "settings": kind("object", "Settings of its own to change, by their ids"),
            "on": kind("boolean", "Turn it on or off"),
        },
        ["extension"],
        CHANGES,
    ),
    "add_file": (
        add_file,
        "Add a file on this computer by its path: music (.mid, .musicxml, .mxl), a piano sound (.sf2), a picture for the wallpaper (.png, .jpg), an extension (.spext, or the folder of one you have written), or a file that another extension takes: a recording of a piano (.mp3 and others) goes to mp3-to-midi, which writes a piece from it. That takes a minute or so, then it is in list_pieces.",
        {"path": kind("string", "The whole path")},
        ["path"],
        CHANGES,
    ),
    "pianos": (
        pianos,
        "Piano sounds that can be downloaded into the app: free recordings of real instruments. Without download it only lists them, with their size, who made them, and how far a download is. Once one is here the app plays with it. Some are hundreds of megabytes, so ask first.",
        {"download": kind("string", "The name of the one to download"), "stop": kind("string", "The name of one to stop downloading")},
        [],
        {"readOnlyHint": False, "destructiveHint": False, "openWorldHint": True},
    ),
    "list_songs": (list_songs, "The person's own songs in the Studio, where music is written and recorded, and which of them is open.", {}, [], READS),
    "open_song": (
        open_song,
        "Open a song in the Studio, or a copy of a piece to work on. The piece itself stays as it is.",
        {"song": kind("string", "Its id, its title, or part of the title"), "piece": PIECE},
        [],
        CHANGES,
    ),
    "new_song": (
        new_song,
        "Begin an empty song in the Studio.",
        {
            "title": kind("string", "What it is called", maxLength=120),
            "beats_per_minute": kind("number", "100 if left out", minimum=20, maximum=400),
            "time_signature": kind("string", "Like 4/4, 3/4 or 6/8; 4/4 if left out"),
            "bars": kind("integer", "8 if left out; it grows as notes are added", minimum=1, maximum=1000),
            "key": kind("string", "Like D major or F# minor"),
        },
        ["title"],
        CHANGES,
    ),
    "read_song": (
        read_song,
        f"The song that is open in the Studio: its key, parts, chords, every note with its id, and what the person has chosen in it. Up to {MOST_BARS} bars at a time, 8 if to_bar is left out.",
        {"from_bar": SONG_BAR, "to_bar": SONG_BAR},
        [],
        READS,
    ),
    "edit_song": (
        edit_song,
        "Change the song that is open in the Studio. Everything in one call is one step, which the person can undo. First notes go, then the others change, then new ones come, then chords.",
        {
            "label": kind("string", "What the step is called, a few words, such as Add a bass line", maxLength=60),
            "remove": kind("array", "Notes to take out, by their ids", items=kind("integer", "An id from read_song"), maxItems=5000),
            "clear_bars": {"type": "object", "description": "Empty these bars, the last one included", "properties": {"from_bar": SONG_BAR, "to_bar": SONG_BAR}, "required": ["from_bar"], "additionalProperties": False},
            "change": {"type": "array", "items": CHANGED_NOTE, "maxItems": 5000},
            "add": {"type": "array", "items": NOTE, "maxItems": 5000},
            "chords": {"type": "array", "description": "Name chords, or change them", "items": CHORD, "maxItems": 1000},
            "title": kind("string", "A new title", maxLength=120),
            "beats_per_minute": kind("number", "A new tempo", minimum=20, maximum=400),
            "key": kind("string", "Like D major or F# minor. It is how things are written; the notes stay"),
            "bars": kind("integer", "How many bars it has. Notes after the last keep it longer", minimum=1, maximum=1000),
            "parts": {
                "type": "array",
                "description": "Its parts, in place of the ones there are",
                "items": {"type": "object", "properties": {"bar": SONG_BAR, "name": kind("string", "Like Verse or Chorus", maxLength=40)}, "required": ["bar", "name"], "additionalProperties": False},
                "maxItems": 100,
            },
        },
        ["label"],
        CHANGES,
    ),
    "list_patterns": (patterns, "Ways of playing chords, such as rolling eighths or a waltz, for play_pattern.", {}, [], READS),
    "play_pattern": (
        play_pattern,
        "Have a pattern play the chords that are written in some bars of the open song, in place of the notes there. Name the chords first with edit_song.",
        {
            "pattern": kind("string", "Its id or name, from list_patterns. It has to have the time signature of the song"),
            "from_bar": SONG_BAR,
            "to_bar": SONG_BAR,
            "hands": one_of("Only what this hand plays; both if left out", "both", "left", "right"),
            "listen": kind("boolean", "Only let it be heard, and change nothing"),
        },
        ["pattern", "from_bar", "to_bar"],
        CHANGES,
    ),
    "export_song": (
        export_song,
        "Save the open song as a MIDI file, or as a sound file with the piano the app plays with.",
        {"path": kind("string", "The whole path, ending in .mid or .wav"), "replace": kind("boolean", "Write over the file that is there")},
        ["path"],
        DELETES,
    ),
    "look": (look, "A picture of the window as the person sees it now.", {}, [], READS),
    "click": (click, "Click in the window, or drag if to_x and to_y are given. Returns a picture of what came of it. For whatever no other tool does; look first to see where things are.", {"x": X, "y": Y, "to_x": X, "to_y": Y}, ["x", "y"], DELETES),
    "point_at": (point_at, "Rest the mouse somewhere without clicking, to see a hint or what lights up.", {"x": X, "y": Y}, ["x", "y"], CHANGES),
    "scroll": (scroll, "Scroll a list or a page in the window.", {"x": X, "y": Y, "down": kind("number", "How many points further down; below 0 for up")}, ["x", "y", "down"], CHANGES),
    "type_text": (type_text, "Type into the field that was clicked.", {"text": kind("string", "What to type", maxLength=400)}, ["text"], CHANGES),
    "press_key": (press_key, "Press a key of the computer's keyboard.", {"key": kind("string", "Space, Enter, Escape, Backspace, Left, Right, Comma, Period, a letter or a digit")}, ["key"], CHANGES),
}

ADVICE = (
    "Subarashi Player is a piano practice app on this computer: notes fall onto a keyboard, with sheet music above. "
    "Start with get_state or list_pieces. To set up practice of a hard spot: open_piece, loop_bars, then set_practice with a lower speed. "
    "practice_history, recordings and the bars_that_go_wrong in list_pieces show what went badly; write_piece makes an exercise for it, and write_on_music leaves a remark where it belongs. "
    "The Studio is where the person writes and records songs of their own: read_song shows the open one and what is chosen in it, edit_song changes it, play_pattern has the piano play its chords, and play and pause work there too. "
    "Everything the person can do here, you can do too: get_settings and change_settings reach every setting, list_commands and run_command every menu, use_extension the other extensions. "
    "For anything left, look shows you the window and click, scroll, type_text and press_key use it. Only the person can agree to a program being turned on or removed. "
    "The person sees and hears everything you do in the player, so say what you are about to do, and ask before you delete something."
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
            if isinstance(result, Picture):
                words = f"The window, {result.size} points"
                return {"content": [{"type": "image", "data": result.data, "mimeType": "image/png"}, {"type": "text", "text": words}], "isError": False}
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
