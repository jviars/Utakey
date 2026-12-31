#!/bin/sh
# Pack an extension's folder into one .utaext file, for passing on.
#
#   sh packaging/make_utaext.sh extensions/video-export [where/to/put/it]
#
# Leaves video-export.utaext in packaging/dist/ unless told otherwise.

set -e
here="$(cd "$(dirname "$0")" && pwd)"
[ -f "$1/extension.toml" ] || { echo "There is no extension.toml in $1" >&2; exit 1; }
out="${2:-$here/dist}"
mkdir -p "$out"
out="$(cd "$out" && pwd)/$(basename "$1").utaext"
rm -f "$out"
# no links, nothing hidden, none of the Mac's own notes
(cd "$1" && zip -q -r -X -9 "$out" . -x '.*' '*/.*' '*__pycache__*' '*.pyc')
echo "packed $out"
