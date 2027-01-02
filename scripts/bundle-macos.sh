#!/usr/bin/env bash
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
codesign --force --sign - "$app/Frameworks/libpdfium.dylib"
codesign --force --sign - "$app/Helpers/parabloom"
[ ! -f "$app/MacOS/stacks-sync" ] || codesign --force --sign - "$app/MacOS/stacks-sync"
codesign --force --sign - "$stage/Stacks.app"
ln -s /Applications "$stage/Applications"

mkdir -p "$(dirname "$out")"
for try in 1 2 3; do
    hdiutil create -volname Stacks -srcfolder "$stage" -ov -format UDZO "$out" >/dev/null && break
    [ "$try" = 3 ] && exit 1
    sleep 5
done
echo "bundled $out"
