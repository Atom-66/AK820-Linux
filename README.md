<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/logo/na-ciemne/logo.svg">
  <source media="(prefers-color-scheme: light)" srcset="assets/logo/na-jasne/logo.svg">
  <img src="assets/logo/na-jasne/logo.svg" width="420" alt="AK820-Linux logo">
</picture>

# AK820-Linux

**A native Linux desktop app (GUI + lightweight CLI) for the Ajazz AK820 Pro keyboard.**

[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)
[![Website](https://img.shields.io/badge/website-ak820.atomcode.pl-21d5c7.svg)](https://ak820.atomcode.pl/)

</div>

Small Linux native GUI **and** lightweight CLI for the **Ajazz AK820 Pro**
(Sonix, `0C45:8009` / `0C45:800A` / dongle `0C45:FDFD`). It talks to the
keyboard's vendor HID feature reports and provides:

* `ak820-linux` — native egui/eframe GUI (`--features gui`) in the style of
  the official Ajazz software: dark graphite palette with orange accent, left
  sidebar, dashboard cards, live RGB keyboard preview, TFT image/GIF 1:1
  preview, keymap/macro editor, profiles, system tray, autostart and verified
  in-app updates. Shares protocol and config code with the CLI.
* `ak820ctl` — tiny CLI (no GUI dependencies):
  * `info` — list detected AK820 Pro HID interfaces and the selected control
    collection,
  * `time-sync` — set the TFT screen clock to local system time,
  * `rgb <hex>` — set a static backlight colour,
  * `win-lock on|off` — send the captured Windows-key lock transaction
    (`0x18` → `0x17` → data → `0x02`),
  * `macro-send` — send the captured macro-write template
    (`F6 down 26 ms + F6 up 0 ms`, Repeat=1; 11 frames),
  * `keymap-send` — send the captured keymap table write template
    (assign macro to F6; 13 frames including `0xF0`),
  * `power-settings --sleep 1|5 --key-response 1..5` — send the captured
    Sleep Time + Key Response Time transaction (4 frames),
  * `per-key KEY=RRGGBB ...` — send the captured real-time per-key RGB table
    (`0x20` → 8×64 B → `0x02`, 128 records),
  * `tft-upload <png|gif> --slot N` — upload a PNG/GIF to the TFT screen
    (`0x72` → 4097-byte screen reports → `0x02`),
  * `apply` — apply the saved profile (`~/.config/ak820-linux/config.toml`),
    falling back to time sync only when no profile exists,
  * `--dry-run` — print the raw 65-byte hex frames without touching the device.
* `systemd/ak820-sync.{service,timer}` — oneshot user units, no background
  daemon: one-shot sync at login and on keyboard plug-in via udev (no
  repeating schedule; the keyboard RTC keeps time on its own). HID writes
  are serialized with the GUI and other CLI runs through per-user `flock`
  locks in `$XDG_RUNTIME_DIR/ak820-linux/`; the startup sync is skipped while
  the GUI is running and duplicate udev/timer starts within 10 s are
  debounced.

Website: <https://ak820.atomcode.pl> · Protocol:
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

The official installer is served at <https://ak820.atomcode.pl/install.sh>:

```sh
curl -fsSL https://ak820.atomcode.pl/install.sh | bash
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
curl -fsSL https://ak820.atomcode.pl/install.sh | bash -s -- --uninstall

# Uninstall and remove ~/.config/ak820-linux (and legacy ~/.config/ak820ctl)
curl -fsSL https://ak820.atomcode.pl/install.sh | bash -s -- --uninstall --purge
```

Read the script first if you prefer: `curl -fsSL
https://ak820.atomcode.pl/install.sh | less` or [install.sh](install.sh).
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

The rule also asks the user systemd manager to start `ak820-sync.service` on
real attach events (`ACTION=="add"`, `TAG+="systemd"`,
`ENV{SYSTEMD_USER_WANTS}+="ak820-sync.service"`), so the TFT clock is
refreshed right after plugging in without any resident process. The uaccess
ACL lines still run for every non-remove event, so `udevadm trigger
--action=change` refreshes existing nodes without queueing extra syncs.

`ak820ctl` waits up to 5 s for a newly created hidraw node to become
openable (enumeration and logind ACL) instead of failing the first attempt
right after login or plug-in.

If access is still denied (for example over SSH without a logind seat), use
the temporary fallback until the next replug:

```sh
sudo setfacl -m "u:$USER:rw" /dev/hidraw9
```

or install the rule as `/etc/udev/rules.d/70-ajazz-ak820-pro.rules` so the
standard seat rules apply the tag. Check with `getfacl /dev/hidraw9`.

## Low-resource background sync (`systemd --user`)

The installer enables and starts the startup timer automatically. The timer
and service are transient oneshot units: no process stays in memory between
runs, and the TFT clock is synchronized once at session start and whenever the
keyboard is plugged in via udev. The keyboard's own RTC keeps counting time
after that first sync, so no repeating schedule is needed.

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

Timer schedule: a single `OnStartupSec=5s` (5 s after the timer starts at
login), with no recurring trigger. The packaged service runs
`/usr/bin/ak820ctl apply`, udev starts the same oneshot service on plug-in,
and the package ships a user preset enabling the timer for the startup sync.

### Coordination with the GUI and multiple starts

* `$XDG_RUNTIME_DIR/ak820-linux/hid.lock` — exclusive `flock` around every
  HID write sequence (`ak820ctl` commands, GUI transmissions and each
  live-preview poll step). Only one process talks to the control collection
  at a time; the lock is released by the kernel if a process dies.
* `$XDG_RUNTIME_DIR/ak820-linux/gui.lock` — held by the GUI for its whole
  lifetime. `ak820ctl apply` (the startup sync unit) detects it, prints
  `AK820-Linux GUI is running and owns the keyboard; skipping startup sync`
  and exits `0`; a second GUI launch exits immediately instead of opening the
  keyboard twice.
* `$XDG_RUNTIME_DIR/ak820-linux/sync.stamp` — written after a successful
  startup sync; repeated `apply` starts within 10 s (one `add` event per
  hidraw collection plus the startup timer) skip cleanly. Force a run with
  `AK820_FORCE_SYNC=1 ak820ctl apply`. Set `AK820_LOCK_DIR` to relocate the
  lock directory (tests).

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
last_image = ""           # remembered GUI image/GIF path

[keymaps]
# CapsLock = "Esc"        # local mapping unless the confirmed F6 template is sent
```

Invalid values are rejected with a field-by-field error; the GUI also shows
a preview of the serialized TOML.

GUI-only data lives next to it under `~/.config/ak820-linux/`:

* `app.json` — tray/autostart/update preferences, local hardware settings
  (Win lock is sent as confirmed HID; sleep/backlight/debounce/polling stay
  local), RGB preview correction and the active profile name,
* `profiles/<name>.json` — the active profile's full editable data: shared
  `config.toml` fields plus keymaps (Base/Fn), macros, per-key colours and TFT
  clock style. The active profile is mirrored into `config.toml` so `ak820ctl`
  and systemd keep working.

## CLI usage

Always preview the frames first:

```sh
ak820ctl --dry-run time-sync
ak820ctl --dry-run rgb '#ff8000'
ak820ctl --dry-run rgb 00ff80 --brightness 4 --speed 2
ak820ctl --dry-run win-lock on
ak820ctl --dry-run macro-send
ak820ctl --dry-run keymap-send
ak820ctl --dry-run power-settings --sleep 5 --key-response 2
ak820ctl --dry-run per-key esc=#ff0000 a=#00ff00
ak820ctl --dry-run tft-upload image.gif --slot 3
ak820ctl --dry-run apply
```

Then send them:

```sh
ak820ctl info
ak820ctl time-sync
ak820ctl rgb '#ff8000'
ak820ctl win-lock on
ak820ctl macro-send
ak820ctl keymap-send
ak820ctl power-settings --sleep 5 --key-response 2
ak820ctl per-key esc=#ff0000 a=#00ff00
ak820ctl tft-upload image.gif --slot 3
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
* `win-lock on|off` — captured Win lock transaction (`0x18` → `0x17` with
  value in data `payload[4]` → `0x02`),
* `macro-send` — exact captured 11-frame macro write template
  (`0x19` → `0x15` → `90 01` → 5 zero blocks → data → `AA 55` → `0x02`),
* `keymap-send` — exact captured 13-frame keymap table write template
  (`0x18` → `0x11` with `payload[8]=0x09` → 8×64 B → `AA 55` → `0x02` → `0xF0`),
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
ak820-linux            # normal window
ak820-linux --minimized  # start hidden in the system tray (alias: --tray)
```

The UI is a modern dark **Studio** design system: graphite surfaces
(`#121418` / `#16191f` / `#1a1d24`), amber primary accents (`#d96b00`) with
white text, green/red status colours, consistent cards, typography and the
original-colour logo. The interface is available in the two original keyboard
languages — **English** and **Simplified Chinese (简体中文)** — with no Polish
UI strings. A fixed sidebar switches between eight tabs, with a context topbar
for device/connection status, profiles, save state and **Apply to keyboard**:

* **Overview** — device card (`Ajazz AK820 Pro`, connection status, active
  profile, TFT slot), quick actions (sync clock, profile, brightness/mode)
  and the `ak820-sync.timer` status pill; technical tables live in
  Diagnostics,
* **Lighting** — live visual keyboard preview matching the physical 75%
  exploded layout (top row `Esc | F1–F4 | F5–F8 | F9–F12 | Del | Knob` with
  gaps; 0.25u gap below the F-row; standalone round knob aligned to the
  `Home`/`PgUp`/`PgDn` column; 0.5u bezel gap with `C/W/B` indicator LEDs;
  `Up` above `Down`, TFT tile right of `Up` / above `Right` in the
  navigation column; arrow cluster separated from right `Ctrl`), reacting to
  effect (all 20 modes), colour picker/HEX, colour mode, brightness, speed and
  direction, with optional R/G/B white-balance gain and gamma correction (raw
  vs corrected switch). Preview axes come from key geometry: static is
  motionless for both single colour and rainbow (rainbow columns left→right),
  single strictly uses only the selected colour, rainbow uses the multi-colour
  palette; falling uses rows, scrolling/rolling use columns, outward/ripples
  use radial distance. Lighting Direction arrows (◀/▶ or ▲/▼) appear only for
  the five captured modes (scrolling, rolling, rotating, flowing, tilt) and
  reverse the motion. Reactive modes (`single-on`, `explode`, `launch`, `ripples`)
  fire a pulse when a key is clicked on the preview or run a periodic demo
  from the centre `G`/`H` keys. When the keyboard is connected (also in
  `--dry-run`, which only blocks writes), colours are synchronized live from
  brief `04 F5` query transaction (SET `04 F5` with `payload[8] = 9` → ACK
  drain → nine 65-byte `GET_FEATURE` colour blocks → SET `04 02` commit + ACK;
  65-byte Windows report `00` + 16 × `[index, R, G, B]`, or 64-byte payload
  variant). It runs ~6–8 cycles/s on the control collection `0xFF13`; 81 key
  LEDs are mapped 1:1 from the vendor 75% layout and extra live address `0x6E`
  is not a key. Passive GET_FEATURE without `04 F5` returns only echoes/zeros.
  Live device colours take precedence verbatim for every
  effect mode and are never replaced by per-key overrides or WB/gamma
  correction. While a connected keyboard's first complete table is pending,
  the preview stays unlit and shows `Waiting for live GET_FEATURE`; it never
  displays simulated colours. Only with no device/dry-run offline does the UI
  simulate the effect palettes, clearly badged `OFFLINE FALLBACK`.
  Single color is disabled for `06_colourful` and `08_spectrum`
  (`NO_SINGLE_SUPPORT`).
* **Per-Key RGB** — dedicated interactive 75% keyboard editor with group
  selection (all, deselect, WASD, arrows, number row, F1–F12, modifiers),
  click/drag painting, eraser, fill selected, clear, 2D HSV picker with hue
  strip, R/G/B and HEX fields, presets and recent colours; **Send to keyboard**
  sends the captured `0x20` → 8×64 B → `0x02` table.
* **TFT Screen** — 3-column editor modelled on the original Windows
  application: left 1:1 preview with frame counter and New / Import / Delete;
  centre large canvas with Edit / Preview, grid toggle, frame timeline with
  thumbnails and per-frame ms (drag-and-drop reorder, `+`, Duplicate, trash),
  compact icon-only tool strip (pencil, eraser, fill, undo/redo, clear) and a
  text tool hidden under `T`; right colour picker (2D saturation/value square,
  hue strip, R/G/B fields, quick swatches) plus Sync time, Export GIF and
  Send to screen using the captured `0x72` + 4097-byte screen reports
  transaction. Image options (Fit/Crop/Stretch, FPS, brightness, contrast,
  frame limit) live in a collapsible section,
* **Keys & Macros** — interactive 75% layout (TFT lower-right, Knob top
  right) with Base/Fn layers; select a key then assign via physical key/combo
  recording or the searchable categorised picker (Basic, Function, Numpad,
  Multimedia, Mouse, System / Combos, Macros, Disable key);
  restore a single key or the whole keyboard; manage macros
  (create/rename/duplicate/delete, playback mode once/hold/loop, key down/up
  events with delays, recording, import/export). The captured F6 macro
  template (`F6 down 26 ms + F6 up 0 ms`, Once) and its F6 keymap assignment
  can be sent to the keyboard from the editor; arbitrary remaps/macros stay in
  the local profile JSON until their encoding is captured,
* **Settings** — profiles (add/switch, JSON/TOML import/export), autostart
  (`~/.config/autostart/ak820-linux.desktop`: **Start with system** creates or
  removes it, **Start minimized to tray** adds or removes `--minimized` in its
  `Exec=` and rewrites the entry immediately),
  close-to-tray, automatic TFT clock sync on app startup, hardware settings:
  Win lock sends the captured `0x18`/`0x17`/`0x02` transaction immediately;
  Sleep Time and Key Response Time send the captured `0x18`/`0x17`/data/`0x02`
  pair; application UI language English/中文 (confirmed zero HID traffic),
  backlight timeout and polling rate (absent in the Ajazz app) stay local
  labelled local-only; single Dry-run toggle and TOML preview; internal paths
  and protocol descriptions stay out of the main view,
* **Diagnostics** — HID interface table `/dev/hidraw*` with standard radio
  selection, raw `systemd --user` timer/service status, enable/disable timer,
  dry-run toggle, version badge, readable boxed hex frame preview (time sync /
  lighting / per-key RGB) with copy report/frames,
* **About** — version/about, GitHub Releases updates:
  optional background check, "Sprawdź teraz", release changelog rendered as
  clean text (Markdown `#`, fences, `**` and links stripped), detected install
  method, **Update** (SHA-256 + Ed25519 `SHA256SUMS.sig` verification,
  native package via `pkexec` / atomic binary or AppImage replacement / local
  verified fallback) and restart prompt.

System tray (StatusNotifierItem via `ksni`): closing the window hides it to
the tray by default (`close_to_tray`); left click restores/hides, right click
opens **Open AK820-Linux**, **Active profile** submenu, **Sync time now** and
**Quit** (localized EN/ZH). `Ctrl+Q` or tray **Quit** really exits. When no
tray/DBus is available the app still runs normally.

`sync_clock_on_start` (default ON) sends the current time to the keyboard right
after the GUI starts. `--minimized` (alias `--tray`) starts the app hidden in
the tray while holding `$XDG_RUNTIME_DIR/ak820-linux/gui.lock`, so
`ak820-sync.service` skips its run and the GUI performs the startup clock sync
itself. First-time installs create a default
`~/.config/autostart/ak820-linux.desktop` with `Exec=ak820-linux --minimized`
(disable or change it in Settings; upgrades preserve your existing choice).
Runtime update signature verification uses the `openssl`
command.

## Pending HID frames to capture

`PROTOCOL.md` §7 documents the frames confirmed from the vendor application
(Beta 1.0.0.5) on a wired `0C45:8009`: macro write (`0x19`/`0x15`), keymap
table write (`0x11`), Win lock (`0x17`), per-key RGB table (`0x20` → 8×64 B →
`0x02`, §7.4/§7.9), TFT PNG/GIF upload (`0x72` + 4097-byte output reports on
`0xFF68`, §7.8), Sleep Time / Key Response Time (`0x17` data frame, §7.7) and
the five Lighting Direction bytes (§3/§7.10), plus measured report gaps and
the `GET_FEATURE` ACK (`payload[3] = 0x01`) and live colour polling (`04 F5`
query + 9 × 64-byte colour blocks → `04 02`, 81 key LEDs). These confirmed frames are wired
in both CLI and GUI; hardware transmission of the newer ones still needs
validation on a physical keyboard. The following stay marked **Wymaga
potwierdzenia ramki HID** (or local only):

* arbitrary key remapping beyond the captured keymap table shape and F6
  assignment (`0x11`, `0x23`, `0x27`), including Base/Fn layer encoding,
* arbitrary macro storage beyond the captured F6 down/up template,
* Sleep Time options `No Sleep` and `30 min` / Key Response levels `3`–`5`
  share the captured `0x17` data fields but were not individually observed,
* backlight timeout (no captured frame; polling rate does not exist in the
  vendor application),
* TFT menu language (confirmed application-UI-only, zero HID traffic) and
  TFT clock style/menu selection (not present in Beta 1.0.0.5).

Capture candidates with Wireshark/usbmon while changing each option in the
vendor Windows application, then document the exact frames in `PROTOCOL.md`
before wiring them up.

## Notes

* Each frame is sent with a 35 ms delay (`cmd_delaytime` in the vendor
  layout), matching the vendor application; captured host→device gaps were
  37–105 ms. Command frames (`0x18`, `0x13`, `0x28`, `0x02`, RTC payload) are
  followed by a 35 ms pause and a `GET_FEATURE` read-back handshake — without
  it the keyboard accepts the write but ignores the command. The captured
  read-back echoes the buffer with ACK `payload[3] = 0x01`.
* The clock payload uses local time; weekday is `0 = Sunday`.
* TFT image upload format is described in `PROTOCOL.md` §5/§7.8; the GUI and
  CLI build and send the 4097-byte screen reports, verify the first frames with
  `--dry-run` before sending to hardware.
* Keymap and macro upload opcodes are not documented in `PROTOCOL.md`; edits
  are profile-only until verified.
* The GUI bundles a Noto Sans SC subset
  (`assets/fonts/ak820-cjk-subset.otf`, SIL OFL 1.1, license alongside) with
  all 461 glyphs used by the Simplified Chinese UI, so the `中文` language
  option renders without system CJK fonts.
* If `cargo build` cannot find `libudev`, install the development package
  listed above.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE). Bundled Noto Sans SC subset is
licensed under SIL OFL 1.1 (`assets/fonts/OFL-NotoSansSC.txt`).
