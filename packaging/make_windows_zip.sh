#!/bin/sh
# Build the folder for Windows and zip it: on Windows, in Git Bash, or on a Mac
# that has mingw-w64 and `rustup target add x86_64-pc-windows-gnu`.
#
#   sh packaging/make_windows_zip.sh
#
# Leaves Subarashi-Player-<version>-Windows.zip in packaging/dist/. It holds one
# folder that runs from wherever it is put.

set -e
cd "$(dirname "$0")/.."
case "$(uname -s)" in
MINGW* | MSYS*)
	# nothing to install first: Microsoft's runtime goes into the program
	export RUSTFLAGS="${RUSTFLAGS:--C target-feature=+crt-static}"
	cargo build --release --locked
	made=target/release
	target=
	# the tar that comes with Windows makes zip files too
	pack() { "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -a -c -f "$@"; }
	;;
*)
	# whoever gets it needn't know what your home folder is called
	RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=home" cargo build --release --locked --target x86_64-pc-windows-gnu
	made=target/x86_64-pc-windows-gnu/release
	target=x86_64-pc-windows-gnu
	pack() { zip -q -r -X "$@"; }
	;;
esac

folder="packaging/dist/Subarashi Player"
rm -rf "$folder"
mkdir -p "$folder"
cp $made/subarashi-player.exe "$folder/Subarashi Player.exe"
sh packaging/copy_extras.sh "$folder/extensions" "$folder/licences"
sh packaging/build_programs.sh "$folder/extensions" $target

zip="Subarashi-Player-$(sh packaging/version.sh)-Windows.zip"
rm -f "packaging/dist/$zip"
(cd packaging/dist && pack "$zip" "Subarashi Player")
echo "built packaging/dist/$zip"
