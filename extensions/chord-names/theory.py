"""Finds out which chords a piece is made of, and what they are called."""

SHARPS = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"]
FLATS = ["C", "D♭", "D", "E♭", "E", "F", "G♭", "G", "A♭", "A", "B♭", "B"]
# where neither is called for, the ones people write most
MIXED = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "G♯", "A", "B♭", "B"]
INTERVALS = ["octave", "minor second", "major second", "minor third", "major third", "perfect fourth", "tritone",
             "perfect fifth", "minor sixth", "major sixth", "minor seventh", "major seventh"]

# what is written after the root, the whole name, the notes above the root,
# and how much more it takes to believe in one than in a plain triad
KINDS = [
    ("", "major", (0, 4, 7), 0.0),
    ("m", "minor", (0, 3, 7), 0.0),
    ("7", "seventh", (0, 4, 7, 10), 0.05),
    ("m7", "minor seventh", (0, 3, 7, 10), 0.07),
    ("maj7", "major seventh", (0, 4, 7, 11), 0.07),
    ("dim", "diminished", (0, 3, 6), 0.08),
    ("dim7", "diminished seventh", (0, 3, 6, 9), 0.1),
    ("m7♭5", "half-diminished", (0, 3, 6, 10), 0.1),
    ("aug", "augmented", (0, 4, 8), 0.12),
    ("sus4", "suspended fourth", (0, 5, 7), 0.12),
    ("sus2", "suspended second", (0, 2, 7), 0.14),
]
CHORDS = [(root, kind) for root in range(12) for kind in range(len(KINDS))]
TONES = [frozenset((root + step) % 12 for step in KINDS[kind][2]) for root, kind in CHORDS]

# how much each note of the scale is heard in a piece in that key (Krumhansl)
MAJOR = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88]
MINOR = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17]


def likeness(a, b):
    a, b = [x - sum(a) / 12 for x in a], [x - sum(b) / 12 for x in b]
    size = (sum(x * x for x in a) * sum(x * x for x in b)) ** 0.5
    return sum(x * y for x, y in zip(a, b)) / size if size else 0.0


class Key:
    def __init__(self, tonic, minor):
        self.tonic, self.minor = tonic, minor
        # how many fifths up from C the scale lies: with more than none it is
        # written with sharps, with fewer with flats
        major = (tonic + 3) % 12 if minor else tonic
        fifths = major * 7 % 12
        self.names = MIXED if fifths < 2 else FLATS if fifths > 6 or (fifths == 6 and minor) else SHARPS

    def __str__(self):
        return f"{self.names[self.tonic]} {'minor' if self.minor else 'major'}"

    def scale(self):
        steps = [0, 2, 3, 5, 7, 8, 10, 11] if self.minor else [0, 2, 4, 5, 7, 9, 11]
        return frozenset((self.tonic + step) % 12 for step in steps)

    def numeral(self, root, kind):
        """where a chord stands in the key: I, ii, V7"""
        steps = [0, 2, 3, 5, 7, 8, 10] if self.minor else [0, 2, 4, 5, 7, 9, 11]
        above = (root - self.tonic) % 12
        sign = ""
        if above not in steps:
            above, sign = (above + 1) % 12, "♭"
            if above not in steps:
                above, sign = (above - 2) % 12, "♯"
        numeral = ["I", "II", "III", "IV", "V", "VI", "VII"][steps.index(above)]
        written, _, tones, _ = KINDS[kind]
        if tones[1] == 3:
            numeral = numeral.lower()
        rest = {"": "", "m": "", "m7": "7", "dim": "°", "dim7": "°7", "m7♭5": "ø7", "aug": "+"}.get(written, written)
        return sign + numeral + rest


def find_key(notes, signature=0):
    heard = [0.0] * 12
    for note in notes:
        heard[note["pitch"] % 12] += min(note["length"], 2.0) * (0.3 + note["velocity"])
    best = None
    for tonic in range(12):
        for minor, profile in ((False, MAJOR), (True, MINOR)):
            score = likeness(heard, [profile[(pitch - tonic) % 12] for pitch in range(12)])
            major = (tonic + 3) % 12 if minor else tonic
            # what is written in the file is a hint; most files say nothing,
            # which looks the same as C major
            if signature and major == signature * 7 % 12:
                score += 0.12
            if best is None or score > best[0]:
                best = (score, Key(tonic, minor))
    return best[1]


def beats(score):
    """when each beat begins, and whether a bar does"""
    top, bottom = score["time_signature"]
    # in 6/8 there are two beats to a bar, not six
    count = top // 3 if bottom >= 8 and top % 3 == 0 else top
    bars = [bar for bar in score["bars"] if bar < score["duration"]]
    ends = bars[1:] + [score["duration"]]
    for i, (begins, ends_at) in enumerate(zip(bars, ends)):
        # the last bar may be cut short by the end of the music
        length = bars[i] - bars[i - 1] if i and i == len(bars) - 1 else ends_at - begins
        for beat in range(count):
            at = begins + length * beat / count
            if at < score["duration"] - 0.01:
                yield at, beat == 0


def heard_between(notes, begins, ends):
    """how much of each of the twelve notes sounds there, and the lowest"""
    heard, lowest = [0.0] * 12, None
    for note in notes:
        if note["at"] >= ends:
            break
        stops = note["at"] + note["length"]
        together = min(stops, ends) - max(note["at"], begins)
        if together <= 0.02 * (ends - begins):
            continue
        # what is struck on the beat says more than what passes by
        weight = together * (1.4 if abs(note["at"] - begins) < 0.06 else 1.0)
        heard[note["pitch"] % 12] += weight
        if together > 0.25 * (ends - begins) and (lowest is None or note["pitch"] < lowest):
            lowest = note["pitch"]
    if lowest is not None:
        heard[lowest % 12] *= 1.3
    whole = sum(heard)
    return [h / whole for h in heard] if whole else heard, lowest


def fit(heard, lowest, chord, scale):
    root, kind = CHORDS[chord]
    inside = sum(heard[tone] for tone in TONES[chord])
    missing = sum(heard[tone] < 0.04 for tone in TONES[chord])
    score = inside - (1 - inside) - 0.16 * missing - KINDS[kind][3]
    if lowest is not None:
        score += 0.16 if lowest % 12 == root else 0.0 if lowest % 12 in TONES[chord] else -0.1
    # between two that fit as well, the one that belongs to the key
    return score + (0.08 if TONES[chord] <= scale else 0.0)


def chords_of(score, key):
    """[(at, root, kind) or (at, None, None) where there is none]"""
    notes = sorted(score["notes"], key=lambda note: note["at"])
    grid = list(beats(score))
    if not notes or not grid:
        return []
    longest = max(note["length"] for note in notes)
    scale = key.scale()
    # the likeliest way through all of them, where changing has its price: it
    # is lower where a bar begins
    paths, back, first = [0.0] * len(CHORDS), [], 0
    for i, (at, on_bar) in enumerate(grid):
        ends = grid[i + 1][0] if i + 1 < len(grid) else score["duration"]
        while first < len(notes) and notes[first]["at"] < at - longest:
            first += 1
        heard, lowest = heard_between(notes[first:], at, ends)
        best = max(range(len(CHORDS)), key=paths.__getitem__)
        change = paths[best] - (0.12 if on_bar else 0.3)
        came = [chord if paths[chord] >= change else best for chord in range(len(CHORDS))]
        # one note alone is no chord, whatever it might be part of
        silent = sum(part > 0.05 for part in heard) < 2
        paths = [max(paths[chord], change) + (0.0 if silent else fit(heard, lowest, chord, scale)) for chord in range(len(CHORDS))]
        back.append((came, silent))
    chord = max(range(len(CHORDS)), key=paths.__getitem__)
    way = []
    for came, silent in reversed(back):
        way.append(None if silent else chord)
        chord = came[chord]
    way.reverse()
    out, last, quiet = [], None, 0
    for (at, _), chord in zip(grid, way):
        # a short breath doesn't end a chord
        quiet = quiet + 1 if chord is None else 0
        if chord is None and (quiet < 3 or last is None):
            continue
        if chord != last:
            out.append((at, *CHORDS[chord]) if chord is not None else (at, None, None))
            last = chord
    return out


def name(root, kind, names):
    return names[root] + KINDS[kind][0], f"{names[root]} {KINDS[kind][1]}"


def name_held(pitches, names):
    """what somebody is holding down: a chord, or how far two notes are apart"""
    pitches = sorted(set(pitches))
    if len(pitches) < 2:
        return None
    lowest, classes = pitches[0] % 12, frozenset(p % 12 for p in pitches)
    if len(classes) == 2 and len(pitches) == 2:
        apart = pitches[1] - pitches[0]
        interval = INTERVALS[apart % 12] + (" and an octave" if 12 < apart < 24 else "")
        return f"{names[pitches[0] % 12]} {names[pitches[1] % 12]}", interval[0].upper() + interval[1:]
    found = [chord for chord in range(len(CHORDS)) if TONES[chord] == classes]
    if not found:
        # one note short of a seventh, or one too many
        found = [c for c in range(len(CHORDS)) if len(classes) >= 3 and len(TONES[c]) == 4 and classes < TONES[c] and CHORDS[c][0] in classes]
    if not found:
        return None
    # C6 and Am7 are the same notes: the lowest one decides
    chord = min(found, key=lambda c: (CHORDS[c][0] != lowest, KINDS[CHORDS[c][1]][3]))
    root, kind = CHORDS[chord]
    short, whole = name(root, kind, names)
    if lowest != root:
        short, whole = f"{short}/{names[lowest]}", f"{whole} over {names[lowest]}"
    return short, whole


def notes_of(root, kind):
    """the chord as one would hold it, from the C below middle C up"""
    low = 48 + root if root < 8 else 36 + root
    return [low + 12 * (low < 48) + step for step in KINDS[kind][2]]
