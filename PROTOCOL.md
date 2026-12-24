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
(`<cmd_delaytime value="35" />` in the vendor layout file). Measured
host→device gaps in the captured Frida session (`ak820_frames.txt`, 65-byte
feature reports, report ID `0x00`) were **37–105 ms** per report across the
macro and keymap transactions (steady 37–41 ms for small frames, up to
~105 ms around larger blocks).

### Read-back handshake

After a command report that requires read-back, wait 35 ms and issue a
`GET_FEATURE` read of 65 bytes (first byte `0x00` report number). Without
this handshake the keyboard silently ignores the report; the write itself
still returns success. In the captured vendor session every `HidD_SetFeature`
was followed by a `GET_FEATURE` of the same buffer; the device replies with
an echo carrying the ACK byte `payload[3] = 0x01` (observed in the macro and
keymap captures, transactions A/B below). The vendor helper takes a
`readback` flag per report: `0x18`, `0x13`, `0x28`, `0x02` and the RTC
payload require read-back; the lighting payload and the `0xF0` save do not.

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
| `0x19` | Macro / lighting profile begin | Empty body (`04 19`); captured as the first frame of the macro-write transaction (§7.1). Also observed for per-key lighting profiles. |
| `0x15` | Staged block header / data | Captured as `04 15` with `payload[8] = 0x08` before macro data blocks (§7.1). Older analysis labelled it per-key/custom lighting block; both share the opcode. |
| `0x90 0x01` | Macro sub-header | First two payload bytes are `90 01` (payload `[0]=0x90`, `[1]=0x01`), followed by five zero 64-byte blocks and one data block in the captured macro transaction. |
| `0x11` | Keymap table write | Captured as `04 11` with `payload[8] = 0x09`; followed by 8 × 64-byte data frames, `AA 55` tail, `0x02` commit and `0xF0` save (§7.2). Same shape observed for Caps→Esc remap. |
| `0x17` | Settings write (Win lock etc.) | Captured as `04 17` with `payload[2] = 0x01`, `payload[8] = 0x01`; one settings data frame follows (§7.3). |
| `0x20` | Real-time per-key loop begin | Captured as `04 20` with `payload[8] = 0x08`; followed by `0x01` table frames and `0x02` commit, repeated ~40 ms while a key is selected (§7.4). |
| `0x01` | Real-time per-key table frame | Follows `0x20`; payload bytes `00 01 00 00 00 02 00 00 ...` observed, colour/index encoding not decoded. |
| `0xF5` | Screen upload begin (alternate) | `payload[8]` = 3 or 9 depending on display mode; not required for `0x72`. |
| `0x23`, `0x27` | Keymap upload (alternate) | Observed opcodes only; payload layout not captured. |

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

## 7. Confirmed captures from the vendor application (`ak820_frames.txt`)

Frames below were captured on a wired AK820 Pro (`0C45:8009`) from the
original Windows `AJAZZ AK820Pro` `DeviceDriver.exe` (Beta 1.0.0.5) with
Frida hooks on `hid!HidD_SetFeature` and `DeviceIoControl(0xB0192)`
(`GET_FEATURE`). Every frame is a 65-byte feature report: byte 0 = report ID
`0x00`, bytes 1..64 = payload. After each SET the application issues
`GET_FEATURE` with the same buffer; the device echoes it with ACK byte
`payload[3] = 0x01`.

### 7.1 Macro write (`Macro Manager → Save`)

Captured for a simple macro: F6 key down (delay 26 ms) + F6 key up
(delay 0 ms), Repeat = 1. The application sent the transaction twice
back-to-back (20:43:18.462–19.008 and 20:43:20.328–20.874) and sent **no
`0xF0` save**. 11 frames per transaction:

| # | Frame | Payload details | `GET_FEATURE` |
|---|-------|-----------------|---------------|
| 1 | `04 19` | empty (`payload[0]=0x04, [1]=0x19`) | yes |
| 2 | `04 15` | `payload[8] = 0x08` | yes |
| 3 | `90 01` | `payload[0]=0x90, payload[1]=0x01` | yes |
| 4–8 | `00 × 64` | five zero blocks | yes |
| 9 | data block | `payload[16]=0x04`, `[26..29]=3F B0 1A`, `[31]=0x50`, `[34..37]=3F 30 0A`, `[39]=0x50` | yes |
| 10 | tail | `payload[62..64] = AA 55` | yes |
| 11 | `04 02` | commit, empty | yes |

Measured host→device gaps (transaction A): 75, 105, 38, 37, 37, 37, 38, 38,
37, 104 ms (minimum 37 ms; configured minimum 35 ms). Only this captured
template is implemented (`protocol::macro_confirmed_sequence()`); arbitrary
key/delay encoding is intentionally not guessed.

### 7.2 Keymap table write (`Macro Definition → Apply`, macro assigned to F6)

Captured 20:55:17.148–17.857. 13 frames:

| # | Frame | Payload details |
|---|-------|-----------------|
| 1 | `04 18` | begin |
| 2 | `04 11` | `payload[8] = 0x09` |
| 3–10 | 8 × 64-byte data | first block has `payload[28] = 0x06`; remaining 7 blocks zero in this capture |
| 11 | tail | `payload[62..64] = AA 55` |
| 12 | `04 02` | commit |
| 13 | `04 F0` | save |

Measured gaps: 81, 92, 39, 48, 56, 40, 41, 40, 40, 51, 78, 103 ms. The same
shape (`0x18 → 0x11` with `payload[8]=0x09 → 8×64 B → AA 55 → 0x02 → 0xF0`)
was observed when remapping Caps→Esc; `payload[8]=0x09` is believed to be
the page/table number, but the per-key byte encoding for arbitrary remaps is
not decoded. Implemented as the exact captured template
(`protocol::keymap_confirmed_sequence()`).

### 7.3 Win lock (`Disable Windows Key`, ON 20:34:20 / OFF 20:34:23)

4-frame transaction; only the prefix of the data frame was included in the
capture:

```
04 18
04 17   payload[2] = 0x01, payload[8] = 0x01
data    ON : 00 00 01 00 00 01 00 02 00 01 00 ...   (payload[4] = 0x01)
        OFF: 00 00 01 00 00 00 00 02 00 01 00 ...   (payload[4] = 0x00)
04 02   commit
```

The ON/OFF value is in the data frame `payload[4]`; bytes after offset 9
(the `...`) were not present in the capture and remain zero in
`protocol::win_lock_sequence(enabled)`. Verify the full frame on hardware
before relying on it beyond the captured prefix.

### 7.4 Real-time (per-key) lighting loop

While a key is selected in Real-time Lighting, the application repeats a
loop roughly every 40 ms:

```
04 20   payload[8] = 0x08
04 01   table frame(s); observed payload prefix: 00 01 00 00 00 02 00 00 ...
04 02   commit
```

Exact per-key colours/index encoding were not decoded; `PROTOCOL.md` only
records the observed loop envelope. Per-key colours remain local in the GUI
until that payload is decoded.

### 7.5 Confirmed re-captures of §3 and §4

* Lighting static (20:09:01): `04 18` | `04 13` (`payload[8]=0x01`) |
  payload `01 ff 00 00 00 00 00 00 01 05 03 00 00 00 AA 55` | `04 F0` —
  matches §3 (`mode=1`, R=255, `color_mode=1`, brightness 5, speed 3,
  direction 0).
* RTC/time sync (20:16:36): `04 18` | `04 28` (`payload[8]=0x01`) | payload
  `00 01 5A 1A 0C 18 14 10 24 00 04 ... AA 55` | `04 02` — matches §4
  (`slot=1, 0x5A, year=26, month=12, day=24, hour=20, min=16, sec=36,
  weekday=4`).

### 7.6 Features that are **not** HID frames in Beta 1.0.0.5

* **TFT menu language / application language:** switching English ↔ 中文 in
  System Settings produced **zero HID traffic** (`ak820_timeline.txt`,
  retries at 21:19 and 21:20). It changes only the application UI; the TFT
  editor in this version has no language, clock-style or menu-style settings.
* **Polling rate:** no such option exists in this application version.
* **Sleep Time / Key Response Time (debounce):** options exist in the UI
  (Sleep Time: No Sleep / 1 / 5 / 30 min; Key Response Time 1–5 levels) but
  their frames were not captured.
* **TFT image/GIF upload:** the image was loaded into the editor (1 frame,
  50 ms) but `Upload to keyboard` was not clicked, so the §5 transfer path
  is still unverified on the wire.

Legacy per-key/custom lighting notes: `0x19`/`0x15` are now known to be the
macro/profile block transaction above; per-key lighting uses the real-time
`0x20`/`0x01`/`0x02` loop (§7.4) or the older staged-block flow with
`0x02`/`0xF0`.

## 8. Pending HID frames (capture list)

The GUI exposes complete local models plus "Wymaga potwierdzenia ramki HID"
badges for features whose exact frames are not yet confirmed here. Capture
them with Wireshark/usbmon from the vendor application before sending:

| Feature | Status / known hint | Missing details |
|---------|--------------------|-----------------|
| TFT image/GIF upload | `0x72` + 4097-byte output reports on `0xFF68` (§5); **not captured** (upload button never pressed) | confirm on hardware, chunk/commit timing and chunk ordering across 4097-byte writes |
| Arbitrary key remap upload (Base/Fn) | `0x11` shape confirmed for assigning macro to F6 and Caps→Esc (§7.2); `0x23`, `0x27` only observed | per-key byte encoding, layer flag, save sequence for arbitrary keys |
| Arbitrary macro storage | exact F6 down/up template confirmed (§7.1) | encoding for other keys/delays/playback modes and slot addressing |
| Per-key RGB colours | real-time loop envelope `0x20`/`0x01`/`0x02` observed (§7.4) | per-key colour/index payload encoding |
| TFT menu language | **no HID frame** — app-UI-only language switch confirmed 0 traffic (§7.6) | not a device feature in Beta 1.0.0.5 |
| Win lock | confirmed prefix `0x18`/`0x17`/data/`0x02` (§7.3) | verify full data frame bytes after offset 9 on hardware |
| Sleep/backlight timeouts, debounce, polling rate | UI options exist; no captured frames; polling rate absent in app (§7.6) | query/response and write payloads |
| TFT clock style / menu selection | **no UI option** in Beta 1.0.0.5 (§7.6) | not implemented as HID feature |

All unknown frame bytes are intentionally not guessed; the GUI stores those
settings locally in `~/.config/ak820-linux/app.json` or profile JSON until
confirmed.
