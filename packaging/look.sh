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
	env UTAKEY_SHOT="$out/$name.png" "$@" "$program"
	[ -s "$out/$name.png" ] || { echo "no picture of $name" >&2; exit 1; }
}

look home UTAKEY_SECONDS=2
look player UTAKEY_OPEN=bundled.canon UTAKEY_SECONDS=3
look settings UTAKEY_PANE=look UTAKEY_SECONDS=2
# an extension that comes with it, switched on: the names of chords, sharps and all
cat > "$(find "$home" -type d -name Utakey | head -n 1)/settings.json" <<'SETTINGS'
{
  "theme_id": "builtin.dark",
  "extensions_on": ["chord-names"],
  "agreed": { "chord-names": ["events.subscribe", "events.keys", "score.read", "music.mark", "panel.show", "sound.play"] }
}
SETTINGS
look extension UTAKEY_OPEN=bundled.canon UTAKEY_SECONDS=6
look extensions UTAKEY_PANE=extensions UTAKEY_SECONDS=4
