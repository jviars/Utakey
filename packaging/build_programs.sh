#!/bin/sh
# Build the programs that extensions run, and put each into its extension.
#
#   sh packaging/build_programs.sh [where/extensions] [target]
#
# Without anything they go into extensions/ here, to try them from a checkout.
# Rust of the version in programs/*/rust-toolchain.toml is fetched if needed.

set -e
here="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "${1:-$here/extensions}"
into="$(cd "${1:-$here/extensions}" && pwd)"
target="${2:-}"
for name in mp3-to-midi; do
	cd "$here/programs/$name"
	# whoever gets it needn't know what your home folder is called
	RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=home" cargo build --release --locked ${target:+--target "$target"}
	made="target/${target:+$target/}release/$name"
	[ -f "$made" ] || made="$made.exe"
	cp "$made" "$into/$name/"
done
