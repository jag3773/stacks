#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

dmg=${1:?usage: scripts/try-macos.sh <image.dmg> <version>}
ver=${2:?}
work=$(mktemp -d)
trap 'hdiutil detach -force "$work/image" >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
fail() { echo "$1" >&2; exit 1; }

mkdir "$work/image" "$work/vault"
hdiutil attach -nobrowse -readonly -mountpoint "$work/image" "$dmg" >/dev/null
ditto "$work/image/Stacks.app" "$work/Stacks.app"
app="$work/Stacks.app/Contents"

codesign --verify --deep --strict --verbose=2 "$work/Stacks.app"
[ "$(plutil -extract CFBundleShortVersionString raw "$app/Info.plist")" = "$ver" ] || fail "another version"

least=$(plutil -extract LSMinimumSystemVersion raw "$app/Info.plist")
for part in "$app/MacOS/stacks" "$app/MacOS/stacks-sync" "$app/Frameworks/libpdfium.dylib" "$app/Helpers/parabloom"; do
    asks=$(xcrun vtool -show-build "$part" | awk '$1 == "minos" { print $2 }')
    echo "$(basename "$part"): macOS $asks, $(lipo -archs "$part")"
    [ "$(printf '%s\n%s\n' "$asks" "$least" | sort -V | tail -1)" = "$least" ] || fail "it asks for more than $least"
done

for file in Stacks.txt NOTICE.md "Rust crates.txt" Parabloom.txt PDFium/LICENSE; do
    [ -s "$app/Resources/Licences/$file" ] || fail "no $file"
done

python3 - "$app/Frameworks/libpdfium.dylib" <<'PY'
import ctypes, sys
library = ctypes.CDLL(sys.argv[1])
library.FPDF_InitLibrary()
library.FPDF_DestroyLibrary()
print("PDFium loads")
PY

paper=crates/pdf/tests/fixtures/mimic-macos-preview-yellow.pdf
"$app/Helpers/parabloom" "$paper" "$work/expanded.pdf"
[ -s "$work/expanded.pdf" ] && ! cmp -s "$paper" "$work/expanded.pdf" || fail "Parabloom expanded nothing"
echo "Parabloom expands a highlight"

printf '# Hello\n\nA note.\n' >"$work/vault/Hello.md"
said=$(printf '%s\n' \
    '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"try","version":"1"}}}' \
    '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
    '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_note","arguments":{"note":"Hello"}}}' |
    HOME="$work" "$app/MacOS/stacks" mcp --vault "$work/vault")
grep -q 'A note\.' <<<"$said" || fail "the app did not read a note: $said"
echo "the app answers"

HOME="$work" scripts/try-sync.sh "$app/MacOS/stacks-sync" "$ver"
