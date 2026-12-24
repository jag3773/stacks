#!/usr/bin/env bash
# Usage: scripts/bundle-macos.sh <binary> <version> <output.dmg>
#
# Wraps the binary in Stacks.app, signs it "ad hoc" (no Apple Developer account, so no
# notarization: see book/src/install.md for opening it the first time), then puts it in a .dmg
# with a shortcut to Applications. Run it on macOS.
set -euo pipefail
cd "$(dirname "$0")/.."

bin=${1:?usage: scripts/bundle-macos.sh <binary> <version> <output.dmg>}
ver=${2:?}
out=${3:?}

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/Stacks.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
install -m755 "$bin" "$app/MacOS/stacks"
cp packaging/macos/Stacks.icns "$app/Resources/Stacks.icns"
sed "s/@VERSION@/$ver/g" packaging/macos/Info.plist >"$app/Info.plist"
plutil -lint "$app/Info.plist" >/dev/null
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
