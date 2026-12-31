#!/bin/sh
# One of each kind of file the app takes, to drop on it: gifts.txt says what
# becomes of them.
#
#   sh packaging/make_gifts.sh where/to/put/them

set -e
cd "$(dirname "$0")/.."
mkdir -p "$1/A folder/with another"
cp assets/starters/ode-to-joy.musicxml "$1/Ode für alle.musicxml"
cp assets/starters/twinkle.musicxml "$1/A folder/with another/"
cp assets/upright-piano.sf2 "$1/Concert Hall.sf2"
cp assets/branding/linux/256.png "$1/evening.png"
python3 - "$1/chords.utaext" extensions/chord-names <<'PACK'
import pathlib, sys, zipfile
folder = pathlib.Path(sys.argv[2])
with zipfile.ZipFile(sys.argv[1], "w", zipfile.ZIP_DEFLATED) as pack:
    for file in sorted(folder.rglob("*")):
        if file.is_file():
            pack.write(file, file.relative_to(folder))
PACK
