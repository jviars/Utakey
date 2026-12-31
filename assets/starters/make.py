#!/usr/bin/env python3
"""Writes the pieces Home offers to begin with, as MusicXML, beside this file.

The tunes are in the public domain. The arrangements were made for this app,
which was called Subarashi Player then. That name stays in them: a piece is known
by its bytes, so with another it would be offered again to who has it already.

A bar is what the right hand plays, then the left. A note is its key, its length
in sixteenths and, after a slash, the finger: `E4:4/3`. Keys struck together are
joined with `+`, and `r` is a rest.
"""

import os

HERE = os.path.dirname(os.path.abspath(__file__))

ODE = dict(
    file="ode-to-joy", title="Ode to Joy", composer="Ludwig van Beethoven", fifths=0, metre=(4, 4), tempo=100,
    bars=[
        ("mf", "E4:4/3 E4:4 F4:4/4 G4:4/5", "C3:16/5"),
        ("", "G4:4/5 F4:4 E4:4 D4:4/2", "G3:16/1"),
        ("", "C4:4/1 C4:4 D4:4 E4:4", "C3:16/5"),
        ("", "E4:6/3 D4:2 D4:8", "G3:16/1"),
        ("", "E4:4/3 E4:4 F4:4 G4:4", "C3:16/5"),
        ("", "G4:4/5 F4:4 E4:4 D4:4", "G3:16/1"),
        ("", "C4:4/1 C4:4 D4:4 E4:4", "C3:16/5"),
        ("", "D4:6/2 C4:2/1 C4:8", "G3:8/1 C3:8/5"),
        ("p", "D4:4/2 D4:4 E4:4/3 C4:4/1", "G3:16/1"),
        ("", "D4:4/2 E4:2/3 F4:2/4 E4:4/3 C4:4/1", "G3:8/1 C3:8/5"),
        ("", "D4:4/2 E4:2/3 F4:2/4 E4:4/3 D4:4/2", "G3:16/1"),
        # the left hand has the last note of the tune here
        ("", "C4:4/1 D4:4/2 r:8", "E3:4/3 F3:4/2 G3:8/1"),
        ("f", "E4:4/3 E4:4 F4:4 G4:4", "C3:8/5 G3:8/1"),
        ("", "G4:4/5 F4:4 E4:4 D4:4", "G3:8/1 D3:8/4"),
        ("", "C4:4/1 C4:4 D4:4 E4:4", "C3:8/5 G3:8/1"),
        ("", "D4:6/2 C4:2/1 C4:8", "G3:8/1 C3:8/5"),
    ],
)

STAR_A = [
    ("mf", "C4:4/1 C4:4 G4:4/4 G4:4", "C3:8/5 E3:8/3"),
    ("", "A4:4/5 A4:4 G4:8/4", "F3:8/2 E3:8/3"),
    ("", "F4:4/4 F4:4 E4:4/3 E4:4", "D3:8/4 C3:8/5"),
    ("", "D4:4/2 D4:4 C4:8/1", "G3:8/1 C3:8/5"),
]
STAR_B = [
    ("p", "G4:4/5 G4:4 F4:4/4 F4:4", "E3:8/3 D3:8/4"),
    ("", "E4:4/3 E4:4 D4:8/2", "C3:8/5 G3:8/1"),
]
STAR = dict(
    file="twinkle", title="Twinkle, Twinkle, Little Star", composer="French folk song", fifths=0, metre=(4, 4), tempo=96,
    bars=STAR_A + STAR_B + [("", *STAR_B[0][1:]), STAR_B[1]] + STAR_A,
)

MINUET_A = [
    ("mf", "D5:4/5 G4:2/1 A4:2/2 B4:2/3 C5:2/4", "G3+B3+D4:8 A3:4"),
    ("", "D5:4/5 G4:4/1 G4:4", "B3:12"),
    ("", "E5:4/3 C5:2/1 D5:2/2 E5:2/3 F#5:2/4", "C4:12"),
    ("", "G5:4/5 G4:4/1 G4:4", "B3:12"),
    ("", "C5:4/4 D5:2/5 C5:2/4 B4:2/3 A4:2/2", "A3:12"),
    ("", "B4:4/3 C5:2/4 B4:2/3 A4:2/2 G4:2/1", "G3:12"),
]
MINUET = dict(
    file="minuet", title="Minuet in G", composer="Christian Petzold", fifths=1, metre=(3, 4), tempo=108,
    bars=MINUET_A + [
        ("", "F#4:4/2 G4:2/1 A4:2/2 B4:2/3 G4:2/1", "D4:4/1 B3:4/2 G3:4/5"),
        ("", "A4:12/2", "D4:4/1 D3:2/5 C4:2/1 B3:2/2 A3:2/3"),
        ("mp", MINUET_A[0][1], "B3:8 A3:4"),
        ("", MINUET_A[1][1], "G3:4 B3:4 G3:4"),
        ("", MINUET_A[2][1], "C4:12"),
        ("", MINUET_A[3][1], "B3:4 C4:2 B3:2 A3:2 G3:2"),
        ("", MINUET_A[4][1], "A3:8 F#3:4"),
        ("", MINUET_A[5][1], "G3:8 B3:4"),
        ("", "A4:4/4 B4:2/5 A4:2/4 G4:2/3 F#4:2/2", "C4:4/2 D4:4/1 D3:4/5"),
        ("", "G4:12/3", "G3:8/1 G2:4/5"),
    ],
)

ELISE_TURN = ("", "E5:1/5 D#5:1/4 E5:1/5 B4:1/2 D5:1/4 C5:1/3", "r:6")
ELISE_A = ("", "A4:2/1 r:1 C4:1/1 E4:1/2 A4:1/5", "A2:1/5 E3:1/2 A3:1/1 r:3")
ELISE = dict(
    file="fur-elise", title="Für Elise, the beginning", composer="Ludwig van Beethoven", fifths=0, metre=(3, 8), tempo=70, repeat=True,
    bars=[
        ("p", "E5:1/5 D#5:1/4", "r:2"),
        ELISE_TURN,
        ELISE_A,
        ("", "B4:2/1 r:1 E4:1/1 G#4:1/3 B4:1/5", "E2:1/5 E3:1/2 G#3:1/1 r:3"),
        ("", "C5:2/1 r:1 E4:1/1 E5:1/5 D#5:1/4", "A2:1/5 E3:1/2 A3:1/1 r:3"),
        ELISE_TURN,
        ELISE_A,
        ("", "B4:2/1 r:1 E4:1/1 C5:1/4 B4:1/3", "E2:1/5 E3:1/2 G#3:1/1 r:3"),
        # one eighth short: the upbeat makes up for it
        ("", "A4:4/2", "A2:1/5 E3:1/2 A3:1/1 r:1"),
    ],
)

KINDS = {1: "16th", 2: "eighth", 3: "eighth.", 4: "quarter", 6: "quarter.", 8: "half", 12: "half.", 16: "whole"}


def note(token, staff):
    what, _, finger = token.partition("/")
    keys, length = what.split(":")
    length = int(length)
    kind = KINDS[length]
    shape = f"<duration>{length}</duration><voice>{staff}</voice><type>{kind.rstrip('.')}</type>" + ("<dot/>" if kind.endswith(".") else "")
    if keys == "r":
        return f"<note><rest/>{shape}<staff>{staff}</staff></note>", length
    out = []
    for i, key in enumerate(keys.split("+")):
        alter = {"#": "<alter>1</alter>", "b": "<alter>-1</alter>"}.get(key[1:-1], "")
        pitch = f"<pitch><step>{key[0]}</step>{alter}<octave>{key[-1]}</octave></pitch>"
        hint = f"<notations><technical><fingering>{finger}</fingering></technical></notations>" if finger and i == 0 else ""
        out.append(f"<note>{'<chord/>' if i else ''}{pitch}{shape}<staff>{staff}</staff>{hint}</note>")
    return "".join(out), length


def piece(p):
    beats, unit = p["metre"]
    full = beats * 16 // unit
    measures = []
    for i, (loud, right, left) in enumerate(p["bars"]):
        (up, a), (down, b) = ((("".join(n for n, _ in made)), sum(l for _, l in made)) for made in ([note(t, s) for t in hand.split()] for s, hand in ((1, right), (2, left))))
        ends = i in (0, len(p["bars"]) - 1)
        assert a == b and (a == full or ends and p.get("repeat")), (p["title"], i + 1, a, b)
        front = ""
        if i == 0:
            front += f"<attributes><divisions>4</divisions><key><fifths>{p['fifths']}</fifths></key><time><beats>{beats}</beats><beat-type>{unit}</beat-type></time><staves>2</staves><clef number=\"1\"><sign>G</sign><line>2</line></clef><clef number=\"2\"><sign>F</sign><line>4</line></clef></attributes>"
            front += f"<direction placement=\"above\"><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>{p['tempo']}</per-minute></metronome></direction-type><sound tempo=\"{p['tempo']}\"/></direction>"
        if loud:
            front += f"<direction placement=\"below\"><direction-type><dynamics><{loud}/></dynamics></direction-type><staff>1</staff></direction>"
        last = i == len(p["bars"]) - 1
        end = ("<barline location=\"right\"><bar-style>light-heavy</bar-style>" + ("<repeat direction=\"backward\"/>" if p.get("repeat") else "") + "</barline>") if last else ""
        short = p.get("repeat") and i == 0
        number = f'number="{i if p.get("repeat") else i + 1}"' + (' implicit="yes"' if short else "")
        measures.append(f"<measure {number}>{front}{up}<backup><duration>{a}</duration></backup>{down}{end}</measure>\n")
    return f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE score-partwise PUBLIC "-//Recordare//DTD MusicXML 4.0 Partwise//EN" "http://www.musicxml.org/dtds/partwise.dtd">
<score-partwise version="4.0">
<work><work-title>{p['title']}</work-title></work>
<identification><creator type="composer">{p['composer']}</creator><rights>Public domain tune, arranged for Subarashi Player</rights></identification>
<part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list>
<part id="P1">
{''.join(measures)}</part>
</score-partwise>
"""


for p in (ODE, STAR, MINUET, ELISE):
    with open(os.path.join(HERE, p["file"] + ".musicxml"), "w", encoding="utf-8") as f:
        f.write(piece(p))
