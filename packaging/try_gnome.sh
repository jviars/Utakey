#!/bin/bash
# For a moment only: what makes GNOME's desktop see how tall a window is?
home="$(mktemp -d)"; export XDG_CONFIG_HOME="$home" HOME="$home"
mkdir -p pictures
seen() {
	import -window root "$home/seen.png"
	convert "$home/seen.png" -crop "1x1000+$((X + 6))+0" +repage -colorspace Gray -depth 8 txt:- | sed -n 's/^0,\([0-9]*\): *(\([0-9]*\).*/\1 \2/p' |
		awk -v top="$Y" '$1 > top + 2 && $2 < 128 { print $1 - top; found = 1; exit } END { if (!found) print 1000 - top }'
}
measure() { eval "$(xdotool getwindowgeometry --shell "$window" | grep -E '^(X|Y|WIDTH|HEIGHT)=')"; }
say() { sleep 0.8; measure; echo "RESULT $1: says $HEIGHT, seen $(seen)"; }
find_window() {
	window=
	for _ in $(seq 100); do
		window="$(xprop -root _NET_CLIENT_LIST 2> /dev/null | grep -o '0x[0-9a-f]*' | tail -n 1)"
		[ -n "$window" ] && break
		sleep 0.2
	done
}
begin() { "$@" > "$home/desktop.txt" 2>&1 & desktop=$!; sleep 3; }
end() { kill $app 2> /dev/null; sleep 0.5; kill $desktop 2> /dev/null; sleep 1.5; }
utakey_opens() {
	mkdir -p "$home/Utakey"; echo '{ "window": [1100, 700] }' > "$home/Utakey/settings.json"
	utakey > /dev/null 2>&1 & app=$!
	find_window; sleep 5; xdotool mousemove 1590 990
}

for times in 1 2 3 4; do
	for how in "while it is shown" "taken back first"; do
		begin mutter --x11
		xlogo -geometry 1100x700 & app=$!
		find_window; sleep 1
		[ "$how" = "taken back first" ] && xdotool windowunmap "$window" && sleep 0.3
		xprop -id "$window" -f _MOTIF_WM_HINTS 32c -set _MOTIF_WM_HINTS "2, 0, 0, 0, 0"
		[ "$how" = "taken back first" ] && xdotool windowmap "$window"
		sleep 1; say "$how, $times"
		xdotool windowsize "$window" 1100 650; say "$how, $times, asked for 650"
		xdotool windowmove "$window" $((X + 40)) $((Y + 30)); say "$how, $times, moved"
		end
	done
done
rm -rf "$home"; exit 0
