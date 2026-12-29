#!/bin/sh
# What goes with the program on every system: the extensions that come with it,
# without what Python leaves behind, and the licences of what is inside it.
#
#   sh packaging/copy_extras.sh where/extensions where/licences

set -e
here="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$1" "$2"
(cd "$here/extensions" && tar -c -f - --exclude '__pycache__' --exclude '.*' -- *) | tar -x -f - -C "$1"
cp "$here/assets/ATTRIBUTION.md" "$here"/assets/licenses/*.txt "$2"
