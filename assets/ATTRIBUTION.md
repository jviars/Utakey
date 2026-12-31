# Bundled assets and their licenses

Subarashi Player ships the following assets. Thank you to their authors.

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

`starters/*.musicxml` — made for Subarashi Player; `starters/make.py` writes
them. The tunes are in the public domain (Beethoven, Petzold and a French folk
song), and the arrangements were made for this app, so nobody else's edition
went into them.

## Sound — TimGM6mb.sf2

`TimGM6mb.sf2` — the TimGM6mb soundfont by Tim Brechbill, based on the
original by David Bolton.

- **Source:** https://musical-artifacts.com/artifacts/713 (mirrored widely)
- **License:** GNU General Public License v2 — see `licenses/GPL-2.0.txt`

Because the soundfont is GPL-licensed and is bundled into the application
binary, binary distributions of Subarashi Player that include it are covered
by the GPL v2 as a whole.

## Music type — Bravura

`Bravura.otf`, `Bravura.json` — the reference SMuFL music font, version 1.482.

- **Authors:** Steinberg Media Technologies GmbH
- **Source:** https://github.com/steinbergmedia/bravura
- **License:** SIL Open Font License 1.1 — see `licenses/OFL-1.1.txt`

## Interface type

`fonts/inter-v21-latin-*.ttf` — Inter, by Rasmus Andersson,
https://rsms.me/inter — SIL Open Font License 1.1.

Font files are the Google Fonts latin subsets. The OFL text is in
`licenses/OFL-1.1.txt`; copyright belongs to the respective authors.

## Wallpapers

`wallpapers/*.jpg` — made for Subarashi Player. `tools/make_wallpapers.py`
computes every one of them; no photograph or other artwork went into them.

## The program of MP3 to MIDI

`extensions/mp3-to-midi/mp3-to-midi` is built from `programs/mp3-to-midi`. The
libraries in it are free software, among them RTen by Robert Knight, which runs
the models, and Symphonia by Philip Deljanov, which reads the recordings. Their
licences are in `licenses/MP3-to-MIDI.txt` and `licenses/MPL-2.0.txt`.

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
