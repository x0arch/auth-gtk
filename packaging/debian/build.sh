#!/bin/bash
# Run from the repository root after building auth-gtk in release mode.
set -euo pipefail
version=$(sed -n 's/^pkgver=//p' packaging/arch/PKGBUILD)
root=$(mktemp -d)
trap 'rm -r "$root"' EXIT
install -Dm755 target/release/proton-authenticator "$root/usr/bin/proton-authenticator-rs"
install -Dm644 packaging/arch/*.desktop -t "$root/usr/share/applications"
install -Dm644 resources/app-icon.png "$root/usr/share/pixmaps/io.github.x0arch.AuthGtk.png"
install -Dm644 LICENSE "$root/usr/share/doc/proton-authenticator-rs/copyright"
mkdir -p "$root/DEBIAN" "$root/debian"
touch "$root/debian/control"
deps=$(cd "$root" && dpkg-shlibdeps -O usr/bin/proton-authenticator-rs)
rm -r "$root/debian"
cat > "$root/DEBIAN/control" <<CONTROL
Package: proton-authenticator-rs
Version: $version
Architecture: amd64
Maintainer: x0arch <x0arch@users.noreply.github.com>
Depends: ${deps#shlibs:Depends=}, librsvg2-common, python3-gi, gir1.2-gtk-4.0, gir1.2-webkit-6.0
Recommends: gnome-keyring
Description: Orbit, an unofficial GTK authenticator with optional Proton sync
CONTROL
dpkg-deb --root-owner-group --build "$root" "$1/orbit-debian-13-amd64.deb"
