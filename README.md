<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/na-ciemne/logo.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/logo/na-jasne/logo.svg">
  <img src="assets/logo/na-jasne/logo.svg" width="420" alt="AK820-Linux logo">
</picture>

# AK820-Linux

**A native Linux desktop app (GUI + lightweight CLI) for the Ajazz AK820 Pro keyboard.**

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Website](https://img.shields.io/badge/website-ak820.atomicmc.pl-21d5c7.svg)](https://ak820.atomicmc.pl/)

</div>

Small Linux native GUI **and** lightweight CLI for the **Ajazz AK820 Pro**
(Sonix, `0C45:8009` / `0C45:800A` / dongle `0C45:FDFD`). It talks to the
keyboard's vendor HID feature reports and provides:

* `ak820-linux` — native egui/eframe GUI (`--features gui`), launched on
  demand and exiting completely when the window is closed. It shares
  protocol and config code with the CLI.
* `ak820ctl` — tiny CLI (no GUI dependencies):
  * `info` — list detected AK820 Pro HID interfaces and the selected control
    collection,
  * `time-sync` — set the TFT screen clock to local system time,
  * `rgb <hex>` — set a static backlight colour,
  * `apply` — apply the saved profile (`~/.config/ak820-linux/config.toml`),
    falling back to time sync only when no profile exists,
  * `--dry-run` — print the raw 65-byte hex frames without touching the device.
* `systemd/ak820-sync.{service,timer}` — oneshot user units, no background
  daemon: run at login, hourly, and on keyboard plug-in via udev.

Website: <https://ak820.atomicmc.pl> · Protocol:
[PROTOCOL.md](PROTOCOL.md). Frames were reconstructed from static analysis of
the vendor Windows installer; no vendor binaries or assets are part of this
repository. Verified on a wired Ajazz AK820 Pro (`0C45:8009`, usage page
`0xFF13`): `time-sync` and static `rgb` work on a real keyboard. Use
`--dry-run` first on other firmware revisions.

Brand assets live in [`assets/logo/`](assets/logo): white/black and
on-dark/on-light symbol, horizontal logo and domain wordmark variants, web
icons and the social preview image; packaged app icons are generated from the
web icon set and installed under the `ak820-linux` icon name.

## Install (one command)

The official installer is served at <https://ak820.atomicmc.pl/install.sh>:

```sh
curl -fsSL https://ak820.atomicmc.pl/install.sh | bash
```

It resolves the latest stable GitHub Release, verifies the Ed25519 signature
over `SHA256SUMS` with the embedded public key and the SHA-256 of your
distro's package, then installs the native package:

* Arch / Garuda / CachyOS / EndeavourOS / Manjaro — `.pkg.tar.zst` via `pacman`,
* Fedora — `.rpm` via `dnf`,
* Debian / Ubuntu — `.deb` via `apt`.

The package installs `/usr/bin/ak820ctl`, `/usr/bin/ak820-linux`, the udev
rule, the systemd user units, the `ak820-linux.desktop` entry and the
`ak820-linux` icon set. Upgrades from earlier `ak820ctl` packages remove the
old package cleanly. The installer enables and starts `ak820-sync.timer` for
your user, reloads udev and verifies the installed versions. Re-running the
same command updates safely and keeps `~/.config/ak820-linux`.

```sh
# Uninstall (keeps ~/.config/ak820-linux)
curl -fsSL https://ak820.atomicmc.pl/install.sh | bash -s -- --uninstall

# Uninstall and remove ~/.config/ak820-linux (and legacy ~/.config/ak820ctl)
curl -fsSL https://ak820.atomicmc.pl/install.sh | bash -s -- --uninstall --purge
```

Read the script first if you prefer: `curl -fsSL
https://ak820.atomicmc.pl/install.sh | less` or [install.sh](install.sh).
Manual packages are attached to every stable
[GitHub Release](https://github.com/Atom-66/AK820-Linux/releases):
`ak820-linux-<ver>-1-x86_64.pkg.tar.zst`, `ak820-linux_<ver>_amd64.deb`,
`ak820-linux-<ver>-1.x86_64.rpm`, `ak820-linux-<ver>-x86_64-linux.tar.gz`,
`ak820-linux-<ver>-src.tar.gz`, `SHA256SUMS` and `SHA256SUMS.sig`.

## Build and test

Dependencies: Rust (stable), `pkg-config` and the `libudev` development
headers (used by the bundled static `hidapi` hidraw backend). The GUI build
additionally needs a working OpenGL/X11 or Wayland session at runtime.

```sh
# Arch / Garuda: pkgconf and systemd-libs provide pkg-config and libudev
sudo pacman -S --needed pkgconf systemd-libs

# Debian / Ubuntu
sudo apt install build-essential pkg-config libudev-dev

cargo test

# Ultra-light CLI only (default features, no eframe/egui dependencies)
cargo build --release

# CLI + native GUI
cargo build --release --features gui
```

Binaries: `target/release/ak820ctl` and, with `--features gui`,
`target/release/ak820-linux`. The release profile uses
`opt-level = "s"`, `lto = true`, `codegen-units = 1` and `strip = true`.

For a developer build run `cargo run -- ...` or `cargo run --features gui
--bin ak820-linux`. Package assets can be assembled locally with
`scripts/package-linux.sh <version> <out-dir>`; distro recipes live in
`packaging/arch/PKGBUILD`, `packaging/fedora/ak820-linux.spec` and
`packaging/debian/control`.

## udev rule and access without sudo

The package installs `99-ajazz-ak820-pro.rules` into
`/usr/lib/udev/rules.d/`. To install it manually from this repository:

```sh
sudo install -m 0644 udev/99-ajazz-ak820-pro.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger --action=change --subsystem-match=hidraw
```

Replug the keyboard (or wake the 2.4 GHz dongle). The rule matches `hidraw`
nodes for `0c45:8009`, `0c45:800a` and `0c45:fdfd` and grants access to the
logged-in user through logind's `uaccess` ACL. The builtin is invoked
explicitly because `99-*` rules run after `73-seat-late.rules`, which
normally applies `TAG+="uaccess"`.

The rule also asks the user systemd manager to start `ak820-sync.service`
when the keyboard is connected (`TAG+="systemd"`,
`ENV{SYSTEMD_USER_WANTS}+="ak820-sync.service"`), so the TFT clock is
refreshed right after plugging in without any resident process.

If access is still denied (for example over SSH without a logind seat), use
the temporary fallback until the next replug:

```sh
sudo setfacl -m "u:$USER:rw" /dev/hidraw9
```

or install the rule as `/etc/udev/rules.d/70-ajazz-ak820-pro.rules` so the
standard seat rules apply the tag. Check with `getfacl /dev/hidraw9`.

## Low-resource background sync (`systemd --user`)

The installer enables the timer automatically. The timer is transient:
systemd starts a `Type=oneshot` service and no process stays in memory
between runs.

```sh
systemctl --user list-timers ak820-sync.timer
systemctl --user status ak820-sync.timer
journalctl --user -u ak820-sync.service -n 20
```

Manual enable (if units were installed into `~/.config/systemd/user/`):

```sh
systemctl --user daemon-reload
systemctl --user enable --now ak820-sync.timer
```

Timer schedule: `OnStartupSec=5s` (5 s after the timer starts at login),
`OnUnitActiveSec=1h` (hourly to counter TFT clock drift after suspend/resume),
`Persistent=true`. The packaged service runs `/usr/bin/ak820ctl apply`, and
the package ships a user preset enabling the timer.

## Profile (`~/.config/ak820-linux/config.toml`)

Shared by `ak820ctl apply`, the systemd service and the GUI. Override the
path with global `--config <PATH>` on the CLI or `AK820LINUX_CONFIG` env var
(the legacy `AK820CTL_CONFIG` variable is still accepted). On first load an
existing `~/.config/ak820ctl/config.toml` profile is migrated automatically
to the new location. `ak820ctl apply` runs time sync only when the file does
not exist yet; otherwise it validates and applies the profile.

```toml
time_sync = true
rgb_mode = 1              # effect ID 0..=19, 1 = static
rgb_color = "#ff8000"     # #RRGGBB
rgb_color_mode = 0        # 0 = single colour, 1 = rainbow
brightness = 5            # 0..=5
speed = 3                 # 0..=5
direction = 0             # 0..=3

[tft]
slot = 1                  # 1..=140
last_image = ""           # remembered GUI image/GIF path (upload pending)

[keymaps]
# CapsLock = "Esc"        # local placeholder, not sent to the keyboard yet
```

Invalid values are rejected with a field-by-field error; the GUI also shows
a preview of the serialized TOML.

## CLI usage

Always preview the frames first:

```sh
ak820ctl --dry-run time-sync
ak820ctl --dry-run rgb '#ff8000'
ak820ctl --dry-run rgb 00ff80 --brightness 4 --speed 2
ak820ctl --dry-run apply
```

Then send them:

```sh
ak820ctl info
ak820ctl time-sync
ak820ctl rgb '#ff8000'
ak820ctl apply
```

Options:

* global `--dry-run` — print frames as hex (65 bytes per report) and exit,
* global `--device /dev/hidrawN` — force a specific hidraw node,
* global `--config PATH` — profile path override,
* `time-sync --slot N` — 1-based screen slot to update (default `1`),
* `rgb <RRGGBB|#RRGGBB> [--brightness 0..5] [--speed 0..5] [--direction 0..3]`
  — static colour mode (effect ID `1`), defaults brightness `5`, speed `3`,
  direction `0`,
* `apply` — apply the saved profile (`time_sync` clock frame plus the
  configured lighting effect); without a profile only time sync is sent.

`info` prints all matching HID collections, for example:

```
Found 3 Ajazz AK820 Pro HID interface(s):
* /dev/hidraw3  vid=0c45 pid=8009  usage_page=0xff13 usage=0x0001  iface=2  product=AK820
  /dev/hidraw4  vid=0c45 pid=8009  usage_page=0xff68 usage=0x0001  iface=3  product=AK820
  /dev/hidraw1  vid=0c45 pid=8009  usage_page=0x0001 usage=0x0006  iface=0  product=AK820
```

The `*` marks the control interface that will receive feature reports.

## Native GUI (`ak820-linux`)

Start it from the application menu or terminal:

```sh
ak820-linux
```

Closing the window ends the process and frees all memory; there is no tray
icon or background daemon. Tabs:

* **Status** — detected HID interfaces (VID:PID, interface, usage page),
  "Synchronizuj czas teraz", `systemd --user` timer/service state and the
  global **Dry-run** switch,
* **Podświetlenie** — effect selector (0..=19 from `rgb-keyboard.xml`),
  colour picker/HEX field, colour mode, brightness/speed/direction sliders,
  "Zastosuj i zapisz",
* **Ekranik TFT** — clock slot and sync, image/GIF path with first-frame
  preview; upload is intentionally disabled with the status
  "W trakcie weryfikacji protokołu" because the screen transfer path is not
  yet hardware-verified (no unknown frames are sent),
* **Klawisze** — 75% layout grid (82 keys + knob) showing profile mappings;
  editing saves to the local profile only until the remapping protocol is
  documented and verified,
* **Ustawienia** — enable/disable `ak820-sync.timer` via
  `systemctl --user`, config path, "Zastosuj profil przy starcie", TOML
  preview.

## Notes

* Each frame is sent with a 35 ms delay (`cmd_delaytime` in the vendor
  layout), matching the vendor application. Command frames (`0x18`, `0x13`,
  `0x28`, `0x02`, RTC payload) are followed by a 35 ms pause and a
  `GET_FEATURE` read-back handshake — without it the keyboard accepts the
  write but ignores the command.
* The clock payload uses local time; weekday is `0 = Sunday`.
* TFT image upload format is described in `PROTOCOL.md` §5 but not enabled
  in CLI or GUI yet (pending hardware verification).
* Keymap upload opcodes (`0x11`, `0x23`, `0x27`) are not documented in
  `PROTOCOL.md`; the GUI key grid is profile-only.
* If `cargo build` cannot find `libudev`, install the development package
  listed above.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).
