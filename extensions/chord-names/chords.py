#!/usr/bin/env python3
"""Chord names: written over the falling notes as the music reaches them."""

import theory
from subarashi import Player, Refused

player = Player()


class Chords:
    def __init__(self):
        self.key = theory.Key(0, False)
        self.chords = []
        self.duration = 0
        self.held = set()
        self.listing = False
        self.chosen = None

    # ---- the music ----

    def read(self):
        """look at the piece that is open now"""
        self.chords, self.chosen = [], None
        try:
            score = player.score()
        except Refused:
            return
        self.duration = score["duration"]
        self.key = theory.find_key(score["notes"], score["key_signature"])
        self.chords = theory.chords_of(score, self.key)
        self.write()
        if self.listing:
            self.show_list()

    def words(self, root, kind):
        short, whole = theory.name(root, kind, self.key.names)
        beneath = [whole] if player.settings["full"] else []
        if player.settings["numerals"]:
            beneath.append(self.key.numeral(root, kind))
        return short, "  ·  ".join(beneath)

    def write(self):
        marks = []
        if player.settings["show"] != "What I play":
            for at, root, kind in self.chords:
                text, detail = self.words(root, kind) if root is not None else ("", "")
                marks.append({"at": at, "text": text, "detail": detail, "place": "over"})
            if self.chords:
                marks.append({"at": self.duration, "text": "", "place": "over"})
        player.marks(marks[:4000])

    # ---- your hands ----

    def name_what_is_held(self):
        found = theory.name_held(self.held, self.key.names) if player.settings["show"] != "The music" else None
        player.label(*(found or ("", "")))

    # ---- the list ----

    def show_list(self):
        self.listing = True
        lengths = {}
        ends = [chord[0] for chord in self.chords[1:]] + [self.duration]
        for (at, root, kind), end in zip(self.chords, ends):
            if root is not None:
                lengths[root, kind] = lengths.get((root, kind), 0) + end - at
        often = sorted(lengths, key=lengths.get, reverse=True)[:12]
        if not often:
            player.show_panel("Chords", [{"type": "text", "text": "There are no chords to be found in this piece."}])
            return
        if self.chosen not in often:
            self.chosen = often[0]
        short, whole = theory.name(*self.chosen, self.key.names)
        notes = theory.notes_of(*self.chosen)
        player.show_panel(
            "Chords in this piece",
            [
                {"type": "text", "text": f"In {self.key}, as far as the notes tell. The longest heard come first.", "soft": True},
                {"type": "buttons", "buttons": [
                    {"id": f"{root}/{kind}", "label": theory.name(root, kind, self.key.names)[0], "primary": (root, kind) == self.chosen}
                    for root, kind in often
                ]},
                {"type": "big", "text": short, "detail": f"{whole}, {self.key.numeral(*self.chosen)} in this key"},
                {"type": "keys", "from": 48, "to": 71, "lit": notes, "names": True},
            ],
        )

    def choose(self, which):
        root, kind = which.split("/")
        self.chosen = int(root), int(kind)
        self.show_list()
        player.play([{"pitch": pitch, "at": 0.03 * i, "length": 1.6, "velocity": 0.65} for i, pitch in enumerate(theory.notes_of(*self.chosen))])


chords = Chords()
if player.state()["screen"] == "player":
    chords.read()

for event in player.events():
    kind = event["event"]
    if kind in ("song_loaded", "transposed"):
        chords.held.clear()
        chords.read()
    elif kind == "key_down":
        chords.held.add(event["pitch"])
        chords.name_what_is_held()
    elif kind == "key_up":
        chords.held.discard(event["pitch"])
        chords.name_what_is_held()
    elif kind == "settings_changed":
        chords.write()
        chords.name_what_is_held()
    elif kind == "action":
        chords.show_list()
    elif kind == "panel":
        chords.choose(event["id"])
    elif kind == "panel_closed":
        chords.listing = False
