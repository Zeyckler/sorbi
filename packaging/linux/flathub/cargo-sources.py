#!/usr/bin/env python3
"""Writes cargo-sources.json for Flathub's offline build: every crate in Cargo.lock as an archive
for flatpak-builder to download (checked against the lock file's checksum) and unpack into
cargo/vendor, with the checksum file cargo wants, plus a cargo config that builds from there.
Run it again whenever Cargo.lock changes:

    python3 packaging/linux/flathub/cargo-sources.py Cargo.lock > cargo-sources.json
"""
import json
import sys
import tomllib

with open(sys.argv[1], "rb") as f:
    lock = tomllib.load(f)
sources = []
for package in lock["package"]:
    if not package.get("source", "").startswith("registry+"):
        continue  # Sorbi itself; it has no git or path dependencies
    name, version, checksum = package["name"], package["version"], package["checksum"]
    dest = f"cargo/vendor/{name}-{version}"
    sources.append({
        "type": "archive",
        "archive-type": "tar-gzip",
        "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
        "sha256": checksum,
        "dest": dest,
    })
    sources.append({
        "type": "inline",
        "contents": json.dumps({"package": checksum, "files": {}}),
        "dest": dest,
        "dest-filename": ".cargo-checksum.json",
    })
sources.append({
    "type": "inline",
    "contents": '[source.vendored-sources]\ndirectory = "cargo/vendor"\n\n[source.crates-io]\nreplace-with = "vendored-sources"\n',
    "dest": "cargo",
    "dest-filename": "config.toml",
})
json.dump(sources, sys.stdout, indent=4)
print()
