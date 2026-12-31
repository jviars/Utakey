#!/bin/sh
# Build the package for Debian, and for what is made from it. Run it on the
# oldest Debian it should work on.
#
#   sh packaging/make_deb.sh
#
# Leaves subarashi-player_<version>_<architecture>.deb in packaging/dist/.
# Needs Rust, dpkg-dev, pkg-config, libasound2-dev and libwayland-dev.

set -e
cd "$(dirname "$0")/.."
cargo build --release --locked

version="$(sh packaging/version.sh)"
arch="$(dpkg --print-architecture)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
root="$work/root"
lib="$root/usr/lib/subarashi-player"
share="$root/usr/share"

# the extensions are looked for beside the program, so both have a folder of
# their own, and /usr/bin only points there
install -d "$lib" "$root/usr/bin" "$root/DEBIAN"
install -s -m 755 target/release/subarashi-player "$lib/subarashi-player"
ln -s ../lib/subarashi-player/subarashi-player "$root/usr/bin/subarashi-player"
sh packaging/copy_extras.sh "$lib/extensions" "$share/doc/subarashi-player"
sh packaging/build_programs.sh "$lib/extensions"
mv "$share/doc/subarashi-player/ATTRIBUTION.md" "$share/doc/subarashi-player/copyright"
for icon in assets/branding/linux/*.png; do
	side="$(basename "$icon" .png)"
	install -D -m 644 "$icon" "$share/icons/hicolor/${side}x$side/apps/subarashi-player.png"
done
install -d "$share/applications"
cat > "$share/applications/subarashi-player.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Subarashi Player
GenericName=Piano player
Comment=Practise the piano with falling notes and sheet music
Exec=subarashi-player
Icon=subarashi-player
StartupWMClass=subarashi-player
Terminal=false
Categories=AudioVideo;Audio;Music;Education;
Keywords=piano;midi;sheet music;practice;
DESKTOP

# what it is linked with, and what it opens while it runs
mkdir -p "$work/debian"
printf 'Source: subarashi-player\n\nPackage: subarashi-player\nArchitecture: any\n' > "$work/debian/control"
linked="$(cd "$work" && dpkg-shlibdeps -O -e"$lib/subarashi-player" | sed -n 's/^shlibs:Depends=//p')"
[ -n "$linked" ] || { echo "dpkg-shlibdeps found nothing" >&2; exit 1; }

# folders and files as they should be, whatever the umask here
find "$root" -type d -exec chmod 755 {} +
find "$root" -type f ! -perm -u+x -exec chmod 644 {} +
find "$root" -type f -perm -u+x -exec chmod 755 {} +
cat > "$root/DEBIAN/control" <<CONTROL
Package: subarashi-player
Version: $version
Architecture: $arch
Maintainer: jviars <76540647+jviars@users.noreply.github.com>
Installed-Size: $(du -sk "$root/usr" | cut -f 1)
Depends: $linked, libx11-6, libxi6, libxkbcommon0, libgl1, curl, libarchive-tools
Recommends: python3, libgl1-mesa-dri, pipewire-alsa | libasound2-plugins, xdg-desktop-portal, zenity, xdg-utils
Suggests: ffmpeg, python3-pil
Section: sound
Priority: optional
Homepage: https://github.com/jviars/SubarashiPlayer
Description: practise the piano with falling notes and sheet music
 Notes fall towards a full keyboard while the sheet music follows along.
 Connect a MIDI keyboard and it listens: it waits for the right notes, scores
 what you play and goes over what went wrong. Opens MIDI and MusicXML files.
 .
 Extensions can follow the music, show panels, bring sounds and wallpapers, or
 hand the player over to an AI agent. The ones that come with it need Python,
 and exporting films needs ffmpeg.
CONTROL

mkdir -p packaging/dist
out="packaging/dist/subarashi-player_${version}_$arch.deb"
dpkg-deb --root-owner-group --build "$root" "$out"
