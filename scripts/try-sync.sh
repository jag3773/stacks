#!/usr/bin/env bash
# Usage: scripts/try-sync.sh <stacks-sync> <version>
#
# Two devices on this computer share a vault through a folder in the place of a bucket: a note of the first reaches the
# second, and no word of it is in the bucket. No network, no keychain and no screen. Its settings go to folders of its
# own, never to those of who runs it.
set -euo pipefail

bin=${1:?usage: scripts/try-sync.sh <stacks-sync> <version>}
ver=${2:?}
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")
work=$(mktemp -d)
invite=
trap '[ -z "$invite" ] || kill "$invite" 2>/dev/null || true; rm -rf "$work"' EXIT
fail() { echo "$1" >&2; exit 1; }

# Each device is a home of its own. French would do as well: nothing below reads a message.
on() {
    local home="$work/$1"
    shift
    env -u CREDENTIALS_DIRECTORY HOME="$home" XDG_CONFIG_HOME="$home/config" XDG_CACHE_HOME="$home/cache" "$bin" "$@"
}

[ "$(on a --version)" = "stacks-sync $ver" ] || fail "another version"
mkdir -p "$work/bucket" "$work/a/notes" "$work/b/notes"
printf '# Bonjour\n\nA note for both.\n' >"$work/a/notes/Bonjour.md"

on a init "$work/a/notes" --folder-bucket "$work/bucket" --key-file --name first
on a once "$work/a/notes"

on a invite "$work/a/notes" --yes >"$work/code" &
invite=$!
for _ in $(seq 100); do
    [ -s "$work/code" ] && break
    sleep 0.1
done
[ -s "$work/code" ] || fail "no pairing code"
on b join "$work/b/notes" "@$work/code" --key-file --name second
wait "$invite" || fail "the second device was not let in"
invite=
on b once "$work/b/notes"

cmp "$work/a/notes/Bonjour.md" "$work/b/notes/Bonjour.md" || fail "the note did not arrive"
if grep -rqE 'Bonjour|A note for both' "$work/bucket"; then
    fail "the note can be read in the bucket"
fi
echo "stacks-sync $ver syncs"
