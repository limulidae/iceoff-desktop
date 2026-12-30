#!/bin/bash
# Packs a built iceoff for the Mac: pack/mac.sh BUILD FOLDER PROGRAM [PROGRAM FOR THE OTHER CHIP]
#
# iceoff-mac.dmg holds iceoff.app, which puts itself into Applications when it is opened. With SIGN_AS it is signed by that name, and with
# NOTARY_KEY, NOTARY_KEY_ID and NOTARY_ISSUER Apple is asked to look at it. Without them it runs only where it was made, or after a detour.
set -euo pipefail
build=$1 out=$2
shift 2
here=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out"
work=$(mktemp -d)
app=$work/dmg/iceoff.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create "$@" -output "$app/Contents/MacOS/iceoff"
cp "$here/assets/logo/iceoff.icns" "$app/Contents/Resources/iceoff.icns"
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$here/Cargo.toml")
# Which macOS it needs is written in the program itself.
least=$(vtool -show-build "$app/Contents/MacOS/iceoff" | awk '$1 == "minos" { print $2 }' | sort -V | tail -1)
sed -e "s/@BUILD@/$build/" -e "s/@VERSION@/$version/" -e "s/@LEAST@/${least:?}/" "$here/pack/mac/Info.plist" > "$app/Contents/Info.plist"
for language in en zh-Hant; do mkdir "$app/Contents/Resources/$language.lproj"; done
plutil -lint "$app/Contents/Info.plist"

if [ -n "${SIGN_AS:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$SIGN_AS" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --deep --strict "$app"

notarize() {
  xcrun notarytool submit "$1" --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER" --wait
}
if [ -n "${NOTARY_KEY:-}" ]; then
  ditto -c -k --keepParent "$app" "$work/iceoff.zip"
  notarize "$work/iceoff.zip"
  xcrun stapler staple "$app"
fi
ln -s /Applications "$work/dmg/Applications"
# The Mac now and then says that it is busy, and is not a moment later.
for left in 5 4 3 2 1 0; do
  hdiutil create -volname iceoff -srcfolder "$work/dmg" -fs HFS+ -format UDZO -ov "$out/iceoff-mac.dmg" && break
  [ $left != 0 ] || exit 1
  sleep 5
done
if [ -n "${SIGN_AS:-}" ]; then codesign --force --timestamp --sign "$SIGN_AS" "$out/iceoff-mac.dmg"; fi
if [ -n "${NOTARY_KEY:-}" ]; then
  notarize "$out/iceoff-mac.dmg"
  xcrun stapler staple "$out/iceoff-mac.dmg"
fi
echo "Needs macOS $least or later."
