#!/bin/sh
# Prints the version being built: the tag's (v1.2.3 gives 1.2.3) when building a tag, which must
# match Cargo.toml; otherwise Cargo.toml's version with a -dev suffix.
set -eu
cargo_version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
case "${GITHUB_REF:-}" in
refs/tags/v*)
    tag="${GITHUB_REF#refs/tags/v}"
    if [ "$tag" != "$cargo_version" ]; then
        echo "The tag v$tag does not match the version in Cargo.toml ($cargo_version)." >&2
        exit 1
    fi
    # software centres show the release notes from here (Flathub, Discover, GNOME Software)
    if ! grep -q "<release version=\"$tag\"" packaging/linux/flatpak/sorbi.metainfo.xml; then
        echo "Add a <release version=\"$tag\"> to packaging/linux/flatpak/sorbi.metainfo.xml." >&2
        exit 1
    fi
    echo "$tag"
    ;;
*) echo "$cargo_version-dev" ;;
esac
