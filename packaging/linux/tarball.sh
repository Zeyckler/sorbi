#!/bin/sh
# Packs the Linux build with its launcher, icon and install script, for any distribution.
# Usage: packaging/linux/tarball.sh VERSION   (after cargo build --release)
set -eu
name="sorbi-$1-linux-$(uname -m)"
stage="target/$name"
rm -rf "$stage"
mkdir -p "$stage" dist
cp target/release/sorbi assets/sorbi.desktop assets/sorbi.svg \
    packaging/linux/install.sh README.md LICENSE-MIT LICENSE-APACHE "$stage/"
tar -czf "dist/$name.tar.gz" -C target "$name"
