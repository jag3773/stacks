#!/usr/bin/env bash
# Usage: scripts/bundle-sync-linux.sh <stacks-sync> <output.tar.gz>
#
# `stacks-sync` for a Linux computer with no window: the program, its systemd unit, the licences of everything in it, and
# how to install them. The program is refused if it needs a library: it must start on a system where nothing was added.
set -euo pipefail
cd "$(dirname "$0")/.."

bin=${1:?usage: scripts/bundle-sync-linux.sh <stacks-sync> <output.tar.gz>}
out=${2:?}

needs=$(LC_ALL=C readelf -d "$bin" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
[ -z "$needs" ] || { echo "$bin needs" $needs >&2; exit 1; }

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/stacks-sync" "$(dirname "$out")"
install -m755 "$bin" "$stage/stacks-sync/stacks-sync"
install -m644 packaging/stacks-sync@.service packaging/stacks-sync.txt "$stage/stacks-sync/"
mv "$stage/stacks-sync/stacks-sync.txt" "$stage/stacks-sync/README.txt"
cargo xtask licences --sync "$stage/stacks-sync/licences"
tar -C "$stage" --owner=0 --group=0 --numeric-owner -czf "$out" stacks-sync
echo "bundled $out"
