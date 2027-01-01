# Bundled assets and their licenses

Utakey itself is under the GNU Affero General Public License, version 3: see
`LICENSE`. Copyright (C) 2026 jviars.

It ships the following assets, each under a licence of its own. Thank you to
their authors.

## Music — Canon in D

`canon-mids/canon_per_3_violini_e_basso.mid` and the per-part files beside it.

- **Piece:** Canon and Gigue in D major, Johann Pachelbel (public domain)
- **Edition/engraving:** Mutopia Project, piece `Mutopia-2015/09/02-2047`,
  typeset by Alberto Simões, from https://www.mutopiaproject.org
- **License:** Creative Commons Attribution 4.0 International —
  see `licenses/CC-BY-4.0.txt`

The full-score MIDI is used; the three violin voices and the cello voice
each become their own staff in the sheet music view.

## Music — the pieces to start with

`starters/*.musicxml` — made for Utakey; `starters/make.py` writes
them. The tunes are in the public domain (Beethoven, Petzold and a French folk
song), and the arrangements were made for this app, so nobody else's edition
went into them.

## Sound — the piano

`upright-piano.sf2` — Upright Piano KW, the small version of 3 July 2019: a Kawai
upright in a living room, recorded by Gonzalo and Roberto in January 2017 and
published by the FreePats project. Thanks to Inma Martínez de Miguel, whose
home it was recorded in.

- **Source:** https://freepats.zenvoid.org/Piano/acoustic-grand-piano.html
- **License:** Creative Commons CC0 1.0, a dedication to the public domain —
  see `licenses/CC0-1.0.txt`
- **Changed:** `tools/make_piano.py` makes each key as loud as those beside it,
  puts a few strings in tune and lets a low key that is held die away

The metronome isn't recorded. The app makes its clicks itself (`src/audio.rs`).

## Music type — Bravura

`Bravura.otf`, `Bravura.json` — the reference SMuFL music font, version 1.482.

- **Authors:** Steinberg Media Technologies GmbH
- **Source:** https://github.com/steinbergmedia/bravura
- **License:** SIL Open Font License 1.1 — see `licenses/OFL-1.1.txt`

## Interface type

`fonts/inter-v21-latin-*.ttf` — Inter, by Rasmus Andersson,
https://rsms.me/inter — SIL Open Font License 1.1.

`fonts/noto-sans-jp-*.otf` — Noto Sans JP, by the Noto Project authors,
https://github.com/notofonts/noto-cjk — SIL Open Font License 1.1.
The files are the unmodified Japanese subset builds `NotoSansJP-Regular.otf`
and `NotoSansJP-Medium.otf`.

Font files are the Google Fonts latin subsets and Noto Japanese subset builds.
The OFL text is in `licenses/OFL-1.1.txt`; copyright belongs to the respective
authors.

## Wallpapers

`wallpapers/*.jpg` — made for Utakey. `tools/make_wallpapers.py`
computes every one of them; no photograph or other artwork went into them.

## Libraries

The app is written in Rust and has the work of many people in it, all free
software. Each library, whose it is and its licence are in
`licenses/Rust-libraries.txt`, which `tools/make_notices.py` writes.

## The program of MP3 to MIDI

`extensions/mp3-to-midi/mp3-to-midi` is built from `programs/mp3-to-midi`. The
libraries in it are free software, among them RTen by Robert Knight, which runs
the models, and Symphonia by Philip Deljanov, which reads the recordings. Their
licences are in `licenses/MP3-to-MIDI.txt`, `licenses/MPL-2.0.txt` and
`licenses/Rust-libraries.txt`.

The models aren't part of the app. One is downloaded when you first choose it:

- **Transkun** by Yujia Yan, Frank Cwitkowitz and Zhiyao Duan, made ready by Ossia:
  https://huggingface.co/ossia-music/transkun-onnx. MIT License.
- **High-resolution piano transcription** by Qiuqiang Kong, Bochen Li, Xuchen Song,
  Yuan Wan and Yuxuan Wang of ByteDance, turned into the ONNX format by Ossia:
  https://huggingface.co/ossia-music/piano-transcription-onnx. Creative Commons
  Attribution 4.0, see `licenses/CC-BY-4.0.txt`.

Both learned from the MAESTRO recordings, which are for non-commercial use (CC
BY-NC-SA 4.0). What that means for the models is not settled, so ask their
authors before you use them in a business.
