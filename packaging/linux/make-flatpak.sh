#!/bin/sh
# Packs the release build (after cargo build --release) as a Flatpak:
# dist/sorbi-VERSION-linux-ARCH.flatpak. Needs flatpak-builder and the Freedesktop 26.08 runtime
# and SDK.
# Usage: packaging/linux/make-flatpak.sh VERSION
set -eu
version="$1"
app_id=io.github.zeyckler.Sorbi
work=target/flatpak
rm -rf "$work"
mkdir -p "$work" dist
cp target/release/sorbi assets/sorbi.desktop assets/sorbi.svg packaging/linux/flatpak/sorbi.metainfo.xml "$work/"
cp packaging/linux/flatpak/sorbi.yml "$work/$app_id.yml"
flatpak-builder --force-clean --disable-rofiles-fuse --install-deps-from=flathub --repo="$work/repo" "$work/build" "$work/$app_id.yml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
    "$work/repo" "dist/sorbi-$version-linux-$(uname -m).flatpak" "$app_id"
