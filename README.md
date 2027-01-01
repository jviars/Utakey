<div align="center">

<img src="assets/branding/linux/256.png" width="112" alt="">

# Utakey

**Learn the piano with falling notes and real sheet music.**<br>
It listens while you play, waits for the right notes and shows you what to practise next.

[Website](https://utakey.com) · [Download](#download) · [What it does](docs/features.md) · [Extensions](examples/README.md) · [Contribute](CONTRIBUTING.md)

<img src="docs/pictures/motion.webp" alt="Notes falling towards the keys in front of misty hills, with the sheet music following along above">

</div>

Utakey is a free piano app for **Mac, Windows and Debian**. Drop in a MIDI or
MusicXML file and play. There is no account and there are no ads, and it works
without a connection. No piano beside the computer? The typing keys and the mouse
play too.

## It listens to you

Connect a MIDI keyboard and the music waits until you play the right notes. When
you know them, have your timing scored, then play the whole piece as a recital.
Bars you often get wrong are marked. Click one and it goes round, slowly at first,
until it sits.

<img src="docs/pictures/practice.webp" alt="Practising Für Elise: every note so far was right, eight in a row">

<table>
<tr>
<td width="50%"><img src="docs/pictures/results.webp" alt="A results card with the grade S, 43 notes right and none missed"></td>
<td width="50%"><img src="docs/pictures/fingers.webp" alt="Falling notes with the finger to use written on each"></td>
</tr>
<tr>
<td><b>A grade after every pass</b>, and a history for each piece.</td>
<td><b>Fingering on the notes</b>: what the file says, or a suggestion for your hand.</td>
</tr>
<tr>
<td><img src="docs/pictures/scales.webp" alt="Choosing a scale: which one, its key, hands and octaves"></td>
<td><img src="docs/pictures/chords.webp" alt="The name of the chord, G major seventh, over the falling notes"></td>
</tr>
<tr>
<td><b>Scales, arpeggios and five-finger patterns</b> in every key.</td>
<td><b>Chord names</b> as they go by, with an extension that comes with it.</td>
</tr>
</table>

## Real sheet music

The score is engraved like a printed one, follows the music and turns its page a
bar early. Click anywhere in it to jump there, or drag over bars to loop them.

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/player-dark.webp">
<img src="docs/pictures/player.webp" alt="The Canon in D: four staves of sheet music above, falling notes and a full keyboard below">
</picture>

## It remembers where you were

Every piece opens at the bar you stopped at. Home shows how far you have got in
each, how hard they are and how much you practised this week.

<picture>
<source media="(prefers-color-scheme: dark)" srcset="docs/pictures/home-dark.webp">
<img src="docs/pictures/home.webp" alt="Home: the Canon in D at bar 23, five pieces with their progress, and a week of practice">
</picture>

## It plays like a person

Many files are written out by a computer: every note as loud as the last, and no
pedal anywhere. **Cover mode** plays them as a pianist would. The tune
stands out, phrases rise and fall and take their time to end, and the pedal
changes with the harmony. What somebody has played already stays as it is, and
while you practise every note comes exactly on time. How much of each you hear is
up to you, or turn it off.

## A piano, and a studio

<table>
<tr>
<td width="50%"><img src="docs/pictures/piano.webp" alt="The Piano: D major seventh held down, with volume, tone, reverb and pedals below"></td>
<td width="50%"><img src="docs/pictures/studio.webp" alt="The Studio: a piano roll with a line of chords above it"></td>
</tr>
<tr>
<td><b>Piano</b> is an instrument to sit down at. Choose its sound, its room and its touch, and keep what you just played.</td>
<td><b>Studio</b> is for songs of your own. Record or draw notes, write chords, and save it as MIDI or as sound.</td>
</tr>
</table>

## Yours to look at

Light or dark, one of eight wallpapers or your own picture, with colours for each
hand to suit it. Ripples, petals, rain or snow, if you like.

<img src="docs/pictures/wallpapers.webp" alt="Six wallpapers: dunes, misty hills, moss, pines in the snow, marbled ink and an afternoon with petals">

<img src="docs/pictures/look.webp" alt="Settings over the player: a small picture of it follows the music above the themes and the looks of the notes">

## Made to be added to

Seven extensions come with it, off until you turn them on. Among them are ear
training, a daily goal, video export, and one that turns a recording of a piano
into a piece to practise. Another lets an AI agent teach you, or write music with
you. Yours can be a few lines of Python: press **New**, then **New extension**, and
you have one that works. [The guide](examples/README.md) has the rest.

<img src="docs/pictures/extensions.webp" alt="The Extensions page, with the seven that come with the app">

## Download

Get it from the [latest release](https://github.com/jviars/Utakey/releases/latest).

| | You need | Then |
| --- | --- | --- |
| **Mac** | Apple silicon, macOS 11 or later | Unzip it and drag the app into Applications |
| **Windows** | 64-bit, Windows 10 or later | Unzip it anywhere and open `Utakey.exe` |
| **Debian** | 64-bit PC, Debian 12 or later | `sudo apt install ./utakey_*.deb`, in the folder it is in |

It isn't signed with a paid certificate, so the first time your computer will ask.
On a Mac, allow it under System Settings → Privacy & Security → **Open Anyway**. On
Windows, choose **More info**, then **Run anyway**.

Or build it yourself, with [Rust](https://rustup.rs):

```
git clone https://github.com/jviars/Utakey.git
cd Utakey
cargo run --release
```

[Building it](docs/building.md) has what Debian needs first, and how the packages are made.

## Taking part

Ideas, bug reports and changes are welcome: [how to help](CONTRIBUTING.md). The app
is in English and Japanese; Spanish and Mandarin are [planned](docs/languages.md),
and every translation needs people who speak it and play the piano.

## Licence

Copyright (C) 2026 jviars. Utakey is free software under the
[GNU Affero General Public License, version 3](LICENSE). You may use it, change it,
pass it on and sell it. Whoever gets it from you, changed or not, has to get the
source too, under the same licence, and so do those who use a changed version of it
over a network. It comes without any warranty.

The piano, the Canon in D, the fonts and the libraries were made by others and keep
their own licences. [Thank you to all of them](assets/ATTRIBUTION.md).
