#!/bin/sh
# Build the folder for Windows and zip it. Run it on Windows, in Git Bash.
#
#   sh packaging/make_windows_zip.sh
#
# Leaves Subarashi-Player-<version>-Windows.zip in packaging/dist/. It holds one
# folder that runs from wherever it is put.

set -e
cd "$(dirname "$0")/.."
# nothing to install first: Microsoft's runtime goes into the program
export RUSTFLAGS="${RUSTFLAGS:--C target-feature=+crt-static}"
cargo build --release --locked

folder="packaging/dist/Subarashi Player"
rm -rf "$folder"
mkdir -p "$folder"
cp target/release/subarashi-player.exe "$folder/Subarashi Player.exe"
sh packaging/copy_extras.sh "$folder/extensions" "$folder/licences"

zip="Subarashi-Player-$(sh packaging/version.sh)-Windows.zip"
rm -f "packaging/dist/$zip"
# the tar that comes with Windows makes zip files too
(cd packaging/dist && "$(cygpath -u "$SYSTEMROOT")/System32/tar.exe" -a -c -f "$zip" "Subarashi Player")
echo "built packaging/dist/$zip"
