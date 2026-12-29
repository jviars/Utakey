#!/usr/bin/env python3
"""Ear training: listen, and say what it was, or play it back."""

import random

from subarashi import Player

INTERVALS = {
    1: "Minor second", 2: "Major second", 3: "Minor third", 4: "Major third", 5: "Perfect fourth", 6: "Tritone",
    7: "Perfect fifth", 8: "Minor sixth", 9: "Major sixth", 10: "Minor seventh", 11: "Major seventh", 12: "Octave",
}
CHORDS = {
    "Major": (0, 4, 7), "Minor": (0, 3, 7), "Diminished": (0, 3, 6), "Augmented": (0, 4, 8), "Suspended": (0, 5, 7),
    "Seventh": (0, 4, 7, 10), "Major seventh": (0, 4, 7, 11), "Minor seventh": (0, 3, 7, 10),
}
# what there is to tell apart
LEVELS = {
    "Intervals": {"Easy": [3, 4, 7, 12], "Medium": [2, 3, 4, 5, 7, 9, 12], "Hard": list(INTERVALS)},
    "Chords": {"Easy": ["Major", "Minor"], "Medium": ["Major", "Minor", "Diminished", "Augmented"], "Hard": list(CHORDS)},
    # how many notes, and how far one may be from the next
    "Melodies": {"Easy": (3, 2), "Medium": (4, 4), "Hard": (6, 7)},
}
SCALE = [0, 2, 4, 5, 7, 9, 11, 12]


def pick(answers, weights):
    """one of them, those that were missed before more often"""
    return random.choices(answers, [weights.get(str(answer), 1.0) for answer in answers])[0]


def weigh(weights, answer, right):
    now = weights.get(str(answer), 1.0)
    weights[str(answer)] = max(0.5, now * 0.8) if right else min(6.0, now * 2.0)


class Question:
    """`notes` is what sounds, `names` what one can answer; a melody has none"""

    def __init__(self, what, level, weights):
        self.what = what
        choice = LEVELS[what][level]
        if what == "Melodies":
            many, leap = choice
            root = random.randint(60, 64)
            steps = [random.choice([0, 2, 4])]
            while len(steps) < many:
                near = [s for s in range(len(SCALE)) if s != steps[-1] and abs(SCALE[s] - SCALE[steps[-1]]) <= leap]
                steps.append(random.choice(near))
            self.notes, self.names, self.answer = [root + SCALE[s] for s in steps], [], None
            return
        answer = pick(choice, weights)
        if what == "Intervals":
            low = random.randint(55, 69 - answer // 2)
            self.notes, self.answer = [low, low + answer], INTERVALS[answer]
            # going down is harder to hear
            if level == "Hard" and random.random() < 0.5:
                self.notes.reverse()
            self.names = [INTERVALS[one] for one in choice]
        else:
            low = random.randint(55, 65)
            self.notes, self.answer = [low + step for step in CHORDS[answer]], answer
            self.names = list(choice)
        self.key = answer

    def sound(self):
        if self.what == "Melodies":
            return [{"pitch": p, "at": 0.55 * i, "length": 0.6, "velocity": 0.7} for i, p in enumerate(self.notes)]
        if self.what == "Intervals":
            apart = [{"pitch": p, "at": 0.65 * i, "length": 0.7, "velocity": 0.7} for i, p in enumerate(self.notes)]
            return apart + [{"pitch": p, "at": 1.5, "length": 1.6, "velocity": 0.6} for p in self.notes]
        return [{"pitch": p, "at": 0, "length": 2.0, "velocity": 0.6} for p in self.notes]

    def keys(self):
        """keys to show it on, with some room around"""
        low, high = min(self.notes), max(self.notes)
        return (low - 3, max(high + 3, low + 14)) if high - low < 14 else (low - 2, high + 2)


class Lesson:
    def __init__(self, player, what, level, weights):
        self.player, self.what, self.level, self.weights = player, what, level, weights
        self.many = int(player.settings["questions"])
        self.asked = self.right = 0
        # what was mistaken for what
        self.missed = []
        self.ask()

    # ---- asking ----

    def ask(self):
        self.asked += 1
        self.question = Question(self.what, self.level, self.weights)
        self.given, self.played, self.slips = None, [], 0
        self.player.send("stop_notes")
        self.player.play(self.question.sound())
        self.show()

    def again(self):
        self.player.send("stop_notes")
        self.player.play(self.question.sound())

    # ---- answering ----

    def say(self, answer):
        if self.given is not None or answer not in self.question.names:
            return
        self.given = answer
        right = answer == self.question.answer
        self.right += right
        if not right:
            self.missed.append((self.question.answer, answer))
        weigh(self.weights, self.question.key, right)
        self.settle(right)

    def key(self, pitch):
        """a key was pressed, which counts where one plays the answer"""
        if self.what != "Melodies" or self.given is not None:
            return
        wanted = self.question.notes[len(self.played)]
        # in any octave: some pianos are small
        if pitch % 12 != wanted % 12:
            self.slips += 1
            self.show(wrong=[pitch])
            return
        self.played.append(wanted)
        if len(self.played) == len(self.question.notes):
            self.given = "played"
            right = self.slips == 0
            self.right += right
            self.settle(right)
        else:
            self.show()

    def settle(self, right):
        self.show()
        if right:
            # one that was missed waits, so that there is time to listen again
            self.player.after(1.3, f"next {self.asked}")

    # ---- what there is to see ----

    def title(self):
        return f"{self.what}, {self.asked} of {self.many}"

    def show(self, wrong=()):
        question, done = self.question, self.given is not None
        low, high = question.keys()
        blocks = []
        if self.what == "Melodies":
            if done:
                told = "Every note right." if not self.slips else f"That's it, with {self.slips} wrong {'key' if self.slips == 1 else 'keys'} on the way."
            else:
                told = f"Play it back. It has {len(question.notes)} notes and begins on the green key."
            lit = question.notes if done else self.played[-1:] or question.notes[:1]
            blocks += [
                {"type": "text", "text": told},
                {"type": "progress", "value": len(self.played) / len(question.notes)},
                {"type": "keys", "from": low, "to": high, "lit": lit, "wrong": list(wrong)},
            ]
        elif done:
            right = self.given == question.answer
            blocks += [
                {"type": "big", "text": question.answer, "detail": "Right." if right else f"You said {self.given.lower()}."},
                {"type": "keys", "from": low, "to": high, "lit": question.notes},
            ]
        else:
            blocks += [
                {"type": "text", "text": "Which interval is this?" if self.what == "Intervals" else "Which chord is this?"},
                {"type": "buttons", "buttons": [{"id": f"say {name}", "label": name} for name in question.names]},
            ]
        last = self.asked == self.many
        buttons = [{"id": "again", "label": "Hear it again"}]
        if done:
            buttons.append({"id": "next", "label": "How it went" if last else "Next", "primary": True})
        blocks += [{"type": "line"}, {"type": "buttons", "buttons": buttons}]
        self.player.show_panel(self.title(), blocks, place="everywhere")

    def result(self):
        """how it went, and what was mixed up"""
        blocks = [{"type": "big", "text": f"{self.right} of {self.many}", "detail": f"{self.what}, {self.level.lower()}"}]
        if self.missed:
            seen = list(dict.fromkeys(self.missed))[:6]
            blocks += [{"type": "heading", "text": "Worth another listen"}]
            blocks += [{"type": "rows", "rows": [[was, f"you said {said.lower()}"] for was, said in seen]}]
        elif self.right == self.many:
            blocks += [{"type": "text", "text": "Not one missed." + ("" if self.level == "Hard" else " Ready for something harder?"), "soft": True}]
        levels = ["Easy", "Medium", "Hard"]
        buttons = [{"id": "repeat", "label": "Once more", "primary": True}]
        if self.right >= self.many * 0.9 and self.level != "Hard":
            buttons.append({"id": f"level {levels[levels.index(self.level) + 1]}", "label": "Harder"})
        elif self.right < self.many * 0.5 and self.level != "Easy":
            buttons.append({"id": f"level {levels[levels.index(self.level) - 1]}", "label": "Easier"})
        self.player.show_panel("How it went", blocks + [{"type": "buttons", "buttons": buttons}], place="everywhere")


class Ears:
    def __init__(self, player):
        self.player = player
        self.lesson = None
        self.weights = player.load("weights", {})
        self.last = player.load("last", {"what": "Intervals", "level": "Easy"})
        self.card()

    def card(self):
        """the small one at the side of Home"""
        if not self.player.settings["home"]:
            self.player.close_panel("card")
            return
        words = f"{self.last['what']}, {self.last['level'].lower()}"
        if "right" in self.last:
            words += f": {self.last['right']} of {self.last['many']}"
        self.player.show_panel("Ear training", [
            {"type": "text", "text": words},
            {"type": "buttons", "buttons": [{"id": "start", "label": "Start"}]},
        ], panel="card", place="side")

    def start(self, what, level):
        self.last = {"what": what, "level": level}
        self.player.save("last", self.last)
        self.player.send("pause")
        self.lesson = Lesson(self.player, what, level, self.weights.setdefault(what, {}))

    def next(self):
        lesson = self.lesson
        if lesson.asked < lesson.many:
            lesson.ask()
            return
        lesson.result()
        self.last.update(right=lesson.right, many=lesson.many)
        self.player.save("last", self.last)
        self.player.save("weights", self.weights)
        self.card()

    def pressed(self, button):
        if button == "start" or button == "repeat":
            self.start(self.last["what"], self.last["level"])
        elif button.startswith("level "):
            self.start(self.last["what"], button[6:])
        elif not self.lesson:
            return
        elif button == "again":
            self.lesson.again()
        elif button == "next":
            self.next()
        elif button.startswith("say "):
            self.lesson.say(button[4:])

    def hear(self, event):
        kind = event["event"]
        if kind == "action":
            self.start(event["choices"]["what"], event["choices"]["level"])
        elif kind == "panel":
            self.pressed(event["id"])
        elif kind == "panel_closed" and event["panel"] == "main":
            self.lesson = None
            self.player.send("stop_notes")
            self.player.save("weights", self.weights)
        elif kind == "key_down" and self.lesson:
            self.lesson.key(event["pitch"])
        elif kind == "timer" and self.lesson and event["name"] == f"next {self.lesson.asked}" and self.lesson.given is not None:
            self.next()
        elif kind == "settings_changed":
            self.card()


if __name__ == "__main__":
    player = Player()
    ears = Ears(player)
    for event in player.events():
        ears.hear(event)
