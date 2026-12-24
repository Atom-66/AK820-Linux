# Changelog

All notable changes to `AK820-Linux` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.3.1] - 2026-12-24

### Fixed

- Replaced the logo pack with the corrected AK820-Linux package: the
  horizontal `logo.svg` / `logo-2304.png` lockups in every variant now show
  the `AK820-Linux` wordmark instead of the old `ak820ctl` name, and packaged
  app icons were re-synced from the supplied web icon set.

## [0.3.0] - 2026-12-24

### Added

- Official new logo pack under `assets/logo/` (white, black, on-dark and
  on-light symbol/logo/domain variants, web icons and social image).
- Native GUI window icon and top-bar brand mark from the new app icon;
  icons installed for 16/24/32/48/64/128/192/256/512 px plus scalable SVG.

### Changed

- Renamed the project and repository from `ak820ctl` to **AK820-Linux**
  (`https://github.com/Atom-66/AK820-Linux`), following the LX-Hub-Next
  display-name convention; the GUI binary is now `ak820-linux`, while the
  lightweight `ak820ctl` CLI keeps its name for `systemd` and udev
  compatibility.
- Desktop entry is `ak820-linux.desktop` (`Name=AK820-Linux`,
  `Exec=ak820-linux`, `Icon=ak820-linux`); package names and release assets
  are `ak820-linux*` across Arch, Fedora, Debian and the generic tarball,
  migrating installed `ak820ctl` packages.
- Shared profile now lives at `~/.config/ak820-linux/config.toml` with
  `AK820LINUX_CONFIG` (legacy `AK820LINUX_CONFIG` still accepted); existing
  `~/.config/ak820-linux/config.toml` profiles are migrated automatically.
- Windows, systemd user units, README, website and package metadata updated
  to the AK820-Linux branding.

## [0.2.3] - 2026-12-24

### Fixed

- The official installer now exits 0 after `--uninstall` / `--purge`; its EXIT trap
  no longer propagates a failed empty temp-dir check as the script status.

## [0.2.2] - 2026-12-24

### Fixed

- Declare the full set of X11 runtime libraries (libxcursor, libxi, libxrandr,
  libxinerama) in the Arch, Debian and Fedora packages so the native GUI starts
  on minimal installs, not only on full desktop systems.

## [0.2.1] - 2026-12-24

### Fixed

- Release packaging includes every installed hicolor icon size (48/128/256/512)
  in the Fedora RPM file list, unblocking the first published stable release.

## [0.2.0] - 2026-12-24

### Added

- Official one-command installer at `https://ak820.atomicmc.pl/install.sh`
  with Ed25519-signed `SHA256SUMS`, SHA-256 verification, native Arch
  `.pkg.tar.zst`, Fedora `.rpm` and Debian `.deb` packages, generic Linux
  tarball, `--uninstall` / `--purge`, idempotent upgrades and preserved user
  configuration. GitHub Actions CI + tag-triggered Release workflow publish
  all assets automatically; static bilingual website with one-command copy
  button and manual package links.
- Shared profile file `~/.config/ak820-linux/config.toml` (`time_sync`,
  `rgb_mode`, `rgb_color`, `rgb_color_mode`, `brightness`, `speed`,
  `direction`, `[tft]` slot/last image, local `[keymaps]`) with validation
  and atomic save; overridable via `--config` or `AK820LINUX_CONFIG`.
- `ak820ctl apply` subcommand applying the saved profile or falling back to
  TFT clock sync when no profile exists.
- Optional native GUI `ak820-linux` behind the `gui` Cargo feature
  (`egui`/`eframe`), sharing protocol, device and config code with the CLI:
  status/dashboard with device details, time sync, systemd timer state and
  dry-run frames; RGB effects/color/brightness/speed; TFT clock and image
  preview with upload explicitly blocked pending protocol verification;
  75% key layout grid with local mapping editor; settings tab to toggle
  `ak820-sync.timer` and apply the profile at startup. Process exits fully
  when the window is closed.
- `systemd/ak820-sync.service` (`Type=oneshot`) and
  `systemd/ak820-sync.timer` (`OnStartupSec=5s`, `OnUnitActiveSec=1h`,
  `Persistent=true`) for zero-daemon background sync; the packaged service
  runs `/usr/bin/ak820ctl apply`, and the package also ships a user preset
  enabling the timer.
- udev rule now also emits `TAG+="systemd"` and
  `ENV{SYSTEMD_USER_WANTS}+="ak820-sync.service"` to sync on keyboard
  plug-in.
- Unit tests for config parsing/saving/validation, profile frame assembly
  and arbitrary lighting sequences.

### Changed

- Crate split into a library plus CLI (`ak820ctl`) and GUI (`ak820-linux`) binaries;
  the CLI build pulls no GUI dependencies.
- Release profile now uses `opt-level = "s"`, `lto = true`,
  `codegen-units = 1`, `strip = true`.
- `light_payload`/`lighting_sequence` builders generalized to arbitrary
  mode, colour mode, brightness, speed and direction.

## [0.1.2] - 2026-12-24

### Fixed

- Sending now performs the vendor `GET_FEATURE` read-back handshake (35 ms
  pause, 65-byte feature read) after command reports `0x18`, `0x13`, `0x28`,
  `0x02` and the RTC payload. Without the handshake the keyboard accepted
  writes (`HIDIOCSFEATURE` returned 0) but silently ignored the commands;
  the lighting payload and `0xF0` save remain write-only. Documented in
  `PROTOCOL.md`.

## [0.1.1] - 2026-12-24

### Fixed

- udev rule now invokes the `uaccess` builtin explicitly: `99-*.rules` run
  after `73-seat-late.rules`, so `TAG+="uaccess"` alone never applied the
  logind ACL and `/dev/hidraw9` stayed root-only. README documents the
  reload/trigger commands and an ACL fallback.

## [0.1.0] - 2026-12-23

### Added

- Initial Rust CLI for the Ajazz AK820 Pro HID protocol.
- `info` command listing matching HID interfaces and the selected control
  collection.
- `time-sync` command building the TFT clock transaction.
- `rgb <hex>` command building the static backlight transaction.
- Global `--dry-run` flag printing raw 65-byte hex feature reports.
- Clean-room HID protocol specification (`PROTOCOL.md`).
- udev rule for unprivileged hidraw access (`udev/99-ajazz-ak820-pro.rules`).
- Unit tests for wire-framing, lighting and clock payload builders.

[0.3.1]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.3.1
[0.3.0]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.3.0
[0.1.0]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.1.0
