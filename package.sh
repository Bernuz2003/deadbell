#!/bin/sh
# Packs the static binary with everything it needs to run out of this repository.
set -eu
target=x86_64-unknown-linux-gnu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
name=deadbell-$version-$target
cargo build --release --locked
rm -rf "target/$name"
mkdir "target/$name"
cp -r "target/$target/release/deadbell" scenarios assets.toml README.md LICENSE "target/$name/"
tar -czf "$name.tar.gz" -C target "$name"
echo "$name.tar.gz"
