# ak820ctl

Small Linux CLI for the **Ajazz AK820 Pro** (Sonix, `0C45:8009` /
`0C45:800A` / dongle `0C45:FDFD`). It talks to the keyboard's vendor HID
feature reports and provides:

* `info` — list detected AK820 Pro HID interfaces and the selected control
  collection,
* `time-sync` — set the TFT screen clock to local system time,
* `rgb <hex>` — set a static backlight colour,
* `--dry-run` — print the raw 65-byte hex frames without touching the device.

The protocol is documented in [PROTOCOL.md](PROTOCOL.md). The frames were
reconstructed from static analysis of the vendor Windows installer; no
vendor binaries or assets are part of this repository. Verified on a wired
Ajazz AK820 Pro (`0C45:8009`, usage page `0xFF13`): `time-sync` and static
`rgb` work on a real keyboard. Use `--dry-run` first on other firmware
revisions.

## Build and test

Dependencies: Rust (stable), `pkg-config` and the `libudev` development
headers (used by the bundled static `hidapi` hidraw backend).

```sh
# Arch / Garuda: pkgconf and systemd-libs provide pkg-config and libudev
sudo pacman -S --needed pkgconf systemd-libs

# Debian / Ubuntu
sudo apt install build-essential pkg-config libudev-dev

cargo test
cargo build --release
```

The binary is `target/release/ak820ctl`.

## udev rule (no sudo for daily use)

```sh
sudo install -m 0644 udev/99-ajazz-ak820-pro.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger --action=change --subsystem-match=hidraw
```

Replug the keyboard (or wake the 2.4 GHz dongle). Rule matches `hidraw`
nodes for `0c45:8009`, `0c45:800a` and `0c45:fdfd` and grants access to the
logged-in user through logind's `uaccess` ACL. The builtin is invoked
explicitly because `99-*` rules run after `73-seat-late.rules`, which
normally applies `TAG+="uaccess"`.

If access is still denied (for example over SSH without a logind seat), use
the temporary fallback until the next replug:

```sh
sudo setfacl -m "u:$USER:rw" /dev/hidraw9
```

or install the rule as `/etc/udev/rules.d/70-ajazz-ak820-pro.rules` so the
standard seat rules apply the tag. Check with `getfacl /dev/hidraw9`.

## Usage

Always preview the frames first:

```sh
ak820ctl --dry-run time-sync
ak820ctl --dry-run rgb '#ff8000'
ak820ctl --dry-run rgb 00ff80 --brightness 4 --speed 2
```

Then send them:

```sh
ak820ctl info
ak820ctl time-sync
ak820ctl rgb '#ff8000'
```

Options:

* global `--dry-run` — print frames as hex (65 bytes per report) and exit,
* global `--device /dev/hidrawN` — force a specific hidraw node,
* `time-sync --slot N` — 1-based screen slot to update (default `1`),
* `rgb <RRGGBB|#RRGGBB> [--brightness 0..5] [--speed 0..5] [--direction 0..3]`
  — static colour mode (effect ID `1`), defaults brightness `5`, speed `3`,
  direction `0`.

`info` prints all matching HID collections, for example:

```
Found 3 Ajazz AK820 Pro HID interface(s):
* /dev/hidraw3  vid=0c45 pid=8009  usage_page=0xff13 usage=0x0001  iface=2  product=AK820
  /dev/hidraw4  vid=0c45 pid=8009  usage_page=0xff68 usage=0x0001  iface=3  product=AK820
  /dev/hidraw1  vid=0c45 pid=8009  usage_page=0x0001 usage=0x0006  iface=0  product=AK820
```

The `*` marks the control interface that will receive feature reports.

## Notes

* Each frame is sent with a 35 ms delay (`cmd_delaytime` in the vendor
  layout), matching the vendor application. Command frames (`0x18`, `0x13`,
  `0x28`, `0x02`, RTC payload) are followed by a 35 ms pause and a
  `GET_FEATURE` read-back handshake — without it the keyboard accepts the
  write but ignores the command.
* The clock payload uses local time; weekday is `0 = Sunday`.
* TFT image upload format is described in `PROTOCOL.md` but not exposed as a
  CLI subcommand yet.
* If `cargo build` cannot find `libudev`, install the development package
  listed above.

## License

GPL-3.0-or-later — see [LICENSE](LICENSE).
