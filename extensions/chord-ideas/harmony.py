"""Which chords go well after another, or in its place, and why.

A chord is (root, kind, bass): the root as one of the twelve notes, the kind as
it is written after it, and the bass as a note or None. A key is (tonic, minor).
"""

SHARPS = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"]
FLATS = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"]
# where neither is called for, the ones people write most
MIXED = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "G♯", "A", "B♭", "B"]
LETTERS = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}

TONES = {
    "": (0, 4, 7), "m": (0, 3, 7), "7": (0, 4, 7, 10), "m7": (0, 3, 7, 10), "maj7": (0, 4, 7, 11), "dim": (0, 3, 6),
    "dim7": (0, 3, 6, 9), "m7♭5": (0, 3, 6, 10), "aug": (0, 4, 8), "sus4": (0, 5, 7), "sus2": (0, 2, 7), "6": (0, 4, 7, 9),
    "m6": (0, 3, 7, 9), "9": (0, 4, 7, 10, 14), "m9": (0, 3, 7, 10, 14), "maj9": (0, 4, 7, 11, 14), "7sus4": (0, 5, 7, 10),
}

STEPS = {False: (0, 2, 4, 5, 7, 9, 11), True: (0, 2, 3, 5, 7, 8, 10)}
# the chords of the scale, by how far they are above the tonic
SCALE = {
    False: {0: "", 2: "m", 4: "m", 5: "", 7: "", 9: "m", 11: "dim"},
    True: {0: "m", 2: "dim", 3: "", 5: "m", 7: "", 8: "", 10: ""},
}
# where music mostly goes from each of them, the likeliest first
NEXT = {
    False: {0: (5, 7, 9, 2, 4), 2: (7, 5, 9, 0), 4: (9, 5, 2, 7), 5: (7, 0, 2, 9), 7: (0, 9, 5, 4), 9: (5, 2, 7, 4, 0), 11: (0, 4, 9)},
    True: {0: (8, 5, 10, 7, 3), 2: (7, 5, 0), 3: (8, 10, 5, 0), 5: (7, 0, 10, 8), 7: (0, 8, 5), 8: (10, 3, 5, 7), 10: (3, 0, 8, 5)},
}
# what each of them does; a number stands for the chord on that step
SENSE = {
    False: {0: "Comes home", 2: "Leads on to {7}", 4: "Soft, in between", 5: "Opens up", 7: "Pulls back to {0}", 9: "Home, but sad", 11: "Restless, wants {0}"},
    True: {0: "Comes home", 2: "Restless, wants {7}", 3: "Home, but bright", 5: "Goes deeper", 7: "Pulls back to {0}", 8: "Wide and hopeful", 10: "Leads on to {3}"},
}
# from outside the scale, or with a note more
COLOUR = {
    False: [(5, "m", "Borrowed from {key}"), (10, "", "Borrowed, as rock does"), (0, "maj7", "Home, but softer"), (2, "m7", "Warmer than {2}"), (5, "maj7", "Warmer than {5}"), (7, "sus4", "Holds back before {7}")],
    True: [(7, "m", "Milder than {7}"), (5, "", "Brighter than {5}"), (0, "m7", "Home, but softer"), (8, "maj7", "Warmer than {8}"), (5, "m7", "Warmer than {5}"), (7, "7", "Pulls harder than {7}")],
}
SURPRISE = {
    False: [(8, "", "Suddenly dark and wide"), (3, "", "Light from far away"), (1, "7", "Slides down to {0}"), (4, "", "Bright, and then {9}"), (1, "maj7", "A half step above home")],
    True: [(1, "", "A half step above home"), (0, "", "Ends in the light"), (6, "dim7", "Slips up into {7}"), (4, "m", "Cold and far away"), (9, "m7♭5", "Slips down to {8}")],
}


def read(name):
    """ "F♯m7/E" as a chord, or None """
    if not name or name[0] not in LETTERS:
        return None

    def note(text):
        bend = {"♯": 1, "#": 1, "♭": -1, "b": -1}.get(text[1:2], 0)
        return (LETTERS[text[0]] + bend) % 12, text[2:] if bend else text[1:]

    upper, _, bass = name.partition("/")
    root, kind = note(upper)
    return (root, kind, note(bass)[0] if bass[:1] in LETTERS else None) if kind in TONES else None


def read_key(name):
    note, _, sort = name.partition(" ")
    return read(note)[0], sort == "minor"


def names_for(root, key):
    """what notes are called: as in the key, or the way that step is bent"""
    tonic, minor = key
    above = (root - tonic) % 12
    if above in STEPS[minor]:
        fifths = ((tonic + 3) % 12 if minor else tonic) * 7 % 12
        return MIXED if fifths < 2 else FLATS if fifths > 6 or (fifths == 6 and minor) else SHARPS
    return SHARPS if above == 6 or minor and above in (4, 9, 11) else FLATS


def name(chord, key):
    root, kind, bass = chord
    names = names_for(root, key)
    return names[root] + kind + (f"/{names[bass]}" if bass is not None else "")


def key_name(key):
    return f"{names_for(key[0], key)[key[0]]} {'minor' if key[1] else 'major'}"


def pitches(chord, near=None):
    """how to play it: the bass, and the rest close to what sounded before"""
    root, kind, bass = chord
    low = 36 + ((root if bass is None else bass) - 36) % 12
    upper = {(root + step) % 12 for step in TONES[kind]}
    middle = sum(near[1:]) / len(near[1:]) if near else 63
    best = None
    for lowest in range(53, 66):
        if lowest % 12 in upper:
            notes = sorted(lowest + (note - lowest) % 12 for note in upper)
            off = abs(sum(notes) / len(notes) - middle)
            if best is None or off < best[0]:
                best = (off, notes)
    return [low] + best[1]


class Ideas:
    """collects them, each only once, and says what the numbers mean"""

    def __init__(self, key, apart_from):
        self.key, self.seen, self.groups = key, {apart_from}, []

    def step(self, above, kind=None):
        tonic, minor = self.key
        return (tonic + above) % 12, SCALE[minor].get(above, "") if kind is None else kind, None

    def words(self, text):
        for above in range(12):
            text = text.replace(f"{{{above}}}", name(self.step(above), self.key))
        return text.replace("{key}", key_name((self.key[0], not self.key[1])))

    def group(self, title, ideas, most):
        new = []
        for chord, why in ideas:
            if chord not in self.seen and len(new) < most:
                self.seen.add(chord)
                new.append((chord, self.words(why)))
        if new:
            self.groups.append((title, new))


def to_begin(key):
    ideas = Ideas(key, None)
    steps = (0, 8, 5, 3) if key[1] else (0, 9, 5, 2)
    ideas.group("To begin with", [(ideas.step(above), SENSE[key[1]][above].replace("Comes home", "At home from the start")) for above in steps], 4)
    return ideas.groups


def what_next(chord, key):
    """[(title, [(chord, why)])]"""
    tonic, minor = key
    ideas = Ideas(key, chord)
    sense, here = SENSE[minor], (chord[0] - tonic) % 12
    likely = NEXT[minor].get(here)
    if likely is None:
        # from outside the key: a fifth down, a half step down, and home
        falls = [above for above in ((here + 5) % 12, (here + 11) % 12) if above in SCALE[minor]]
        likely = falls + [above for above in (0, 7, 5) if above not in falls]
    if chord[1] in ("7", "9", "7sus4") and (here + 5) % 12 in SCALE[minor]:
        # a seventh chord wants to fall a fifth
        falls = (here + 5) % 12
        likely = (falls,) + tuple(above for above in likely if above != falls)
    ideas.group("Likely", [(ideas.step(above), sense[above]) for above in likely], 5)
    # the fifth of where it could go leads there
    leads = [(ideas.step((above + 7) % 12, "7"), f"Leads to {{{above}}}") for above in likely[:4] if above != 0 and SCALE[minor][above] != "dim"]
    borrowed = [(ideas.step(above, kind), why) for above, kind, why in COLOUR[minor]]
    ideas.group("With more colour", leads[:2] + borrowed, 5)
    ideas.group("A surprise", [(ideas.step(above, kind), why) for above, kind, why in SURPRISE[minor]], 4)
    return ideas.groups


def instead(chord, key):
    """what else could stand there"""
    tonic, minor = key
    root, kind, bass = chord
    ideas = Ideas(key, chord)
    here = (root - tonic) % 12
    tones = {(root + step) % 12 for step in TONES[kind]}
    small = 3 in TONES[kind]
    plain = "m" if small else ""
    pulls = here == 7 or kind in ("7", "9")
    if small:
        richer = [("m7", "One note more, softer"), ("m9", "Softer still"), ("m6", "Darker, like old films"), ("sus2", "Neither sad nor happy")]
    elif pulls:
        richer = [("7", "Pulls harder"), ("9", "Pulls, but softly"), ("7sus4", "Holds back"), ("sus4", "Holds back, plainly")]
    else:
        richer = [("maj7", "One note more, softer"), ("7", "One note more, restless"), ("maj9", "Softer still"), ("6", "Warm, a little old"), ("sus2", "Open, undecided"), ("sus4", "Holds back")]
    # what stays in the scale, if the chord itself does
    scale = {(tonic + step) % 12 for step in STEPS[minor] + ((11,) if minor and pulls else ())}
    if (root % 12) in scale and tones <= scale:
        richer = [(other, why) for other, why in richer if {(root + step) % 12 for step in TONES[other]} <= scale]
    if kind not in ("", "m"):
        richer.insert(0, (plain, "Plain again"))
    ideas.group("The same, richer", [((root, other, None), why) for other, why in richer], 4)
    third, fifth = (root + (3 if small else 4)) % 12, (root + 7) % 12
    turned = [((root, kind, note), why) for note, why in ((third, "Lighter, wants to move on"), (fifth, "Floats")) if note in tones]
    if bass is not None:
        turned.insert(0, ((root, kind, None), "Stands firm"))
    ideas.group("With another bass", turned, 2)
    relatives = []
    for above, other in SCALE[minor].items():
        shared = len(tones & {(tonic + above + step) % 12 for step in TONES[other]})
        if above != here and shared >= 2:
            relatives.append((-shared, ideas.step(above), "Shares two notes with it" if shared == 2 else "Shares three notes with it"))
    ideas.group("Its relatives", [(other, why) for _, other, why in sorted(relatives, key=lambda r: r[0])], 3)
    further = [((root, "" if small else "m", None), "The other mood")]
    if pulls:
        further.insert(0, (((root + 6) % 12, "7", None), "Leads to the same place"))
    ideas.group("Further away", further + [(ideas.step(above, other), why) for above, other, why in SURPRISE[minor][:2]], 3)
    return ideas.groups
