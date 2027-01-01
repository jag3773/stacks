#!/usr/bin/env bash
# Usage: scripts/bundle-macos.sh <binary> <version> <output.dmg> <pdfium folder> <parabloom folder>
#
# Wraps the binary in Stacks.app, signs it "ad hoc" (no Apple Developer account, so no
# notarization: see book/src/install.md for opening it the first time), then puts it in a .dmg
# with a shortcut to Applications. `stacks-sync`, when it was built beside the binary, goes with it. PDFium goes in
# Contents/Frameworks and Parabloom in Contents/Helpers, where the app looks for them, and the licences of everything in
# the bundle in Contents/Resources/Licences. Run it on macOS, after `cargo xtask pdfium` and `cargo xtask parabloom`,
# which say where the folders are.
set -euo pipefail
cd "$(dirname "$0")/.."

bin=${1:?usage: scripts/bundle-macos.sh <binary> <version> <output.dmg> <pdfium folder> <parabloom folder>}
ver=${2:?}
out=${3:?}
pdfium=${4:?}
parabloom=${5:?}

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/Stacks.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources" "$app/Frameworks" "$app/Helpers"
install -m755 "$bin" "$app/MacOS/stacks"
# For the terminal: `Stacks.app/Contents/MacOS/stacks-sync`.
sync="$(dirname "$bin")/stacks-sync"
if [ -f "$sync" ]; then
    install -m755 "$sync" "$app/MacOS/stacks-sync"
else
    echo "no stacks-sync beside $bin: the image goes without it" >&2
fi
install -m755 "$pdfium/libpdfium.dylib" "$app/Frameworks/libpdfium.dylib"
install -m755 "$parabloom/parabloom" "$app/Helpers/parabloom"
cargo xtask licences "$app/Resources/Licences"
cp packaging/macos/Stacks.icns "$app/Resources/Stacks.icns"
sed "s/@VERSION@/$ver/g" packaging/macos/Info.plist >"$app/Info.plist"
plutil -lint "$app/Info.plist" >/dev/null
# The library and the other programs first: the signature of the app covers them.
codesign --force --sign - "$app/Frameworks/libpdfium.dylib"
codesign --force --sign - "$app/Helpers/parabloom"
[ ! -f "$app/MacOS/stacks-sync" ] || codesign --force --sign - "$app/MacOS/stacks-sync"
codesign --force --sign - "$stage/Stacks.app"
ln -s /Applications "$stage/Applications"

mkdir -p "$(dirname "$out")"
# hdiutil sometimes fails at random ("Resource busy") on the runners: three tries.
for try in 1 2 3; do
    hdiutil create -volname Stacks -srcfolder "$stage" -ov -format UDZO "$out" >/dev/null && break
    [ "$try" = 3 ] && exit 1
    sleep 5
done
echo "bundled $out"
