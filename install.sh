#!/usr/bin/env bash
# AK820-Linux — official one-command Linux installer.
#
# Install/update (always latest stable GitHub Release, no clone needed):
#   curl -fsSL https://ak820.atomcode.pl/install.sh | bash
#
# Uninstall (keeps user configuration):
#   curl -fsSL https://ak820.atomcode.pl/install.sh | bash -s -- --uninstall
#   curl -fsSL https://ak820.atomcode.pl/install.sh | bash -s -- --uninstall --purge
#
# Options:
#   --version <vX.Y.Z>   install a specific stable GitHub release tag (default: latest)
#   --uninstall          remove AK820-Linux (keeps ~/.config/ak820-linux)
#   --purge              with --uninstall: also delete user configuration
#   --version <vX.Y.Z>   install a specific stable GitHub release tag (default: latest)
#   --yes, -y            non-interactive (default when stdin is not a TTY)
#   -h, --help           show this help
#
# Security: the release checksum file is verified with the embedded Ed25519 public
# key before any package is downloaded/installed; every package must match its
# SHA-256 entry. The script runs as the normal user and calls sudo only for
# package/system installation steps. User configuration is preserved on upgrade
# and on --uninstall. Re-running is idempotent.
set -euo pipefail

APP_NAME="AK820-Linux"
APP_SLUG="ak820-linux"
REPO="Atom-66/AK820-Linux"
SITE="https://ak820.atomcode.pl"
APP_CMD="ak820ctl"
GUI_CMD="ak820-linux"
VERSION_ARG="--version"
ARCH_PKG="ak820-linux"
DEB_PKG="ak820-linux"
RPM_PKG="ak820-linux"
OLD_ARCH_PKG="ak820ctl"
OLD_DEB_PKG="ak820ctl"
OLD_RPM_PKG="ak820ctl"
SERVICE_UNIT="ak820-sync.timer"
CHECKSUMS_FILE="SHA256SUMS"
CONFIG_DIR="ak820-linux"
LEGACY_CONFIG_DIR="ak820ctl"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/autostart"
AUTOSTART_FILE="$AUTOSTART_DIR/ak820-linux.desktop"
AUTOSTART_TEMPLATE="/usr/share/ak820-linux/ak820-linux-autostart.desktop"

PUBLIC_KEY_PEM="$(cat <<'EOF'
-----BEGIN PUBLIC KEY-----
MCowBQYDK2VwAyEAfBrKhmwN39rF47rj9nUG1/ToanVBXqtjMf4D/jKZKuY=
-----END PUBLIC KEY-----
EOF
)"

say() { printf '\033[1;36m==> %s\033[0m\n' "$*"; }
ok() { printf '\033[1;32m  ✓ %s\033[0m\n' "$*"; }
warn() { printf '\033[1;33m  ! %s\033[0m\n' "$*" >&2; }
die() { printf '\033[1;31mError: %s\033[0m\n' "$*" >&2; exit 1; }

usage() {
  cat <<'EOF'
AK820-Linux — official one-command Linux installer.

Install/update to the latest stable GitHub Release:
  curl -fsSL https://ak820.atomcode.pl/install.sh | bash

Uninstall (keeps ~/.config/ak820-linux):
  curl -fsSL https://ak820.atomcode.pl/install.sh | bash -s -- --uninstall
  curl -fsSL https://ak820.atomcode.pl/install.sh | bash -s -- --uninstall --purge

Options:
  --version <vX.Y.Z>   install a specific stable release tag (default: latest)
  --uninstall          remove AK820-Linux (keeps user configuration)
  --purge              with --uninstall: also delete ~/.config/ak820-linux (and legacy ~/.config/ak820ctl)
  --yes, -y            non-interactive (default when stdin is not a TTY)
  -h, --help           show this help

Packages: Arch/Garuda/CachyOS/EndeavourOS/Manjaro (.pkg.tar.zst via pacman),
Fedora (.rpm via dnf), Debian/Ubuntu (.deb via apt). Ed25519-signed SHA256SUMS
are verified before download; user configuration is preserved on upgrades.
EOF
}

MODE="install"
PURGE=0
ASSUME_YES=0
REQUESTED_VERSION=""
while [ $# -gt 0 ]; do
  case "$1" in
    --uninstall) MODE="uninstall" ;;
    --purge) MODE="uninstall"; PURGE=1 ;;
    --yes|-y) ASSUME_YES=1 ;;
    --version) shift; [ $# -gt 0 ] || die "--version needs an argument"; REQUESTED_VERSION="$1" ;;
    --version=*) REQUESTED_VERSION="${1#--version=}" ;;
    -h|--help) usage; exit 0 ;;
    *) die "Unknown option: $1 (try --help)" ;;
  esac
  shift
done

# Never prompt when piped (curl | bash); default to yes unless explicitly interactive tty.
confirm() {
  [ "$ASSUME_YES" -eq 1 ] && return 0
  [ -t 0 ] || return 0
  local ans
  read -r -p "$1 [y/N] " ans || return 1
  [[ "${ans,,}" == y || "${ans,,}" == yes ]]
}

ARCH="$(uname -m)"
SOURCE_OS=""
if [ -r /etc/os-release ]; then
  # shellcheck disable=SC1091
  . /etc/os-release
  SOURCE_OS="${ID:-} ${ID_LIKE:-}"
fi
DISTRO_ID="${ID:-unknown}"
DISTRO_FAMILY="unknown"
if [[ " $SOURCE_OS " == *" arch "* || " $SOURCE_OS " == *" archlinux "* ]] || command -v pacman >/dev/null 2>&1; then
  DISTRO_FAMILY="arch"
elif [[ " $SOURCE_OS " == *" fedora "* || " $SOURCE_OS " == *" rhel "* ]] || command -v dnf >/dev/null 2>&1; then
  DISTRO_FAMILY="fedora"
elif [[ " $SOURCE_OS " == *" debian "* || " $SOURCE_OS " == *" ubuntu "* ]] || command -v apt-get >/dev/null 2>&1; then
  DISTRO_FAMILY="debian"
fi

SUDO=""
if [ "${EUID:-$(id -u)}" -eq 0 ]; then
  SUDO=""
  warn "Running as root is not recommended; run as your normal user (sudo is used only when needed)."
else
  command -v sudo >/dev/null 2>&1 || die "sudo is required for system package installation"
  SUDO="sudo"
fi

run_root() { $SUDO "$@"; }
has_user_systemd() {
  command -v systemctl >/dev/null 2>&1 || return 1
  if [ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]; then return 0; fi
  systemctl --user show-environment >/dev/null 2>&1
}

# ---------------- OS / package helpers ----------------
require_cmd() { command -v "$1" >/dev/null 2>&1 || die "Required tool '$1' is missing"; }

ensure_verify_tools() {
  require_cmd curl
  require_cmd sha256sum
  require_cmd awk
  if ! command -v openssl >/dev/null 2>&1; then
    say "Installing openssl (required for signature verification)"
    case "$DISTRO_FAMILY" in
      arch) run_root pacman -S --needed --noconfirm openssl ;;
      fedora) run_root dnf install -y openssl ;;
      debian) run_root apt-get update && run_root apt-get install -y openssl ;;
      *) die "openssl is required to verify the release signature" ;;
    esac
  fi
}

latest_tag() {
  local effective
  effective="$(curl -fsSL --retry 3 --connect-timeout 20 -o /dev/null -w '%{url_effective}' \
    "https://github.com/${REPO}/releases/latest")" || die "Could not resolve the latest stable release of ${REPO}"
  TAG="${effective##*/}"
  [[ "$TAG" =~ ^v[0-9].*$ ]] || die "Unexpected latest release URL: $effective"
}

resolve_release() {
  if [ -n "$REQUESTED_VERSION" ]; then
    TAG="$REQUESTED_VERSION"
    [[ "$TAG" == v* ]] || TAG="v${TAG}"
  else
    latest_tag
  fi
  VERSION="${TAG#v}"
  [[ "$VERSION" =~ ^[0-9]+\.[0-9].*$ ]] || die "Invalid release tag: $TAG"
}

asset_url() { printf 'https://github.com/%s/releases/download/%s/%s' "$REPO" "$TAG" "$1"; }

# ---------------- assets / verification ----------------
TMP=""
cleanup() {
  if [ -n "${TMP:-}" ]; then rm -rf -- "$TMP"; fi
  return 0
}
trap cleanup EXIT

download_asset() {
  local name="$1" dest="$2"
  say "Downloading $name"
  curl -fsSL --retry 3 --connect-timeout 20 -o "$dest" "$(asset_url "$name")" || die "Failed to download $name"
  [ -s "$dest" ] || die "Downloaded $name is empty"
}

verify_release_signature() {
  local sums="$1" sig="$2"
  printf '%s\n' "$PUBLIC_KEY_PEM" > "$TMP/public.pem"
  if ! openssl pkeyutl -verify -pubin -inkey "$TMP/public.pem" -rawin \
      -in "$sums" -sigfile "$sig" >/dev/null 2>&1; then
    die "Signature verification FAILED for $CHECKSUMS_FILE (refusing to install)"
  fi
  ok "Ed25519 signature verified for $CHECKSUMS_FILE"
}

expected_sha_for() {
  local base="$1"
  awk -v f="$base" '{ name=$2; sub(/^\*/,"",name); sub(/^\.\//,"",name); if (name==f) { print $1; exit } }' "$SUMS"
}

download_verified_asset() {
  local name="$1" dest="$2" expected actual
  expected="$(expected_sha_for "$name")"
  [ -n "$expected" ] || die "$name is not listed in $CHECKSUMS_FILE"
  download_asset "$name" "$dest"
  actual="$(sha256sum "$dest" | awk '{print $1}')"
  [ "$actual" = "$expected" ] || die "SHA-256 mismatch for $name (expected $expected, got $actual)"
  ok "SHA-256 verified for $name"
}

prepare_release_metadata() {
  ensure_verify_tools
  TMP="$(mktemp -d "${TMPDIR:-/tmp}/${APP_SLUG}-install.XXXXXX")"
  resolve_release
  say "Latest stable release: $APP_NAME $VERSION ($TAG)"
  SUMS="$TMP/$CHECKSUMS_FILE"
  SIG="$TMP/$CHECKSUMS_FILE.sig"
  download_asset "$CHECKSUMS_FILE" "$SUMS"
  download_asset "$CHECKSUMS_FILE.sig" "$SIG"
  verify_release_signature "$SUMS" "$SIG"
}

arch_asset() { printf 'ak820-linux-%s-1-x86_64.pkg.tar.zst' "$VERSION"; }
deb_asset() { printf 'ak820-linux_%s_amd64.deb' "$VERSION"; }
rpm_asset() { printf 'ak820-linux-%s-1.x86_64.rpm' "$VERSION"; }

# ---------------- installed version / legacy cleanup ----------------
installed_version() {
  command -v "$APP_CMD" >/dev/null 2>&1 || return 0
  "$APP_CMD" "$VERSION_ARG" 2>/dev/null | head -n1 || true
}

legacy_cleanup() {
  # Remove unmanaged files from earlier manual installations so the native
  # package takes ownership cleanly without touching any user configuration.
  if [ -e "$HOME/.local/bin/ak820ctl" ] || [ -e "$HOME/.local/bin/ak820ctl-gui" ] \
      || [ -e "$HOME/.local/bin/ak820-linux" ] \
      || [ -e "$HOME/.config/systemd/user/ak820-sync.service" ] \
      || [ -e "$HOME/.config/systemd/user/ak820-sync.timer" ] \
      || [ -e /etc/udev/rules.d/99-ajazz-ak820-pro.rules ]; then
    say "Migrating previous manual/unmanaged ak820ctl installation"
  fi
  if has_user_systemd; then
    systemctl --user disable --now ak820-sync.timer >/dev/null 2>&1 || true
  fi
  rm -f -- "$HOME/.local/bin/ak820ctl" "$HOME/.local/bin/ak820ctl-gui" \
    "$HOME/.local/bin/ak820-linux" 2>/dev/null || true
  rm -f -- "$HOME/.config/systemd/user/ak820-sync.service" \
    "$HOME/.config/systemd/user/ak820-sync.timer" 2>/dev/null || true
  if has_user_systemd; then
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  fi
  if [ -e /etc/udev/rules.d/99-ajazz-ak820-pro.rules ]; then
    run_root rm -f -- /etc/udev/rules.d/99-ajazz-ak820-pro.rules 2>/dev/null || true
  fi
}

package_installed() {
  case "$DISTRO_FAMILY" in
    arch) command -v pacman >/dev/null 2>&1 && pacman -Q "$ARCH_PKG" >/dev/null 2>&1 ;;
    debian) command -v dpkg >/dev/null 2>&1 && dpkg -s "$DEB_PKG" >/dev/null 2>&1 ;;
    fedora) command -v rpm >/dev/null 2>&1 && rpm -q "$RPM_PKG" >/dev/null 2>&1 ;;
    *) return 1 ;;
  esac
}

legacy_package_installed() {
  # Only consider the old package when the new ak820-linux package is absent.
  if package_installed; then return 1; fi
  case "$DISTRO_FAMILY" in
    arch) command -v pacman >/dev/null 2>&1 && pacman -Q "$OLD_ARCH_PKG" >/dev/null 2>&1 ;;
    debian) command -v dpkg >/dev/null 2>&1 && dpkg -s "$OLD_DEB_PKG" >/dev/null 2>&1 ;;
    fedora) command -v rpm >/dev/null 2>&1 && rpm -q "$OLD_RPM_PKG" >/dev/null 2>&1 ;;
    *) return 1 ;;
  esac
}

remove_legacy_package() {
  # Earlier releases shipped packages named ak820ctl; remove them before
  # installing ak820-linux so package managers do not leave duplicate files.
  say "Removing previous ak820ctl package (user configuration is preserved)"
  case "$DISTRO_FAMILY" in
    arch) run_root pacman -R --noconfirm "$OLD_ARCH_PKG" ;;
    debian) run_root apt-get remove -y "$OLD_DEB_PKG" ;;
    fedora) run_root dnf remove -y "$OLD_RPM_PKG" ;;
  esac
}

# ---------------- install methods ----------------
install_arch_package() {
  local pkg="$1"
  say "Installing $ARCH_PKG with pacman"
  run_root pacman -U --noconfirm "$pkg"
}

install_deb_package() {
  local pkg="$1"
  say "Installing $DEB_PKG with apt/dpkg"
  run_root apt-get update -qq
  run_root apt-get install -y "$pkg"
}

install_rpm_package() {
  local pkg="$1"
  say "Installing $RPM_PKG with dnf"
  run_root dnf install -y "$pkg"
}

refresh_desktop() {
  command -v update-desktop-database >/dev/null 2>&1 && run_root update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
  command -v gtk-update-icon-cache >/dev/null 2>&1 && run_root gtk-update-icon-cache -q -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
  if command -v kbuildsycoca6 >/dev/null 2>&1; then kbuildsycoca6 --noincremental >/dev/null 2>&1 || true; fi
}

post_install() {
  if command -v udevadm >/dev/null 2>&1; then
    run_root udevadm control --reload-rules >/dev/null 2>&1 || true
    run_root udevadm trigger --subsystem-match=hidraw >/dev/null 2>&1 || true
  fi
  if has_user_systemd; then
    say "Enabling and starting user timer $SERVICE_UNIT"
    systemctl --user daemon-reload >/dev/null 2>&1 || true
    systemctl --user enable "$SERVICE_UNIT" >/dev/null 2>&1 || true
    if systemctl --user restart "$SERVICE_UNIT" >/dev/null 2>&1; then
      ok "$SERVICE_UNIT is active"
    else
      warn "Could not start $SERVICE_UNIT automatically; run: systemctl --user enable --now $SERVICE_UNIT"
    fi
  else
    warn "No user systemd session detected; enable the timer after login: systemctl --user enable --now $SERVICE_UNIT"
  fi
  refresh_desktop
}

install_user_autostart() {
  # First-time installs start minimized in the system tray; the entry is
  # mirrored and can be disabled from the GUI Settings tab.
  if [ -e "$AUTOSTART_FILE" ]; then
    return 0
  fi
  mkdir -p "$AUTOSTART_DIR"
  if [ -r "$AUTOSTART_TEMPLATE" ]; then
    install -m 0644 "$AUTOSTART_TEMPLATE" "$AUTOSTART_FILE"
  else
    {
      printf '%s\n' '[Desktop Entry]'
      printf '%s\n' 'Type=Application'
      printf '%s\n' 'Version=1.0'
      printf '%s\n' 'Name=AK820-Linux'
      printf '%s\n' 'Comment=Ajazz AK820 Pro control panel and TFT clock sync'
      printf '%s\n' 'Exec=ak820-linux --minimized'
      printf '%s\n' 'Icon=ak820-linux'
      printf '%s\n' 'Terminal=false'
      printf '%s\n' 'Categories=Settings;HardwareSettings;Utility;'
      printf '%s\n' 'X-GNOME-Autostart-enabled=true'
    } > "$AUTOSTART_FILE"
    chmod 0644 "$AUTOSTART_FILE"
  fi
  ok "Autostart entry installed: $AUTOSTART_FILE (disable in Settings)"
}

verify_installed_version() {
  local cli gui
  cli="$(installed_version)"
  if [ -z "$cli" ]; then
    die "Could not query installed $APP_CMD version"
  elif [[ "$cli" != *"$VERSION"* ]]; then
    die "Installed version mismatch: got '$cli', expected version $VERSION"
  fi
  ok "Installed version verified: $cli"
  if command -v "$GUI_CMD" >/dev/null 2>&1; then
    gui="$("$GUI_CMD" "$VERSION_ARG" 2>/dev/null | head -n1 || true)"
    if [[ "$gui" != *"$VERSION"* ]]; then
      die "Installed GUI version mismatch: got '$gui', expected version $VERSION"
    fi
    ok "Installed GUI verified: $gui"
  else
    die "$GUI_CMD was not installed by the package"
  fi
}

do_install() {
  [ "$ARCH" = "x86_64" ] || die "Only x86_64 is currently published for $APP_NAME (detected $ARCH)"
  [ "$DISTRO_FAMILY" != "unknown" ] || die "Unsupported distribution '${DISTRO_ID}'. Supported: Arch/Garuda, Fedora, Debian/Ubuntu"
  prepare_release_metadata
  local old; old="$(installed_version)"
  if [ -n "$old" ]; then
    say "Existing installation detected: $old"
    say "Updating/installing $APP_NAME $VERSION (user configuration is preserved)"
  else
    say "No previous installation detected; installing $APP_NAME $VERSION"
  fi
  if legacy_package_installed; then remove_legacy_package; fi
  if ! package_installed; then legacy_cleanup; fi

  case "$DISTRO_FAMILY" in
    arch)
      local f; f="$TMP/$(arch_asset)"
      download_verified_asset "$(arch_asset)" "$f"
      install_arch_package "$f"
      ;;
    debian)
      local f; f="$TMP/$(deb_asset)"
      download_verified_asset "$(deb_asset)" "$f"
      install_deb_package "$f"
      ;;
    fedora)
      local f; f="$TMP/$(rpm_asset)"
      download_verified_asset "$(rpm_asset)" "$f"
      install_rpm_package "$f"
      ;;
  esac

  post_install
  if [ -z "$old" ]; then
    install_user_autostart
  fi
  verify_installed_version
  echo
  ok "$APP_NAME $VERSION installed."
  echo "  Website:   $SITE"
  echo "  Start the GUI: ak820-linux"
  echo "  Uninstall: curl -fsSL $SITE/install.sh | bash -s -- --uninstall"
}

do_uninstall() {
  confirm "Uninstall $APP_NAME (keep user configuration)?" || { say "Cancelled"; exit 0; }
  say "Removing $APP_NAME"
  if has_user_systemd; then
    systemctl --user disable --now "$SERVICE_UNIT" >/dev/null 2>&1 || true
    systemctl --user daemon-reload >/dev/null 2>&1 || true
  fi
  local removed=0
  local old_installed=0
  if package_installed; then
    case "$DISTRO_FAMILY" in
      arch) run_root pacman -R --noconfirm "$ARCH_PKG" ;;
      debian) run_root apt-get remove -y "$DEB_PKG" ;;
      fedora) run_root dnf remove -y "$RPM_PKG" ;;
    esac
    removed=1
  fi
  if legacy_package_installed; then
    remove_legacy_package
    old_installed=1
    removed=1
  fi
  # Clean up any remaining legacy manual files as well.
  rm -f -- "$HOME/.local/bin/ak820ctl" "$HOME/.local/bin/ak820ctl-gui" \
    "$HOME/.local/bin/ak820-linux" 2>/dev/null || true
  rm -f -- "$HOME/.config/systemd/user/ak820-sync.service" \
    "$HOME/.config/systemd/user/ak820-sync.timer" \
    "$AUTOSTART_FILE" 2>/dev/null || true
  if command -v udevadm >/dev/null 2>&1; then
    run_root udevadm control --reload-rules >/dev/null 2>&1 || true
  fi
  refresh_desktop
  if [ "$removed" -eq 0 ]; then
    warn "$APP_NAME was not installed by the package manager (legacy files cleaned up)"
  fi
  if [ "$PURGE" -eq 1 ]; then
    say "Removing user configuration (--purge)"
    rm -rf -- "${XDG_CONFIG_HOME:-$HOME/.config}/$CONFIG_DIR" \
      "${XDG_CONFIG_HOME:-$HOME/.config}/$LEGACY_CONFIG_DIR" 2>/dev/null || true
  else
    ok "User configuration was preserved (use --purge to delete ~/.config/$CONFIG_DIR)."
  fi
  if [ "$old_installed" -eq 1 ]; then
    ok "Legacy ak820ctl package removed."
  fi
  ok "$APP_NAME uninstalled."
}

if [ "$MODE" = "uninstall" ]; then
  do_uninstall
else
  do_install
fi
