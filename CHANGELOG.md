# Changelog

All notable changes to `ak820ctl` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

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

[0.1.0]: https://github.com/Atom-66/ak820ctl/releases/tag/v0.1.0
