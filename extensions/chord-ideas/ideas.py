#!/usr/bin/env python3
"""Chord ideas: beside a song in the Studio, what could come next, and what
else could stand in the place of a chord."""

import harmony
from subarashi import Player, Refused

player = Player()
WAYS = ["To come next", "In its place"]


class Panel:
    def __init__(self):
        self.way = WAYS[0]
        self.key = (0, False)
        # the chord it is all about, and where an idea would go
        self.before = None
        self.at = self.until = 0
        self.groups = []
        self.last = None

    # ---- the song ----

    def look(self):
        song = player.song(notes=False)
        if not song["song"]:
            return
        chords = [(c, harmony.read(c["chord"])) for c in song["chords"]]
        chords = [(c, chord) for c, chord in chords if chord]
        picked = song["picked"]
        if picked["what"] == "nothing":
            here = chords[-1:]
        else:
            here = [(c, chord) for c, chord in chords if c["at"] <= picked["from"] + 0.001][-1:]
        self.key = harmony.read_key(here[0][0]["key"] if here else song["key"])
        self.before = here[0][1] if here else None
        if not here:
            self.at, self.until = self.a_bar(song, picked.get("from", 0))
        elif self.way == WAYS[1]:
            self.at, self.until = here[0][0]["at"], here[0][0]["until"]
        else:
            self.at, self.until = self.a_bar(song, here[0][0]["until"])
            # a chord that is there already is replaced as it stands
            self.until = next((c["until"] for c, _ in chords if abs(c["at"] - self.at) < 0.001), self.until)
        self.show(song)

    def a_bar(self, song, at):
        """from there to the end of its bar, which may be the one after the last"""
        if at >= song["length"] - 0.001:
            metre = song["metres"][-1]
            return song["length"], song["length"] + metre["beats"] * 4 / metre["unit"]
        return at, next((bar for bar in song["bars"] if bar > at + 0.001), song["length"])

    # ---- the panel ----

    def show(self, song):
        if self.before is None:
            self.groups = harmony.to_begin(self.key)
            about = f"There is no chord yet. These begin a song in {harmony.key_name(self.key)}."
        else:
            now = harmony.name(self.before, self.key)
            find = harmony.instead if self.way == WAYS[1] else harmony.what_next
            self.groups = find(self.before, self.key)
            bar = len([b for b in song["bars"] if b <= self.at + 0.001]) + (self.at >= song["length"] - 0.001)
            where = f"for {now} in bar {bar}" if self.way == WAYS[1] else f"after {now}, for bar {bar}"
            about = f"In {harmony.key_name(self.key)}, {where}. Click one to put it there."
            if not song["note_count"]:
                about += " A pattern from the tab beside this one plays them."
        blocks = [{"type": "field", "id": "way", "label": "Suggest chords", "options": WAYS, "value": self.way}, {"type": "text", "text": about, "soft": True}]
        for g, (title, ideas) in enumerate(self.groups):
            items = [{"id": f"{g}/{i}", "label": harmony.name(chord, self.key), "detail": why, "play": True} for i, (chord, why) in enumerate(ideas)]
            blocks += [{"type": "heading", "text": title}, {"type": "list", "items": items}]
        if blocks != self.last:
            self.last = blocks
            player.show_panel("Chord ideas", blocks, place="studio")

    def hear(self, chord):
        """after the one before it, or alone if it is to replace that"""
        notes, at, near = [], 0, None
        if self.before and self.way == WAYS[0]:
            near = harmony.pitches(self.before)
            notes = [{"pitch": pitch, "at": 0, "length": 0.95, "velocity": 0.5} for pitch in near]
            at = 1
        notes += [{"pitch": pitch, "at": at + 0.015 * i, "length": 1.8, "velocity": 0.58} for i, pitch in enumerate(harmony.pitches(chord, near))]
        player.send("stop_notes")
        player.play(notes)

    def press(self, event):
        if event["id"] == "way":
            self.way = event["value"]
            self.look()
            return
        group, i = map(int, event["id"].split("/"))
        chord = self.groups[group][1][i][0]
        self.hear(chord)
        if event.get("value") == "play":
            return
        name = harmony.name(chord, self.key)
        try:
            player.edit_song(f"Chord {name}", chords=[{"at": self.at, "until": self.until, "chord": name}])
            # from here it goes on to the one after it
            player.ask("pick", chord=self.at)
        except Refused as why:
            player.say(str(why).capitalize())


panel = Panel()
panel.look()
for event in player.events():
    if event["event"] in ("studio_opened", "studio_changed", "studio_picked"):
        panel.look()
    elif event["event"] == "panel":
        panel.press(event)
    elif event["event"] == "shutdown":
        break
