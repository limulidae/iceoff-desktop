#!/bin/bash
# Packs a built iceoff for Linux: pack/linux.sh PROGRAM BUILD FOLDER
#
# iceoff-linux-x64.tar.gz holds the program alone, which puts itself where it belongs when it is opened. iceoff-linux-x64.deb is for the
# program with which Ubuntu and Debian install others.
set -euo pipefail
program=$(realpath "$1") build=$2 out=$(realpath -m "$3")
here=$(cd "$(dirname "$0")/.." && pwd)
case $(uname -m) in aarch64) chip=arm64 deb=arm64 ;; *) chip=x64 deb=amd64 ;; esac
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' "$here/Cargo.toml")
mkdir -p "$out"
work=$(mktemp -d)

install -D -m 755 "$program" "$work/tar/iceoff/iceoff"
install -m 644 "$here/LICENSE" "$work/tar/iceoff/LICENSE"
tar -C "$work/tar" --owner=0 --group=0 -czf "$out/iceoff-linux-$chip.tar.gz" iceoff

root=$work/deb
install -D -m 755 "$program" "$root/usr/bin/iceoff"
install -D -m 644 "$here/pack/linux/ai.iceoff.iceoff.desktop" "$root/usr/share/applications/ai.iceoff.iceoff.desktop"
install -D -m 644 "$here/pack/linux/ai.iceoff.iceoff.xml" "$root/usr/share/mime/packages/ai.iceoff.iceoff.xml"
install -D -m 644 "$here/assets/logo/iceoff.svg" "$root/usr/share/icons/hicolor/scalable/apps/ai.iceoff.iceoff.svg"
install -D -m 644 "$here/LICENSE" "$root/usr/share/doc/iceoff/copyright"
# What it cannot start without is read from the program; how it is drawn on is looked for when it runs.
mkdir -p "$work/control/debian"
echo "Source: iceoff" > "$work/control/debian/control"
needs=$(cd "$work/control" && dpkg-shlibdeps -O --ignore-missing-info "$root/usr/bin/iceoff" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')
mkdir "$root/DEBIAN"
cat > "$root/DEBIAN/control" <<EOF
Package: iceoff
Version: $version+$build
Architecture: $deb
Maintainer: iceoff <noreply@iceoff.ai>
Installed-Size: $(du -sk --exclude=DEBIAN "$root" | cut -f1)
Depends: ${needs:?the libraries it needs were not found}
Recommends: libvulkan1, mesa-vulkan-drivers, libegl1, xdg-desktop-portal, pkexec | policykit-1
Section: editors
Priority: optional
Homepage: https://github.com/limulidae/iceoff-desktop
Description: Documents that look right, written on your own computer
 iceoff writes documents, opens and saves Word files without losing what is in
 them, and lets an AI of your own help where you ask it to.
EOF
dpkg-deb --root-owner-group -Zxz --build "$root" "$out/iceoff-linux-$chip.deb"
