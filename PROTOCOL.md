# Ajazz AK820 Pro HID protocol

Clean-room wire specification reconstructed from the vendor Windows package
`AJAZZ_AK820_Pro_Triple_mode_0.85inch_Screen_RGB_V1.0.0.5.zip`
(Inno Setup 6.1.0 → `app/DeviceDriver.exe`, a PE32 MFC application) and its
bundled `app/config.xml` / `app/layouts/rgb-keyboard.xml`. No vendor source
code, binaries or assets are included in this repository.

The specification covers the legacy feature-report protocol implemented by
**AK820-Linux** (`ak820ctl` CLI and `ak820-linux` GUI). Some newer firmware revisions expose a different output-report
protocol; those are out of scope here.

Verified on a wired AK820 Pro (`0C45:8009`, control collection `0xFF13`,
screen collection `0xFF68`): the TFT clock transaction and static lighting
transaction take effect on hardware. TFT image upload and the alternate
screen paths remain untested on hardware.

## 1. Device identity

| Item | Value |
|------|-------|
| Vendor | Sonix Technology (`VID 0x0C45`) |
| Wired PIDs | `0x8009`, `0x800A` |
| 2.4 GHz dongle PID | `0xFDFD` |
| Vendor config match strings | `VID_0C45&PID_8009&MI_00`, `VID_0C45&PID_800A&MI_00`, `VID_0C45&PID_FDFD&MI_03` |

A wired keyboard exposes several HID collections. The useful vendor ones are:

| Usage page | Usage | Purpose |
|------------|-------|---------|
| `0xFF13` | vendor-defined | Control collection accepting the 64-byte feature frames below (current firmware). |
| `0xFF68` | vendor-defined | Screen/TFT output collection (4097-byte output reports). Older layouts may expose the control collection here instead. |
| `0xFF67` | vendor-defined | Alternate TFT collection on some revisions. |

`ak820ctl info` (AK820-Linux CLI) lists every matching collection and marks the auto-selected
control interface. Selection order: `0xFF13`, then `0xFF68`, then any vendor
usage page (`>= 0xFF00`), then the first matching interface.

## 2. Transport envelope

Every command is a **65-byte HID feature report** written with
`HidD_SetFeature(handle, buffer, 0x41)`:

| Byte | Meaning |
|------|---------|
| 0 | HID report ID: `0x00` |
| 1 | Vendor frame byte 0: `0x04` for command frames (see per-frame layouts) |
| 2 | Vendor frame byte 1: opcode |
| 3..64 | Opcode-specific payload |

The vendor application allocates a 65-byte buffer, zeroes it, prepends
`0x00`, and copies the 64-byte vendor frame at offset 1. On Linux the same
65-byte buffer is sent through `HIDIOCSFEATURE(65)` (or
`hidapi::HidDevice::send_feature_report` with the report ID as the first
byte). The leading zero is part of the buffer; without it the kernel treats
the first payload byte as a report ID.

Minimum delay between consecutive reports is **35 ms**
(`<cmd_delaytime value="35" />` in the vendor layout file).

### Read-back handshake

After a command report that requires read-back, wait 35 ms and issue a
`GET_FEATURE` read of 65 bytes (first byte `0x00` report number). Without
this handshake the keyboard silently ignores the report; the write itself
still returns success. The vendor helper takes a `readback` flag per report:
`0x18`, `0x13`, `0x28`, `0x02` and the RTC payload require read-back; the
lighting payload and `0xF0` save do not.

### Transactions

Multi-report commands follow one pattern:

```
0x18  begin / handshake      always the first report   (read-back)
...   command-specific reports
0x02  commit / finalize      always before the optional save (read-back)
0xF0  save to flash          last report of write transactions (no read-back)
```

### Command frame layout (`payload[0..64]`, without the report ID)

| Offset | Value |
|--------|-------|
| 0 | `0x04` (command class) |
| 1 | opcode |
| 2..7 | opcode-specific (e.g. screen slot) |
| 8..9 | 16-bit little-endian count where used |
| 10..63 | zero padding unless stated otherwise |

Observed opcodes:

| Opcode | Name | Notes |
|--------|------|-------|
| `0x18` | Begin | Empty body. First frame of every transaction. |
| `0x13` | Lighting data follows | `payload[8] = 1`: one 64-byte lighting payload follows. |
| `0x02` | Commit | Empty body; finalize the staged data. |
| `0xF0` | Save | Empty body; persist staged data to flash. |
| `0x28` | Screen/RTC begin | `payload[8] = 1`; one 64-byte RTC payload follows. |
| `0x72` | Screen upload begin | `payload[2]` = 1-based screen slot; `payload[8..10]` = number of 4096-byte chunks (LE). |
| `0x15` | Lighting block data | Per-key/custom lighting block upload, not used by AK820-Linux. |
| `0x19` | Lighting profile begin | Start of a per-key lighting profile upload. |
| `0xF5` | Screen upload begin (alternate) | `payload[8]` = 3 or 9 depending on display mode. |
| `0x17`, `0x00` | Settings probe/payload | Device settings (response time, sleep timer, etc.), not used by AK820-Linux. |
| `0x11`, `0x23`, `0x27` | Keymap upload | Key remapping; not used by AK820-Linux. |

## 3. Lighting (RGB effects and brightness)

Vendor defaults from `rgb-keyboard.xml`:
`default_mode = 11`, `default_brightness = 5`, `default_speed = 3`,
`brightness_max = 5`, `speed_max = 5`.

### Sequence

```
1. 0x04 0x18             begin                               (read-back)
2. 0x04 0x13  count=1    one data payload follows (payload[8] = 1) (read-back)
3. 64-byte lighting payload                                 (no read-back)
4. 0x04 0x02             commit                              (read-back)
5. 0x04 0xF0             save to flash                       (no read-back)
```

### Lighting payload (64 bytes)

| Offset | Field | Values |
|--------|-------|--------|
| 0 | `mode` | Effect ID `0..19` (table below) |
| 1 | `red` | `0..255`; ignored when `mode == 0` |
| 2 | `green` | `0..255`; ignored when `mode == 0` |
| 3 | `blue` | `0..255`; ignored when `mode == 0` |
| 4..7 | reserved | `0` |
| 8 | `color_mode` | `0` = single colour, `1` = rainbow |
| 9 | `brightness` | `0..5` |
| 10 | `speed` | `0..5` |
| 11 | `direction` | `0..3` |
| 12..13 | reserved | `0` |
| 14 | tail magic | `0xAA` |
| 15 | tail magic | `0x55` |
| 16..63 | padding | `0` |

Effect IDs (`mode`):

| ID | Name | ID | Name |
|----|------|----|------|
| 0 | off | 10 | scrolling |
| 1 | static | 11 | rolling |
| 2 | singleon | 12 | rotating |
| 3 | singleoff | 13 | explode |
| 4 | glittering | 14 | launch |
| 5 | falling | 15 | ripples |
| 6 | colourful | 16 | flowing |
| 7 | breath | 17 | pulsating |
| 8 | spectrum | 18 | tilt |
| 9 | outward | 19 | shuttle |

`ak820ctl rgb <hex>` (AK820-Linux CLI) uses `mode = 1` (static), `color_mode = 0`, the given
RGB value, brightness `5`, speed `3`, direction `0` by default.

## 4. TFT clock (date and time)

### Sequence

```
1. 0x04 0x18             begin                               (read-back)
2. 0x04 0x28  count=1    screen/RTC transaction (payload[8] = 1) (read-back)
3. 64-byte RTC payload                                      (read-back)
4. 0x04 0x02             commit                              (read-back)
```

No `0xF0` report is sent for the clock transaction.

### RTC payload (64 bytes)

| Offset | Field | Values |
|--------|-------|--------|
| 0 | frame type | `0x00` |
| 1 | `slot` | 1-based screen slot (`GetCurSel() + 1`; default `1`) |
| 2 | marker | `0x5A` |
| 3 | year | `year % 100` (equivalently `year - 2000` for 2000–2099) |
| 4 | month | `1..12` |
| 5 | day | `1..31` |
| 6 | hour | `0..23` |
| 7 | minute | `0..59` |
| 8 | second | `0..59` |
| 9 | reserved | `0` |
| 10 | weekday | `0..6`, **0 = Sunday** (Windows `SYSTEMTIME.wDayOfWeek`) |
| 11..61 | reserved | `0` |
| 62 | tail magic | `0xAA` |
| 63 | tail magic | `0x55` |

Values are taken from local wall-clock time (`GetLocalTime` in the vendor
application, `localtime_r` in AK820-Linux).

## 5. TFT image / animation upload

Screen geometry and limits come from `rgb-keyboard.xml`:
`width = 128`, `height = 128`, `gif_headlength = 256`, `gif_maxframes = 140`,
`gif_count = 1`.

### Sequence

```
1. 0x04 0x18             begin
2. 0x04 0x72             screen upload begin
     payload[2]    = slot (1-based, 1..gif_count)
     payload[8..10]= little-endian chunk count
3. N × 4097-byte output report on the screen collection (usage page 0xFF68):
     byte 0       = report ID 0x00
     bytes 1..4096= 4096-byte chunk
4. 0x04 0x02             commit
```

Chunks are written as output reports, not feature reports. In the Windows
application the pixel transfer uses
`DeviceIoControl(handle, 0x000B0192, buffer, 4097, ...)`; on Linux the
equivalent is writing the 4097-byte buffer to the `0xFF68` collection's
hidraw node.

### Upload blob layout

```
Offset 0      256-byte header
               [0]      frame count N (1..140)
               [1..N]   per-frame delay in units of 2 ms, clamped 1..255
               [N+1..255] 0xFF filler
Offset 256    frame 0: 128 × 128 × 2 bytes = 32768 bytes RGB565 LE
Offset ...    frame 1 ...
...
Padding       whole blob padded with 0xFF to a multiple of 4096 bytes
```

* Pixels are **RGB565 little-endian** (`lo, hi` per pixel), row-major.
  Conversion: `v = ((r & 0xF8) << 8) | ((g & 0xFC) << 3) | (b >> 3)`.
* Frame delay field: `delay_ms / 2`, minimum 1. A delay of 2000 ms encodes as
  `100`. The vendor code divides the delay by two and clamps it to a non-zero
  byte.
* Static image example: `N = 1`, header `[0] = 1`, header `[1] = delay/2`,
  followed by one 32768-byte frame.

An alternate screen begin frame (`0x04 0xF5` with `payload[8] = 3` or `9`)
also exists in the vendor binary for a different display transport path; it
is not required for the standard `0x72` upload above.

## 6. Checksums and framing

There is **no CRC or checksum** in the protocol. Integrity markers are:

* `0xAA 0x55` at lighting payload offsets 14..15 and RTC payload offsets
  62..63,
* `0x5A` at RTC payload offset 2,
* zero padding for all unused bytes.

## 7. Per-key / custom lighting (observed, not implemented in AK820-Linux)

The vendor lighting page can stage per-key colour blocks:

* `0x04 0x19` opens a lighting profile,
* `0x04 0x15` carries the staged blocks (tail marker `AA 55`),
* `0x04 0x02` commits and `0x04 0xF0` saves.

Per-key coordinates, keymap and macro layouts are outside the scope of this
CLI and are intentionally not specified here.

## 8. Pending HID frames (capture list)

The GUI exposes complete local models plus "Wymaga potwierdzenia ramki HID"
badges for features whose exact frames are not yet confirmed here. Capture
them with Wireshark/usbmon from the vendor application before sending:

| Feature | Known hint | Missing details |
|---------|-----------|-----------------|
| TFT image/GIF upload | `0x72` + 4097-byte output reports on `0xFF68` (§5) | confirm on hardware, chunk/commit timing and chunk ordering across 4097-byte writes |
| Key remap upload (Base/Fn) | opcodes `0x11`, `0x23`, `0x27` observed | payload layout, layer flag, key codes, save sequence |
| Macro storage/upload | none observed | opcodes, record format, playback mode encoding, slot addressing |
| Per-key RGB blocks | `0x19` begin, `0x15` data, `0x02` commit, `0xF0` save (§7) | per-key coordinates/order and block size/payload |
| TFT menu language | none observed | opcode/payload for English / 中文 |
| Win lock, sleep/backlight timeouts, polling rate, debounce | `0x17`/`0x00` settings probes noted | query/response frames and write payloads |
| TFT clock style / menu selection | none observed | opcode/payload and persistence flag |

All unknown frame bytes are intentionally not guessed; the GUI stores those
settings locally in `~/.config/ak820-linux/app.json` or profile JSON until
confirmed.
