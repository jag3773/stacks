#!/usr/bin/env bash
set -euo pipefail

bin=${1:?usage: scripts/try-sync.sh <stacks-sync> <version>}
ver=${2:?}
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")
work=$(mktemp -d)
invite=
trap '[ -z "$invite" ] || kill "$invite" 2>/dev/null || true; rm -rf "$work"' EXIT
fail() { echo "$1" >&2; exit 1; }

on() {
    local home="$work/$1"
    shift
    env -u CREDENTIALS_DIRECTORY HOME="$home" XDG_CONFIG_HOME="$home/config" XDG_CACHE_HOME="$home/cache" "$bin" "$@"
}

[ "$(on a --version)" = "stacks-sync $ver" ] || fail "another version"
mkdir -p "$work/bucket" "$work/a/notes" "$work/b/notes"
printf '# Hello\n\nA note for both.\n' >"$work/a/notes/Hello.md"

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

cmp "$work/a/notes/Hello.md" "$work/b/notes/Hello.md" || fail "the note did not arrive"
if grep -rqE 'Hello|A note for both' "$work/bucket"; then
    fail "the note can be read in the bucket"
fi
echo "stacks-sync $ver syncs"
