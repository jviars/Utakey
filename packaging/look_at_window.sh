#!/bin/bash
# Open a finished build on a Linux desktop as anyone would, and see whether its
# window is what it should be: no title bar, and the top row does the work of one.
#
#   bash packaging/look_at_window.sh path/to/the/program picture.png a-desktop and its options
#
# Needs a screen of 1600 by 1000, xdotool, x11-utils and imagemagick.

program="$1"
picture="$2"
shift 2
home="$(mktemp -d)"
export HOME="$home" XDG_CONFIG_HOME="$home" XDG_RUNTIME_DIR="$home" XDG_SESSION_TYPE=x11
chmod 700 "$home"
wrong=0

# small enough to have some room around it
mkdir "$home/Utakey"
echo '{ "window": [1100, 700] }' > "$home/Utakey/settings.json"

"$@" > "$home/desktop.txt" 2>&1 &
desktop=$!
sleep 4
"$program" > "$home/app.txt" 2>&1 &
app=$!
trap 'kill $app $desktop 2> /dev/null; sleep 1; rm -rf "$home"' EXIT

same() {
	echo "$1: $2"
	[ "$2" = "$3" ] || { echo "::error::$1 should be $3 and is $2"; wrong=1; }
}
# as good as the same, since a desktop may round, or wait for the mouse to move
near() {
	echo "$1: $2"
	local a b c d
	IFS=, read -r a b <<< "$2"
	IFS=, read -r c d <<< "$3"
	[ $((a - c)) -ge -5 ] && [ $((a - c)) -le 5 ] && [ $((b - d)) -ge -5 ] && [ $((b - d)) -le 5 ] || { echo "::error::$1 should be about $3 and is $2"; wrong=1; }
}
is() { xprop -id "$window" "$1" 2> /dev/null | grep -q "$2" && echo yes || echo no; }
measure() { eval "$(xdotool getwindowgeometry --shell "$window" | grep -E '^(X|Y|WIDTH|HEIGHT)=')"; }
# How tall it is on the screen, whatever it says: the page is light at its left
# edge, and the desktop behind it is dark.
seen() {
	import -window root "$home/seen.png"
	convert "$home/seen.png" -crop "1x1000+$((X + 6))+0" +repage -colorspace Gray -depth 8 txt:- | sed -n 's/^0,\([0-9]*\): *(\([0-9]*\).*/\1 \2/p' |
		awk -v top="$Y" '$1 > top + 2 && $2 < 128 { print $1 - top; found = 1; exit } END { if (!found) print 1000 - top }'
}
# the mouse, counted from the corner of the window
go() { xdotool mousemove $((X + $1)) $((Y + $2)); sleep 0.2; }
click() { go "$1" "$2"; xdotool mousedown 1; sleep 0.15; xdotool mouseup 1; sleep 1.2; }
twice() { go "$1" "$2"; for _ in 1 2; do xdotool mousedown 1; sleep 0.06; xdotool mouseup 1; sleep 0.06; done; sleep 1.5; }
drag() {
	go "$1" "$2"
	xdotool mousedown 1
	for i in 1 2 3 4 5 6 7 8 9 10; do
		sleep 0.06
		xdotool mousemove $((X + $1 + $3 * i / 10)) $((Y + $2 + $4 * i / 10))
	done
	sleep 0.3
	xdotool mouseup 1
	sleep 1
}

window=
for _ in $(seq 300); do
	window="$(xprop -root _NET_CLIENT_LIST 2> /dev/null | grep -o '0x[0-9a-f]*' | tail -n 1)"
	# from here on, whatever the desktop tells it about its size
	if [ -n "$window" ] && [ ! -e "$home/told.txt" ]; then
		stdbuf -oL xev -id "$window" -event structure > "$home/told.txt" 2>&1 &
	fi
	[ -n "$window" ] && [ "$(is _MOTIF_WM_HINTS '0x2, 0x0, 0x0')" = yes ] && break
	sleep 0.1
done
sleep 3
if [ -z "$window" ]; then
	echo "::error::no window"
	cat "$home/desktop.txt" "$home/app.txt"
	exit 1
fi
measure
echo "a window of $WIDTH by $HEIGHT at $X, $Y"
same "as large as it was the last time" "$WIDTH,$HEIGHT" "1100,700"
# a desktop puts its bar and the window into one of its own
around="$(xwininfo -id "$window" -tree | sed -n 's/.*Parent window id: \(0x[0-9a-f]*\).*/\1/p')"
above="$(xwininfo -id "$around" | sed -n 's/.*Absolute upper-left Y: *//p')"
xwininfo -root | grep -q "$around" && above="$Y"
same "height of a title bar" $((Y - above)) 0
xdotool mousemove 1590 990
for after in 0.5 1 2 4; do
	sleep "$after"
	echo "$after s later it is $(seen) tall on the screen, and $(xwininfo -id "$around" | sed -n 's/.*Height: *//p') with what is around it"
	cp "$home/seen.png" "${picture%.png}-after-$after.png"
done
near "as tall on the screen as it says" "0,$(seen)" "0,$HEIGHT"
grep -A 3 "^[A-Z]" "$home/told.txt" | grep -v "^--"
xprop -id "$window" WM_NORMAL_HINTS _MOTIF_WM_HINTS _NET_WM_STATE
for tall in 700 701 700 720 700; do
	xdotool windowsize "$window" 1100 "$tall"
	sleep 1
	measure
	echo "asked for $tall: it says $HEIGHT and is $(seen) tall on the screen"
done
import -window root "$picture"

read -r x y wide tall <<< "$X $Y $WIDTH $HEIGHT"
# into the open first, since the edges of the screen hold on to a window
drag 650 20 $((200 - x)) $((150 - y))
measure
near "moved into the open" "$X,$Y" "200,150"
read -r x y <<< "$X $Y"
drag 650 20 60 40
measure
near "moved by its top row" "$((X - x)),$((Y - y))" "60,40"
drag 650 20 -60 -40
measure
near "and back" "$((X - x)),$((Y - y))" "0,0"

twice 650 20
same "large after a double click" "$(is _NET_WM_STATE MAXIMIZED_VERT)" yes
measure
twice 650 20
same "as it was after another" "$(is _NET_WM_STATE MAXIMIZED_VERT)" no
measure
click $((WIDTH - 73)) 32
same "large after its button" "$(is _NET_WM_STATE MAXIMIZED_VERT)" yes
measure
import -window root "${picture%.png}-large.png"
click $((WIDTH - 73)) 32
same "as it was after its button" "$(is _NET_WM_STATE MAXIMIZED_VERT)" no
measure
same "as large as before" "$WIDTH,$HEIGHT" "$wide,$tall"

drag $((WIDTH - 2)) 400 -100 0
measure
same "narrower, pulled at its right edge" "$WIDTH,$HEIGHT" "$((wide - 100)),$tall"
drag 700 $((HEIGHT - 2)) 0 -50
measure
same "lower, pulled at its bottom edge" "$WIDTH,$HEIGHT" "$((wide - 100)),$((tall - 50))"
drag $((WIDTH - 2)) 400 -900 0
measure
same "never too narrow" "$WIDTH" 760

xdotool key F11
sleep 2
same "the whole screen" "$(is _NET_WM_STATE FULLSCREEN)" yes
xdotool key F11
sleep 2
same "and no longer" "$(is _NET_WM_STATE FULLSCREEN)" no
measure
same "as narrow as before" "$WIDTH" 760

# after all that a click still is a click: on the Piano, at the side
import -window "$window" "$home/before.png"
click 32 152
sleep 1
import -window "$window" "${picture%.png}-piano.png"
changed="$(compare -metric AE "$home/before.png" "${picture%.png}-piano.png" null: 2>&1 | cut -d ' ' -f 1 | cut -d . -f 1)"
same "a click opens another page" "$([ "${changed:-0}" -gt 50000 ] 2> /dev/null && echo yes || echo "no, $changed")" yes

measure
click $((WIDTH - 115)) 32
same "put away" "$(is WM_STATE Iconic)" yes
xdotool windowactivate "$window"
sleep 1.5
same "back again" "$(is WM_STATE Iconic)" no
measure
click $((WIDTH - 31)) 32
sleep 3
same "still open after the close button" "$(kill -0 $app 2> /dev/null && echo yes || echo no)" no
wait $app
same "what it says at the end" $? 0

[ $wrong = 0 ] || cat "$home/app.txt"
exit $wrong
