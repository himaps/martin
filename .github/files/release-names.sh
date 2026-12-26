#!/usr/bin/env bash
# Rename the archives `just package-assets` writes into $1 so that several fork
# builds of the same upstream version can live side by side in one release page:
#
#   martin-x86_64-pc-windows-msvc.zip        -> martin-2.1.0-fork.1-x86_64-pc-windows-msvc.zip
#   mbtiles-x86_64-unknown-linux-musl.tar.gz -> mbtiles-0.24.3-fork.1-x86_64-unknown-linux-musl.tar.gz
#   debian-x86_64.deb                        -> martin-2.1.0-fork.1-debian-x86_64.deb
#
# Each tool carries its own version, read from its Cargo.toml, because that is
# what the binary reports. FORK_ITERATION (default 1) is the number of the fork
# build. Run from the repository root. Already renamed files are left alone.
set -euo pipefail

dir=${1:?usage: release-names.sh <directory with the archives>}
iteration=${FORK_ITERATION:-1}

version() { tr -d '\r' < "crates/$1/Cargo.toml" | sed -n 's/^version = "\(.*\)"$/\1/p' | head -1; }
martin=$(version martin)
mbtiles=$(version mbtiles)

shopt -s nullglob
for archive in "$dir"/*; do
    name=${archive##*/}
    case "$name" in
        martin-"$martin"-fork.*|mbtiles-"$mbtiles"-fork.*) continue ;; # already renamed
        martin-*.zip|martin-*.tar.gz) mv "$archive" "$dir/martin-$martin-fork.$iteration-${name#martin-}" ;;
        mbtiles-*.zip|mbtiles-*.tar.gz) mv "$archive" "$dir/mbtiles-$mbtiles-fork.$iteration-${name#mbtiles-}" ;;
        debian-x86_64.deb) mv "$archive" "$dir/martin-$martin-fork.$iteration-debian-x86_64.deb" ;;
    esac
done
