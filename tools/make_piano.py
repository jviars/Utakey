#!/usr/bin/env python3
"""Makes the piano that comes with the app out of the small Kawai upright of the
FreePats project, which is in the public domain (CC0).

    python3 tools/make_piano.py UprightPianoKW-small-20190703.sf2

It is at https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html under
"Upright Piano KW", SF2, small size. In the original every recording is as loud
as it can be, whatever its key, so that some keys stand out from those beside
them, a few strings in the bass are out of tune, and a low key held down hums on
for ever. Here each recording is as loud as its place on the keyboard asks for,
those strings are in tune, and what is held dies away. Nothing else is changed.
"""
import pathlib
import struct
import sys

import numpy as np

OUT = pathlib.Path(__file__).resolve().parent.parent / "assets/upright-piano.sf2"
# how loud a recording is at the middle of the keyboard, in dB of full scale
MIDDLE = -17.5
# an upright is a little flat at the bottom and a little sharp at the top, and
# sounds right that way. In cents for each key away from here
CALM, BASS, TREBLE = (60, 84), 0.25, 0.5
# off by less than this it is left as it was
NEAR = 5.0
# how the format numbers what a sound asks for: the time it is held as it was
# recorded, the time it then takes to die away, how much is left, the recording,
# and whether its end is played over and over
HOLD, DECAY, SUSTAIN, SAMPLE, REPEATS = 35, 36, 37, 53, 54
# what plays the sound falls by this many dB in the time it is given to die away
FALL = 80


def chunk(data, name):
    at = data.index(name)
    return at + 8, struct.unpack("<I", data[at + 4 : at + 8])[0]


def cents_off(sound, rate, key):
    """how far from its key it sounds, by the strongest of its lowest tones"""
    pitch = 440 * 2 ** ((key - 69) / 12)
    part = sound[2000 : 2000 + 2 * rate]
    n = 1 << 20
    heard = np.abs(np.fft.rfft(part * np.hanning(len(part)), n))
    tones = np.fft.rfftfreq(n, 1 / rate)
    weight = total = 0.0
    for times in (1, 2, 3, 4) if key < 72 else (1,):
        near = np.where(np.abs(np.log2(tones[1:] / (pitch * times))) < 0.7 / 12)[0] + 1
        at = near[np.argmax(heard[near])]
        total += heard[at] ** 2 * 1200 * np.log2(tones[at] / (pitch * times))
        weight += heard[at] ** 2
    return total / weight


def dies_away(data, begins):
    """The end of a low recording is played over and over while its key is down.
    From where that begins it now gets quieter, as a string does, a low one
    slowly. `begins` has the key of each recording and where in it that is, in
    seconds. High ones aren't repeated, and end by themselves."""
    lists = data.index(b"pdta") - 8
    parts, at = [], lists + 12
    while at < len(data):
        size = struct.unpack("<I", data[at + 4 : at + 8])[0]
        parts.append([bytes(data[at : at + 4]), bytes(data[at + 8 : at + 8 + size])])
        at += 8 + size
    named = {name: part for part in parts for name in [part[0]]}
    asks = [named[b"igen"][1][i : i + 4] for i in range(0, len(named[b"igen"][1]), 4)]
    bags = [struct.unpack("<HH", named[b"ibag"][1][i : i + 4]) for i in range(0, len(named[b"ibag"][1]), 4)]
    new, moved = [], []
    for (first, changes), (last, _) in zip(bags, bags[1:]):
        moved.append((len(new), changes))
        repeats = struct.pack("<HH", REPEATS, 1) in asks[first:last]
        for ask in asks[first:last]:
            what, which = struct.unpack("<HH", ask)
            if what == SAMPLE and repeats:
                key, seconds = begins[which]
                each_second = 3 * 2 ** ((key - 24) / 42)
                for number, value in (
                    (HOLD, 1200 * np.log2(seconds)),
                    (DECAY, 1200 * np.log2(FALL / each_second)),
                    (SUSTAIN, 1000),
                ):
                    new.append(struct.pack("<Hh", number, round(value)))
            new.append(ask)
    moved.append((len(new), bags[-1][1]))
    named[b"igen"][1] = b"".join(new) + asks[-1]
    named[b"ibag"][1] = b"".join(struct.pack("<HH", *bag) for bag in moved)
    body = b"pdta" + b"".join(name + struct.pack("<I", len(part)) + part for name, part in parts)
    data[lists:] = b"LIST" + struct.pack("<I", len(body)) + body
    struct.pack_into("<I", data, 4, len(data) - 8)


def main(source):
    data = bytearray(pathlib.Path(source).read_bytes())
    start, size = chunk(data, b"smpl")
    sounds = np.frombuffer(bytes(data[start : start + size]), dtype="<i2").astype(np.float64)
    heads, length = chunk(data, b"shdr")
    each, begins = [], []
    for at in range(heads, heads + length - 46, 46):
        begin, end, again, _, rate = struct.unpack("<IIIII", data[at + 20 : at + 40])
        begins.append((data[at + 40], (again - begin) / rate))
        sound = sounds[begin:end]
        loud = 20 * np.log10(np.sqrt((sound[: rate // 2] ** 2).mean()) / 32768)
        each.append((at, begin, end, rate, data[at + 40], loud))
    keys = np.array([e[4] for e in each], dtype=float)
    # what is left of the differences when each key is only a little different
    # from the next
    curve = np.poly1d(np.polyfit(keys, [e[5] for e in each], 3))
    for at, begin, end, rate, key, loud in each:
        change = curve(key) - curve(60) + MIDDLE - loud
        louder = sounds[begin:end] * 10 ** (change / 20)
        assert np.abs(louder).max() < 32767, "too loud to be written down"
        off = cents_off(sounds[begin:end] / 32768, rate, key)
        wanted = min(key - CALM[0], 0) * BASS + max(key - CALM[1], 0) * TREBLE
        tune = round(wanted - off) if abs(wanted - off) > NEAR else 0
        sounds[begin:end] = louder
        struct.pack_into("<b", data, at + 41, tune)
        print(f"key {key:3}: {change:+5.1f} dB, {tune:+3} cents")
    data[start : start + size] = np.round(sounds).astype("<i2").tobytes()
    dies_away(data, begins)
    OUT.write_bytes(data)


main(*sys.argv[1:])
