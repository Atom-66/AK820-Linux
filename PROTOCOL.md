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
transaction take effect on hardware. Captures from the original Windows
application (`ak820_missing_frames.txt` and `ak820_direction_frames.txt`,
2026-12-24) also confirm the TFT PNG/GIF upload transaction, the per-key RGB
table encoding, Sleep Time / Key Response Time settings and the Lighting
Direction bytes (sections §7.7–§7.10). Sending these new frames from
AK820-Linux has not yet been exercised against physical hardware; dry-run and
unit tests verify the wire bytes only.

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
| `0x17` | Settings write (Win lock, Sleep Time, Key Response) | Captured with `payload[2] = 0x01`, `payload[8] = 0x01`; one 64-byte data frame follows (§7.3 Win lock, §7.7 Sleep/Key Response). |
| `0x20` | Real-time per-key loop begin | Captured as `04 20` with `payload[8] = 0x08` (8 following 64-byte table blocks); followed by `04 02` commit, repeated ~40 ms while a key is selected (§7.9). |
| `0x72` | Screen/TFT image upload begin | Captured as `04 72` with `payload[2]` = 1-based slot and `payload[8..10]` = little-endian 4096-byte chunk count (`09` for PNG, `11` for GIF); followed by 4097-byte output reports and `04 02` (§7.8). |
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
| 2 | single-on | 12 | rotating |
| 3 | single-off | 13 | explode |
| 4 | glittering | 14 | launch |
| 5 | falling | 15 | ripples |
| 6 | colourful | 16 | flowing |
| 7 | breath | 17 | pulsating |
| 8 | spectrum | 18 | tilt |
| 9 | outward | 19 | shuttle |

`ak820ctl rgb <hex>` (AK820-Linux CLI) uses `mode = 1` (static), `color_mode = 0`, the given
RGB value, brightness `5`, speed `3`, direction `0` by default.

### Lighting Direction (`payload[11]`)

Only five of the 20 modes expose the vendor "Lighting Direction" control
(`RGB_DIRECTIONS.md` capture, 2026-12-24). Other modes ignore offset 11.

| Mode | Name | Arrows | Direction byte values |
|------|------|--------|-----------------------|
| 10 | scrolling | ▲ / ▼ (vertical) | up = `0x02`, down = `0x03` |
| 11 | rolling | ◀ / ▶ (horizontal) | left = `0x01`, right = `0x00` |
| 12 | rotating | ◀ / ▶ (horizontal) | left = `0x01`, right = `0x00` |
| 16 | flowing | ◀ / ▶ (horizontal) | left = `0x01`, right = `0x00` |
| 18 | tilt | ◀ / ▶ (horizontal) | left = `0x01`, right = `0x00` |

The byte is the same lighting payload offset 11 for every mode; `scrolling`
uses the 2/3 pair and the horizontal modes use the 1/0 pair. After selecting a
mode the vendor application re-sends its last persisted direction value. The
`color_mode` field (`payload[8]`) is the vendor "Colorful" toggle: `0` = single
user colour, `1` = multi-colour/rainbow. The vendor `06 colourful` keeps a
multi-colour pattern even when Colorful is unchecked; in the AK820-Linux
preview `single` strictly derives every effect from the selected colour
(brightness shading only), while `rgb` uses the multi-colour palette.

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

### Sequence (confirmed wire capture, 2026-12-24)

Captured from the vendor application (`ak820_missing_frames.txt`):
PNG upload to slot 2 (`22:28:17.953–19.637`) and GIF upload to slot 3
(`22:29:52.587–55.484`):

```
1. 0x04 0x18             begin
2. 0x04 0x72             screen upload begin
     payload[2]    = slot (1-based, 1..gif_count)
     payload[8..10]= little-endian 4096-byte chunk count
3. N × 4097-byte output report on the screen collection (usage page 0xFF68):
     byte 0       = report ID 0x00
     bytes 1..4096= 4096-byte chunk of the padded upload blob
4. 0x04 0x02             commit (no 0xF0 save)
```

Captured frames:

* PNG (slot 2, 9 chunks): `04 18` → `04 72 02 ... 09 00` → 9 × 4097 B
  (`report ID 00` + 4096 B) → `04 02`. First output report starts
  `00 01 19 ff ff ...` (1 frame, delay byte `0x19` = 25 units = 50 ms).
* GIF (slot 3, 17 chunks): `04 18` → `04 72 03 ... 11 00` → 17 × 4097 B →
  `04 02`. First output report starts `00 02 64 64 ff ...` (2 frames,
  delays `0x64` = 100 units = 200 ms each).
* Measured chunk write gaps: 145–152 ms; command gaps ~75 ms. The commit was
  sent ~260 ms after the last chunk.

Chunks are written as raw 4097-byte output reports to the screen collection
hidraw node, not feature reports. In the Windows application the pixel
transfer uses `DeviceIoControl`/`WriteFile` on the handle whose
`usage_page=0xFF68` collection accepts 4097-byte reports; on Linux write the
4097-byte buffer (`[0x00] + chunk`) to the `0xFF68` hidraw node
(`ak820ctl tft-upload` / `TftDocument` upload in the GUI).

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

### 7.4 Real-time (per-key) lighting loop — decoded 2026-12-24

While a key is selected in Real-time Lighting, the application repeats a
loop roughly every 40 ms (`ak820_missing_frames.txt`, `22:30:17–22:37:12`):

```
04 20   payload[8] = 0x08   (eight 64-byte data blocks follow)
8 × 64-byte table blocks    (total 512 bytes = 128 × 4-byte records)
04 02   commit
```

There is **no `04 01` opcode**: the earlier `00 01 00 00 ...` observation was
the first record of the 512-byte table. Each 4-byte little-endian record is:

```
byte 0  light_index  (vendor rgb-keyboard.xml light_index, 1..121; 0 = empty slot)
byte 1  R            (0..254; captured #FF0000 stored as 0xFE)
byte 2  G            (0..254; captured #00FF00 stored as 0xFE)
byte 3  B            (0..254; captured #0000FF stored as 0xFE)
```

The table order is the captured LED-slot order (the 81 keys occupy the first
81 records; the remaining 47 records are zero). `Esc` is light_index `01`
(record 0), key `A` is light_index `0x38` (record 45 at byte offset 180).
The idle table has all colour bytes zero; setting Esc to red changes record 0
to `01 fe 00 00`, green to `01 00 fe 00`, blue to `01 00 00 fe`. Full layout
and exact per-key builders live in `protocol::PER_KEY_LAYOUT` /
`protocol::per_key_table` / `protocol::per_key_rgb_sequence`; the CLI exposes
`ak820ctl per-key KEY=RRGGBB ...` and the GUI sends the profile's per-key map.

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

TFT PNG/GIF upload, Sleep Time and Key Response Time **were** captured later
in `ak820_missing_frames.txt` (2026-12-24) — see §7.7–§7.9.

### 7.7 Sleep Time and Key Response Time (`Skip/System Settings`, captured 22:37:28–22:37:56)

4-frame transaction for both dropdowns:

```
04 18
04 17   payload[2] = 0x01, payload[8] = 0x01
data    00 01 00 00 00 00 <sleep> 00 <key_response> 00 ... AA 55
04 02
```

The data frame always carries the full pair:

| Payload offset | Field | Captured values |
|----------------|-------|-----------------|
| 1 | marker | `0x01` |
| 6 | Sleep Time option | `1` = 1 min (`22:37:28.881`), `2` = 5 min (`22:37:31.800`) |
| 8 | Key Response Time / debounce level | `1`..=`5` (captured `2` at `22:37:53.415`, back to `1` at `22:37:55.938`) |
| 62..64 | tail magic | `AA 55` |

The vendor UI lists Sleep Time as No Sleep / 1 / 5 / 30 min; only option bytes
`1` and `2` were observed in the capture. Implemented as
`protocol::power_settings_sequence(sleep_option, key_response_level)` —
`ak820ctl power-settings --sleep 1|5 --key-response 1..5` and the Settings
tab's "Wyślij Sleep + Key Response" button.

### 7.8 TFT PNG/GIF upload (`Upload to keyboard`, captured 22:28:17 and 22:29:52)

Exact transaction captured from the vendor application:

* PNG (slot 2): `04 18` → `04 72 02 00 00 00 00 00 09 00 ...` → 9 output
  reports of 4097 B → `04 02`. First report starts `00 01 19 ff ff ...`.
* GIF (slot 3, two 200 ms frames): `04 18` → `04 72 03 ... 11 00 ...` → 17
  output reports → `04 02`. First report starts `00 02 64 64 ff ff ...`.
* No `0xF0` save and no `04 28`/`04 F5` in these uploads. Background `04 F5`
  (`payload[8]=9`)→`04 02` pairs appeared every ~100 ms during live RGB
  previews; they are not part of the upload transaction.

The 4097-byte buffer is a leading report ID `0x00` plus the next 4096-byte
chunk of the padded blob described above. Implemented via
`protocol::screen_upload_preamble` / `screen_upload_chunks` /
`screen_upload_commit`, `ak820ctl tft-upload <path> --slot N` and the GUI
"Wyślij do klawiatury (Upload to keyboard)" button (writes chunks to the
`0xFF68` screen collection node).

### 7.9 Per-key RGB (`Real-time Lighting`, captured 22:30:17–22:37:12)

The table encoding is documented in §7.4: `04 20` (`payload[8]=8`), eight
64-byte blocks (128 × `[light_index, R, G, B]`), `04 02`, looped every ~40 ms.
Index values come from the vendor `layouts/rgb-keyboard.xml` `light_index`
field; GUI key ids map to them through `protocol::gui_key_light_index`.

### 7.10 Lighting Direction capture (`ak820_direction_frames.txt`, 22:56–23:00)

The five directional modes and their direction bytes are documented in §3
under "Lighting Direction". Each click on the left/right (or up/down) arrow
sent a full lighting transaction (`04 18` → `04 13` → payload with offset 11
changed → `04 02` → `04 F0`). Observed values: scrolling ▲=`0x02` / ▼=`0x03`;
rolling, rotating, flowing, tilt ◀=`0x01` / ▶=`0x00`. Clicking an already
active arrow re-sent the same value; non-directional modes do not expose the
control.

### 7.11 Live colour table (`04 F5` read query + `GET_FEATURE`, captured 2026-12-25)

Reading the live per-key LEDs is a vendor transaction on the control
collection (`usage_page 0xFF13`), not a passive `GET_FEATURE`. Replaying the
H2D + D2H logs from `ak820_final_frames.txt` / `ak820_device_to_host_frames.txt`
(2026-12-25 01:57:58 and 02:08:54–02:09:04) gives the exact cycle:

1. `SET_FEATURE` 65 B: `00 04 F5 00 00 00 00 00 00 09 00…` (`04 F5`,
   `payload[8] = 9` = number of data blocks);
2. drain the short echo (`00 04 F5 00 00 00 00 00 00`) and 65-byte ACK
   (`00 04 F5 00 01 00 00 00 00 09 …`) with `GET_FEATURE`;
3. nine `GET_FEATURE` reads with zero 65-byte buffers return the nine cyclic
   colour blocks: each is report ID `0x00` followed by 16 records
   `[light_index, R, G, B]` in sequential order, covering `0x00..0x8F`
   (bases `0x00`, `0x10`, … `0x80`);
4. `SET_FEATURE` `00 04 02 …` (commit/end) and one `GET_FEATURE` ACK read,
   then the next `04 F5` cycle starts. Vendor cycles take ~100–160 ms
   (~6–8 Hz). A passive `GET_FEATURE` without `04 F5` returns only the last
   echo or all-zero bytes (observed as the stuck `Waiting` preview).

81 of those indices are the physical key LEDs from the vendor
`rgb-keyboard.xml` layout (the same `light_index` values used by the per-key
table); the extra live address `0x6E` is not a keycap in the 81-key 75% layout
and is ignored (it is not PrtSc). `protocol::gui_key_light_index` maps the 81
key indices to GUI key ids and `protocol::decode_color_report` decodes a block
(rejecting ACKs and non-sequential indices). It accepts both the 65-byte
`00` + payload report captured on Windows and the 64-byte payload variant.
`src/live_rgb.rs` runs the `04 F5` query → ACK drain → nine blocks → `04 02`
commit cycle on the control collection (`0xFF13`) in a background thread,
pauses during command writes, and records the raw response preview plus
opened interface for `AK820_LIVE_DEBUG=1` logs. Passive reads on the other
vendor collections answer with zeros or `Broken pipe` (EPIPE), so the poller
uses the control collection only. When a keyboard is connected the GUI only shows
these live device colours (waiting unlit for the first complete table); only
offline/no-device previews simulate calibrated effect palettes and are badged
`OFFLINE FALLBACK`.

## 8. Pending HID frames (capture list)

The GUI exposes complete local models plus "Wymaga potwierdzenia ramki HID"
badges for features whose exact frames are not yet confirmed here. Capture
them with Wireshark/usbmon from the vendor application before sending:

| Feature | Status / known hint | Missing details |
|---------|--------------------|-----------------|
| Arbitrary key remap upload (Base/Fn) | `0x11` shape confirmed for assigning macro to F6 and Caps→Esc (§7.2); `0x23`, `0x27` only observed | per-key byte encoding, layer flag, save sequence for arbitrary keys |
| Arbitrary macro storage | exact F6 down/up template confirmed (§7.1) | encoding for other keys/delays/playback modes and slot addressing |
| Win lock | confirmed prefix `0x18`/`0x17`/data/`0x02` (§7.3) | verify full data frame bytes after offset 9 on hardware |
| Sleep Time 0/30 min, Key Response 3–5 | same `0x17` data frame fields (`payload[6]` / `payload[8]`, §7.7) | captured values were 1/5 min and 1/2 levels; verify remaining values on hardware |
| TFT menu language / clock style | **no HID frame** — app-UI-only language switch confirmed 0 traffic (§7.6) | not a device feature in Beta 1.0.0.5 |

All unconfirmed frame bytes are intentionally not guessed; the GUI stores
those settings locally in `~/.config/ak820-linux/app.json` or profile JSON.
Confirmed frames implemented in AK820-Linux (TFT upload, per-key RGB,
Sleep/Key Response, Lighting Direction) are available through both the CLI
and GUI; sending them to physical hardware still needs validation on the
user's keyboard.
