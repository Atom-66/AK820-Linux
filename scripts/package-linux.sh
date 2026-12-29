#!/usr/bin/env bash
# Builds the generic Linux tarball and Debian package from already-built
# target/release binaries. Used by the Release workflow and local verification.
set -euo pipefail

VERSION="${1:?usage: package-linux.sh VERSION OUT_DIR}"
OUT_DIR="${2:?usage: package-linux.sh VERSION OUT_DIR}"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

for bin in target/release/ak820ctl target/release/ak820-linux; do
  [ -x "$bin" ] || { echo "missing built binary: $bin" >&2; exit 1; }
done

mkdir -p "$OUT_DIR"
OUT_DIR="$(cd "$OUT_DIR" && pwd)"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/ak820-linux-pkg.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

STAGE="$WORK/ak820-linux-${VERSION}"
install -Dm755 target/release/ak820ctl "$STAGE/usr/bin/ak820ctl"
install -Dm755 target/release/ak820-linux "$STAGE/usr/bin/ak820-linux"
install -Dm644 udev/99-ajazz-ak820-pro.rules "$STAGE/usr/lib/udev/rules.d/99-ajazz-ak820-pro.rules"
install -Dm644 systemd/ak820-sync.service "$STAGE/usr/lib/systemd/user/ak820-sync.service"
install -Dm644 systemd/ak820-sync.timer "$STAGE/usr/lib/systemd/user/ak820-sync.timer"
install -Dm644 packaging/90-ak820-linux.preset "$STAGE/usr/lib/systemd/user-preset/90-ak820-linux.preset"
install -Dm644 packaging/ak820-linux.desktop "$STAGE/usr/share/applications/ak820-linux.desktop"
install -Dm644 packaging/ak820-linux-autostart.desktop "$STAGE/usr/share/ak820-linux/ak820-linux-autostart.desktop"
install -Dm644 packaging/ak820-linux.svg "$STAGE/usr/share/icons/hicolor/scalable/apps/ak820-linux.svg"
for size in 16 24 32 48 64 128 192 256 512; do
  install -Dm644 "packaging/icons/ak820-linux-${size}.png" \
    "$STAGE/usr/share/icons/hicolor/${size}x${size}/apps/ak820-linux.png"
done
install -Dm644 LICENSE "$STAGE/usr/share/licenses/ak820-linux/LICENSE"
install -Dm644 README.md "$STAGE/usr/share/doc/ak820-linux/README.md"
install -Dm644 CHANGELOG.md "$STAGE/usr/share/doc/ak820-linux/CHANGELOG.md"
install -Dm644 PROTOCOL.md "$STAGE/usr/share/doc/ak820-linux/PROTOCOL.md"
install -Dm644 assets/fonts/OFL-NotoSansSC.txt "$STAGE/usr/share/doc/ak820-linux/OFL-NotoSansSC.txt"
install -Dm644 assets/fonts/ak820-cjk-subset.otf "$STAGE/usr/share/doc/ak820-linux/ak820-cjk-subset.otf"

# Generic Linux tarball (root directory ak820-linux-<version>/).
TARBALL="$OUT_DIR/ak820-linux-${VERSION}-x86_64-linux.tar.gz"
tar -C "$WORK" -czf "$TARBALL" "ak820-linux-${VERSION}"

# Debian package assembled directly from the staged tree.
DEB_ROOT="$WORK/deb"
cp -a "$STAGE" "$DEB_ROOT"
mkdir -p "$DEB_ROOT/DEBIAN"
sed "s/^Version: .*/Version: ${VERSION}/" packaging/debian/control > "$DEB_ROOT/DEBIAN/control"
chmod 0755 "$DEB_ROOT/DEBIAN"
chmod 0644 "$DEB_ROOT/DEBIAN/control"
find "$DEB_ROOT/usr" -type d -exec chmod 0755 {} +
dpkg-deb --build --root-owner-group "$DEB_ROOT" "$OUT_DIR/ak820-linux_${VERSION}_amd64.deb" >/dev/null

echo "Built:"
ls -lh "$TARBALL" "$OUT_DIR/ak820-linux_${VERSION}_amd64.deb"
