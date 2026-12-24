#!/usr/bin/env bash
# Builds the generic Linux tarball and Debian package from already-built
# target/release binaries. Used by the Release workflow and local verification.
set -euo pipefail

VERSION="${1:?usage: package-linux.sh VERSION OUT_DIR}"
OUT_DIR="${2:?usage: package-linux.sh VERSION OUT_DIR}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

for bin in target/release/ak820ctl target/release/ak820ctl-gui; do
  [ -x "$bin" ] || { echo "missing built binary: $bin" >&2; exit 1; }
done

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/ak820ctl-pkg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

STAGE="$WORK/ak820ctl-${VERSION}"
install -Dm755 target/release/ak820ctl "$STAGE/usr/bin/ak820ctl"
install -Dm755 target/release/ak820ctl-gui "$STAGE/usr/bin/ak820ctl-gui"
install -Dm644 udev/99-ajazz-ak820-pro.rules "$STAGE/usr/lib/udev/rules.d/99-ajazz-ak820-pro.rules"
install -Dm644 systemd/ak820-sync.service "$STAGE/usr/lib/systemd/user/ak820-sync.service"
install -Dm644 systemd/ak820-sync.timer "$STAGE/usr/lib/systemd/user/ak820-sync.timer"
install -Dm644 packaging/90-ak820ctl.preset "$STAGE/usr/lib/systemd/user-preset/90-ak820ctl.preset"
install -Dm644 packaging/ak820ctl-gui.desktop "$STAGE/usr/share/applications/ak820ctl-gui.desktop"
install -Dm644 packaging/ak820ctl.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/ak820ctl.svg"
for size in 48 128 256 512; do
  install -Dm644 "packaging/icons/ak820ctl-${size}.png" \
    "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/ak820ctl.png"
done
install -Dm644 LICENSE "$STAGE/usr/share/licenses/ak820ctl/LICENSE"
install -Dm644 README.md "$STAGE/usr/share/doc/ak820ctl/README.md"
install -Dm644 CHANGELOG.md "$STAGE/usr/share/doc/ak820ctl/CHANGELOG.md"
install -Dm644 PROTOCOL.md "$STAGE/usr/share/doc/ak820ctl/PROTOCOL.md"

# Generic Linux tarball (root directory ak820ctl-<version>/).
TARBALL="$OUT_DIR/ak820ctl-${VERSION}-x86_64-linux.tar.gz"
tar -C "$WORK" -czf "$TARBALL" "ak820ctl-${VERSION}"

# Debian package assembled directly from the staged tree.
DEB_ROOT="$WORK/deb"
cp -a "$STAGE" "$DEB_ROOT"
mkdir -p "$DEB_ROOT/DEBIAN"
sed "s/^Version: .*/Version: ${VERSION}/" packaging/debian/control > "$DEB_ROOT/DEBIAN/control"
chmod 0755 "$DEB_ROOT/DEBIAN"
chmod 0644 "$DEB_ROOT/DEBIAN/control"
find "$DEB_ROOT/usr" -type d -exec chmod 0755 {} +
dpkg-deb --build --root-owner-group "$DEB_ROOT" "$OUT_DIR/ak820ctl_${VERSION}_amd64.deb" >/dev/null

echo "Built:"
ls -lh "$TARBALL" "$OUT_DIR/ak820ctl_${VERSION}_amd64.deb"
