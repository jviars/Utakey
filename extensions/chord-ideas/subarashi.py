"""Talks to Subarashi Player, so that your program doesn't have to deal with
lines of JSON. Copy this file into the folder of your extension; it needs
nothing but Python 3.8 or later.

    from subarashi import Player

    player = Player()
    player.say("Hello")
    for event in player.events():
        ...

What there is to hear and to ask for is in the guide. Any request can be sent:
`player.ask("get", what="look")` waits for the answer, `player.send("pause")`
doesn't.
"""

import json
import queue
import sys
import threading
import time
from collections import deque


class Refused(Exception):
    """The player couldn't do what it was asked for, and says why."""


class Player:
    def __init__(self):
        # whatever else is printed must not end up between the requests: it
        # shows in the player, on the page of the extension
        self._out, sys.stdout = sys.stdout, sys.stderr
        self._coming = queue.Queue()
        self._aside = deque()
        self._number = 0
        threading.Thread(target=self._listen, daemon=True).start()
        hello = self._next()
        #: the settings from extension.toml, as they are now
        self.settings = hello.get("settings", {})
        #: a folder of your own, for files of any size
        self.data = hello.get("data", "")
        self.capabilities = hello.get("capabilities", [])

    # ---- the bare minimum ----

    def _listen(self):
        for line in sys.stdin:
            self._coming.put(json.loads(line))
        self._coming.put({"event": "shutdown"})

    def _next(self):
        event = self._coming.get()
        if event["event"] == "settings_changed":
            self.settings = event["settings"]
        return event

    def send(self, request, **details):
        """Ask for something without waiting."""
        self._out.write(json.dumps({"do": request, **details}) + "\n")
        self._out.flush()

    def ask(self, request, **details):
        """Ask for something and wait for the answer. What happens in the
        meantime is not lost: `events` brings it afterwards."""
        self._number += 1
        self.send(request, id=self._number, **details)
        while True:
            event = self._next()
            if event.get("id") == self._number and event["event"] != "panel":
                if event["event"] == "error":
                    raise Refused(event["about"])
                return event
            if event["event"] == "shutdown":
                sys.exit(0)
            self._aside.append(event)

    def events(self):
        """Everything that happens in the player, until it closes. The last
        event is "shutdown"."""
        while True:
            event = self._aside.popleft() if self._aside else self._next()
            yield event
            if event["event"] == "shutdown":
                return

    def after(self, seconds, name):
        """An event of your own, {"event": "timer", "name": name}, in a while."""

        def wait():
            time.sleep(seconds)
            self._coming.put({"event": "timer", "name": name})

        threading.Thread(target=wait, daemon=True).start()

    # ---- what most extensions need ----

    def say(self, text):
        self.send("say", text=text)

    def state(self):
        """The open piece, where the music is, how it is practised."""
        return self.ask("get", what="state")

    def score(self, piece=None):
        """All the notes of a piece; the open one if none is named."""
        return self.ask("get", what="score", **({"piece": piece} if piece else {}))

    def library(self):
        return self.ask("get", what="library")

    def recordings(self, piece=None):
        """What was recorded of a piece, the latest first."""
        return self.ask("get", what="recordings", **({"piece": piece} if piece else {}))["recordings"]

    def song(self, notes=True):
        """The song that is open in the Studio, counted in quarter notes; its
        "song" is None if none is."""
        return self.ask("get", what="studio", notes=notes)

    def edit_song(self, label, **changes):
        """Change it. All of it is one step that can be undone, called `label`:
        edit_song("Add a fifth", add=[{"at": 0, "length": 1, "pitch": 67}])"""
        return self.ask("edit_song", label=label, **changes)

    def show_panel(self, title, blocks, panel="main", place="player", icon=""):
        """Put up a panel, or change the one that is there."""
        self.send("show_panel", panel=panel, title=title, place=place, icon=icon, blocks=blocks)

    def draw(self, shapes):
        """Shapes over the falling notes, in place of the last ones."""
        self.send("draw", shapes=shapes)

    def wear(self, page=None, **colours):
        """Dress the app in these colours, or in the person's own again."""
        self.send("set_theme", theme={"page": page, **colours} if page else None)

    def hide(self, *parts):
        """Put parts of the app away while this runs; without any, none."""
        self.send("hide", parts=parts)

    def close_panel(self, panel="main"):
        self.send("close_panel", panel=panel)

    def label(self, text="", detail=""):
        """A word over the falling notes. Without one it goes away."""
        self.send("set_label", text=text, detail=detail)

    def marks(self, marks):
        """Words on the music: [{"bar": 5, "text": "G"}]"""
        self.send("set_marks", marks=marks)

    def light(self, keys, seconds=None):
        self.send("light_keys", keys=keys, **({} if seconds is None else {"seconds": seconds}))

    def play(self, notes):
        """Sound notes: [{"pitch": 60, "at": 0, "length": 1, "velocity": 0.7}]"""
        self.send("play_notes", notes=notes)

    def save(self, name, value):
        """Keep something for the next time the program runs."""
        self.send("save", key=name, value=value)

    def load(self, name, otherwise=None):
        value = self.ask("load", key=name)["value"]
        return otherwise if value is None else value
