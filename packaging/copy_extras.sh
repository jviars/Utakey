#!/bin/sh
# What goes with the program on every system: the extensions that come with it,
# without what Python leaves behind or programs built for this computer, and
# the licences: its own and those of what is inside it.
#
#   sh packaging/copy_extras.sh where/extensions where/licences

set -e
here="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$1" "$2"
(cd "$here/extensions" && tar -c -f - --exclude '__pycache__' --exclude '.*' --exclude 'mp3-to-midi/mp3-to-midi' --exclude 'mp3-to-midi/mp3-to-midi.exe' -- *) | tar -x -f - -C "$1"
cp "$here/assets/ATTRIBUTION.md" "$here"/assets/licenses/*.txt "$2"
cp "$here/LICENSE" "$2/LICENSE.txt"
