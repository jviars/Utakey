#!/bin/sh
# The version in Cargo.toml, which every package is called after.
sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../Cargo.toml" | head -n 1
