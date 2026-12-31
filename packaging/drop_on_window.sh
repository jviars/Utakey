#!/bin/bash
# Drop one file of each kind on a finished build on a Linux desktop, with the
# mouse, and see whether each of them arrives.
#
#   bash packaging/drop_on_window.sh path/to/the/program folder-of-gifts folder-for-pictures 3-or-4 a-desktop and its options
#
# 3 and 4 are the versions of GTK that file managers are made with. Needs a
# screen of 1600 by 1000, xdotool, x11-utils, imagemagick and python3-gi.

here="$(cd "$(dirname "$0")" && pwd)"
program="$1"
gifts="$2"
pictures="$3"
version="$4"
shift 4
desk="$1"
home="$(mktemp -d)"
export HOME="$home" XDG_CONFIG_HOME="$home" XDG_RUNTIME_DIR="$home" XDG_SESSION_TYPE=x11 GDK_BACKEND=x11 GSK_RENDERER=cairo LC_ALL=C.UTF-8
chmod 700 "$home"
mkdir -p "$pictures" "$home/Utakey"
echo '{ "window": [1100, 700] }' > "$home/Utakey/settings.json"
wrong=0

"$@" > "$home/desktop.txt" 2>&1 &
desktop=$!
sleep 4
"$program" > "$home/app.txt" 2>&1 &
app=$!
trap 'kill $app $desktop 2> /dev/null; sleep 1; rm -rf "$home"' EXIT
window=
for _ in $(seq 60); do
	window="$(xprop -root _NET_CLIENT_LIST 2> /dev/null | grep -o '0x[0-9a-f]*' | tail -n 1)"
	[ -n "$window" ] && xprop -id "$window" _MOTIF_WM_HINTS 2> /dev/null | grep -q '0x2, 0x0, 0x0' && break
	sleep 0.5
done
sleep 3
[ -n "$window" ] || { echo "::error::no window"; cat "$home/desktop.txt" "$home/app.txt"; exit 1; }
xdotool windowmove "$window" 300 200
sleep 1
eval "$(xdotool getwindowgeometry --shell "$window" | grep -E '^(X|Y|WIDTH|HEIGHT)=')"
echo "a window of $WIDTH by $HEIGHT at $X, $Y"
to_x=$((X + WIDTH / 2))
to_y=$((Y + HEIGHT / 2))

# is there what a gift becomes?
holds() { [ -e "$1" ] && { [ -z "$2" ] || grep -q "$2" "$1"; }; }
give() {
	python3 "$here/drag_from.py" "$version" "$gifts/$1" > "$home/from.txt" 2>&1 &
	local from=$! source= there=no
	for _ in $(seq 40); do
		sleep 0.25
		source="$(xdotool search --name '^Drag from here$' 2> /dev/null | tail -n 1)"
		[ -n "$source" ] && break
	done
	[ -n "$source" ] || { echo "::error::nothing to drag from"; cat "$home/from.txt"; wrong=1; return; }
	xdotool windowmove "$source" 20 20
	xdotool windowraise "$source"
	sleep 1
	# into the middle of it, wherever a desktop with a title bar says it is
	xdotool mousemove --window "$source" 80 45
	eval "$(xdotool getmouselocation --shell | grep -E '^(X|Y)=' | sed 's/^/FROM_/')"
	local x=$FROM_X y=$FROM_Y
	sleep 0.3
	xdotool mousedown 1
	sleep 0.2
	for i in $(seq 16); do
		xdotool mousemove $((x + (to_x - x) * i / 16)) $((y + (to_y - y) * i / 16))
		sleep 0.06
	done
	xdotool mousemove_relative 3 3
	sleep 0.5
	# what cannot be seen afterwards
	import -window root "$pictures/drag-gtk$version-$desk-${1##*.}.png"
	xdotool mouseup 1
	for _ in $(seq 24); do
		sleep 0.25
		holds "$home/Utakey/$2" "$3" && there=yes && break
	done
	sleep 1.5
	# somebody who hears nothing back waits, and shows it
	kill -0 $from 2> /dev/null && echo "it still waits for an answer" && kill $from
	echo "$1 arrives: $there ($(grep '^let go' "$home/from.txt"))"
	grep -q '^begins' "$home/from.txt" || echo "::error::the drag of $1 never began, from $FROM_X, $FROM_Y"
	# it may arrive, and whoever gave it be told that it was not wanted
	grep -q '^refused' "$home/from.txt" && echo "::error::$1 was refused" && wrong=1
	[ $there = yes ] || { echo "::error::$1 was dropped and did not arrive"; cat "$home/from.txt"; wrong=1; }
	kill -0 $app 2> /dev/null || { echo "::error::the app is gone after $1"; cat "$home/app.txt"; exit 1; }
	import -window "$window" "$pictures/drop-gtk$version-$desk-${1##*.}.png"
}
while IFS='|' read -r name file word; do
	[ -z "$name" ] || give "$name" "$file" "$word" < /dev/null
done < "$here/gifts.txt"

[ $wrong = 0 ] || cat "$home/app.txt"
exit $wrong
