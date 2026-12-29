#!/bin/bash
# Open a finished build, with nothing of yours, and take pictures of it: to see
# on a system you don't have that it runs at all.
#
#   bash packaging/look.sh path/to/the/program where/to/put/pictures

set -e
program="$1"
mkdir -p "$2"
out="$(cd "$2" && pwd)"
home="$(mktemp -d)"
trap 'rm -rf "$home"' EXIT
export HOME="$home" XDG_CONFIG_HOME="$home" APPDATA="$home"
if command -v cygpath > /dev/null; then
	APPDATA="$(cygpath -w "$home")"
	out="$(cygpath -m "$out")"
fi

look() {
	name="$1"
	shift
	echo "--- $name"
	env SUBARASHI_SHOT="$out/$name.png" "$@" "$program"
	[ -s "$out/$name.png" ] || { echo "no picture of $name" >&2; exit 1; }
}

look home SUBARASHI_SECONDS=2
look player SUBARASHI_OPEN=bundled.canon SUBARASHI_SECONDS=3
look settings SUBARASHI_PANE=look SUBARASHI_SECONDS=2
# an extension that comes with it, switched on: the names of chords, sharps and all
cat > "$(find "$home" -type d -name SubarashiPlayer | head -n 1)/settings.json" <<'SETTINGS'
{
  "theme_id": "builtin.dark",
  "extensions_on": ["chord-names"],
  "agreed": { "chord-names": ["events.subscribe", "events.keys", "score.read", "music.mark", "panel.show", "sound.play"] }
}
SETTINGS
look extension SUBARASHI_OPEN=bundled.canon SUBARASHI_SECONDS=6
look extensions SUBARASHI_PANE=extensions SUBARASHI_SECONDS=4
