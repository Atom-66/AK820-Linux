# Changelog

All notable changes to `AK820-Linux` are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [0.8.1] - 2026-12-29

### Fixed

- The post-update **Restart now** action now starts the new version instead of
  quitting the app and leaving nothing running. The old instance released the
  single-instance `gui.lock` only on exit while the replacement started
  immediately, so the new process saw the lock still held and exited with
  "already running". Restart now stops live-preview polling, drops the
  presence lock before launching, starts the new binary through a detached
  delayed helper (`sleep 0.5; exec …`) in its own process group with inherited
  `DISPLAY`/`WAYLAND_DISPLAY`/`XDG_RUNTIME_DIR` and detached stdio, and resolves
  the executable from the freshly installed path (or strips the Linux
  ` (deleted)` suffix from `current_exe()`), never a removed binary.

## [0.8.0] - 2026-12-29

### Added

- Default XDG autostart template (`packaging/ak820-linux-autostart.desktop`,
  installed as `/usr/share/ak820-linux/ak820-linux-autostart.desktop`) with
  `Exec=ak820-linux --minimized`. The one-command installer copies it to
  `~/.config/autostart/ak820-linux.desktop` for first-time users so the app is
  available in the system tray after login; upgrades keep the user's existing
  entry, and `--uninstall` removes it.
- `--tray` is accepted as an alias of `--minimized`.

### Changed

- Settings switches are now labelled **Start with system** and **Start
  minimized to tray**. Toggling **Start minimized to tray** while autostart is
  enabled immediately rewrites the `Exec=` line of the desktop entry, and on
  startup both switches are reconciled with the actual autostart file (so an
  installer-provided entry is shown correctly).

## [0.7.8] - 2026-12-27

### Fixed

- Lighting writes now apply reliably on the first click of **Apply lighting**
  and **Apply to keyboard**. The live-preview poller holds the `hid.lock`
  transaction lock for the whole `04 F5` query cycle (instead of releasing it
  between steps), and honours a pause only after the in-flight query/commit/ACK
  finishes, so the GUI never writes lighting frames while the controller is
  mid-query. The GUI pauses the poller before taking the lock and keeps the lock
  and pause held through a short post-write settle.
- Feature-report transactions use a 45 ms inter-report gap (vendor 35 ms
  minimum plus scheduling margin), retry transient write/read-back failures,
  and perform an explicit final `GET_FEATURE` ACK/flush after the `0xF0` save so
  the controller does not drop the first series on the next write. The GUI
  hidraw readiness wait is raised from 1.2 s to 3 s and a failed sequence is
  retried once before reporting the error in the status bar.
- Effect names shown in the UI now read `single-on` and `single-off` in the
  mode list, live-preview summary, Parameters header (`Effect: 11 — single-on`)
  and overview selector. Profile files and CLI continue to use numeric mode
  IDs, so existing configs remain compatible.
- The post-update **Restart now** action is no longer hidden below the About
  tab scroll: a global action banner at the top of the window (plus the update
  card header and the same spot as the Update button) shows the installed
  version and a **Restart now** button immediately after an update completes.

## [0.7.7] - 2026-12-27

### Fixed

- Startup sync vs GUI race: `ak820-sync.service` (`ak820ctl apply`) now skips
  cleanly (exit 0) when the AK820-Linux GUI is running, and the GUI holds a
  per-user presence lock (`$XDG_RUNTIME_DIR/ak820-linux/gui.lock`) for its
  whole lifetime. A second GUI launch exits instead of opening the same HID
  collections twice.
- Every HID write sequence (`ak820ctl` commands, GUI transmissions, the GUI
  live-preview poller) is serialized through an exclusive `flock`
  transaction lock (`hid.lock`), so `ak820-sync.service` and the GUI can no
  longer hit `ioctl (SFEATURE): Connection timed out` by writing at the same
  time. The live poller backs off while a writer holds the lock.
- `ak820ctl` waits up to 5 s for a freshly created hidraw node to appear and
  become openable (enumeration + logind uaccess ACL) instead of failing
  immediately with `cannot open /dev/hidrawN` at login or hot-plug; GUI
  actions use a shorter 1.2 s readiness wait.
- Duplicate `ak820ctl apply` starts (one udev event per hidraw collection
  plus the startup timer) are debounced to one successful sync per 10 s
  (`sync.stamp`; bypass with `AK820_FORCE_SYNC=1`). The udev rule now queues
  the user sync service only on `ACTION=="add"` while keeping the uaccess
  ACL lines effective for change events (`udevadm trigger --action=change`).

## [0.7.6] - 2026-12-26

### Fixed

- The GUI now waits `live_rgb::PAUSE_SETTLE_MS` after raising the live-preview
  pause flag, covering the worst-case in-flight `Saving` cycle
  (`SAVE_DELAY_MS` + `04 02` commit + `QUERY_ACK_DELAY_MS`) plus one poll step
  so a Save phase can no longer race the control HID interface open for GUI
  writes.
- Lighting mode numbers shown in the GUI now match the physical AK820 Pro TFT
  menu 1:1 (`LIGHT_MODES_KEYBOARD_ORDER`, `light_mode_keyboard_number`,
  `light_mode_from_keyboard_number`): keyboard `00`..`19` map to the same wire
  mode IDs used on HID `0x04`, with unit tests covering all 20 entries.

## [0.7.5] - 2026-12-25

### Fixed

- Real root cause of the permanently-stuck `Waiting for live GET_FEATURE`
  preview: the live LED table is **not** a passive `GET_FEATURE` read. The
  vendor capture (`ak820_final_frames.txt` H2D + D2H) shows a command
  transaction on the control collection (`0xFF13`): `SET_FEATURE 04 F5` with
  `payload[8] = 9`, drain its short echo/ACK, read nine 65-byte colour blocks
  via `GET_FEATURE`, then `SET_FEATURE 04 02` (commit) and read its ACK.
  Passive reads return only echoes or 65 zero bytes (and unrelated vendor
  collections answer zeros or `Broken pipe`), which is exactly what the
  diagnostics showed.
- `src/live_rgb.rs` now runs that full `04 F5` query cycle on the control
  collection at ~6–8 Hz, decoding the same nine `[index, R, G, B]` blocks and
  keeping live colours verbatim. Removed the ineffective multi-interface
  probing from 0.7.4 (hidraw7 EPIPE, other collections zero-filled reports).
  Added unit tests for the exact captured `04 F5`/`04 02` report frames, the
  drain/block/save phase machine, and the ACK-vs-block decoder boundary.
- The waiting caption now reports that the `04 F5` colour read cycle is in
  progress (with request count and last raw bytes); `AK820_LIVE_DEBUG=1`
  logs the control interface, `04 F5` send, `04 02` ACK and every block.

## [0.7.4] - 2026-12-25

### Fixed

- Live preview could stay on `Waiting for live GET_FEATURE` forever on a
  connected USB keyboard because the poller only opened the vendor control
  collection (`usage_page 0xFF13`). That collection answers `GET_FEATURE` with
  command/status ACKs rather than the rotating live colour blocks, so the nine
  blocks never completed. The poller now discovers every unique vendor HID
  collection (`0xFFFF` vendor interface, `0xFF68` screen, `0xFF13` control),
  probes them in order, rotates after repeated invalid reports, and locks onto
  the collection that returns valid 16-record colour blocks (re-probing if it
  errors or is unplugged). The boot keyboard interface is never polled when
  vendor collections exist.
- The waiting caption now shows the live request count, last raw 16-byte
  sample and that all HID collections are being probed; `AK820_LIVE_DEBUG=1`
  logs each opened collection, the collection that yields the colour table and
  the path on every report sample.
- A focused window keeps polling even if the compositor reports it occluded,
  so live colours resume while the user is looking at the Lighting/Per-Key
  page instead of waiting indefinitely for an occlusion change.

## [0.7.3] - 2026-12-25

### Fixed

- Live preview no longer hides a failed live read behind a `Calibrated palette`
  badge. Root cause: Linux hidraw returns unnumbered `GET_FEATURE` reports as
  a 64-byte payload without the leading `0x00` report ID (Windows returns
  65 bytes), while the decoder only accepted 65 bytes. `decode_color_report`
  now accepts both the 65-byte Windows report and the 64-byte Linux payload,
  so the nine-block table becomes ready and the preview shows the real
  per-key colours. Raw response bytes are logged with `AK820_LIVE_DEBUG=1`
  (`raw16`, `live_connected`, `using_fallback`, `source`, `transport`).
- A connected keyboard now shows only real `GET_FEATURE` colours for every
  effect mode `00..19`; while the first complete table is pending the preview
  stays unlit (`Waiting for live GET_FEATURE`) and never displays simulated
  colours. Simulated palettes are restricted to offline/no-device previews
  and are labelled `OFFLINE FALLBACK` (with an explanatory caption); the
  `Calibrated palette` label was removed from the UI and translations.
  `--dry-run` no longer disables live preview reads (only writes), the
  preview repaints while waiting for data, and HID open errors are surfaced
  instead of being swallowed as "no device".
- Rebuilt the preview keyboard geometry 1:1 against the physical AK820 Pro:
  exploded F-row groups (`Esc | F1–F4 | F5–F8 | F9–F12 | Del`), 0.25u extra
  vertical gap below the F-row, standalone round Knob aligned to the right
  navigation column, a 0.5u bezel gap with `C/W/B` indicator LEDs between the
  15u typing block and `Home/PgUp/PgDn`, `Up` directly above `Down`, `TFT`
  directly right of `Up` and above `Right` in the navigation column, and a
  0.5u gap between the right `Ctrl` and the arrow cluster. Physical widths
  (`Bksp 2u`, `Tab 1.5u`, `\\ 1.5u`, `Caps 1.75u`, `Enter 2.25u`, shifts,
  `Space 6.25u`, 1.25u left modifiers, 1u right modifiers) and a compact
  aspect-preserving scale keep the whole Lighting page unclipped at
  1260×840.
- Added tests for 64-byte Linux payload decoding, all 20 effect modes rendered
  verbatim from live data (simulated palette call count zero), connected
  waiting state, offline-fallback labelling, clean single-colour static fill,
  static/colourful/06 palette separation, and exploded geometry/widths;
  captured static red, static colourful and glittering `GET_FEATURE` fixtures
  render live/offline screenshots.

## [0.7.2] - 2026-12-25

### Fixed

- Corrected the `GET_FEATURE` live RGB index layout against
  `ak820_final_bundle` / `ak820_device_to_host_frames.txt`: the 75% board has
  81 key LEDs matching the vendor `rgb-keyboard.xml` order (top row
  `Esc F1–F12 Del Knob`, no PrtSc). Removed the bogus `PrtSc = 0x6E` mapping
  and the inserted `0x6E` record that shifted every following per-key RGB
  table entry by one slot (`A` is back at record 45 / byte offset 180).
  Live address `0x6E` is decoded but ignored instead of colouring a phantom key.
- Lighting preview now never replaces fresh raw Device -> Host colours with
  local per-key overrides, fallback simulation or WB/gamma correction.
- Added a unit test that decodes the captured nine-block static `#FF0000`
  cycle (65 B = `00` + 16 × `[index, R, G, B]`) and asserts the exact red
  `[168, 0, 0]` on the correct physical keys, plus a test that `0x6E` is not
  mapped to any key.

## [0.7.1] - 2026-12-25

### Fixed

- Closing the window with `X` now actually hides to the system tray on Wayland
  desktops by selecting winit's X11/XWayland backend when `DISPLAY` is present
  (`winit`'s Wayland `Window::set_visible` is a no-op); restore sends
  `Visible(true)`, `Minimized(false)` and a repeated `Focus`, matching
  `lx-hub-next`'s `window.hide()`/`show()`/`unminimize()`/`set_focus()` flow.
- The tray handle reports real availability (SNI watcher required, spawn
  success checked). When the tray is unavailable or the window backend cannot
  hide, `X` closes the application normally instead of blocking silently, and
  `--minimized` falls back to a visible window.
- `GET_FEATURE` polling is fully gated: it runs only while the window is
  visible, not minimized/occluded and the `Lighting` or `Per-Key RGB` tab is
  open. Hiding to tray, minimizing or switching tabs releases the HID handle
  and issues zero requests; polling resumes on restore. A `requests` counter
  and `AK820_LIVE_DEBUG=1` transition log were added.
- Lighting layout changed to two columns: effect modes on the left, and on the
  right the wide live keyboard preview with the `Parameters` panel directly
  beneath it (controls left, colour picker right), so nothing is clipped at
  1260×840.
- Verified the 00..19 effect numbering/labels against `REPORT.md` and captured
  HID frames; added a test that checks every UI mode id is the byte sent in the
  lighting payload.

## [0.7.0] - 2026-12-25

### Added

- Live Device -> Host colour synchronization (`src/live_rgb.rs`): the GUI polls
  `GET_FEATURE` response reports (65 bytes = `00` + 16 × `[index, R, G, B]`,
  nine cyclically rotating blocks covering `0x00..0x8F`, ~6 Hz full table) in a
  background thread and previews the keyboard's real per-key colours when a
  device is connected.
- 82-key live index mapping (`0x00..0x51` / spread through `0x79`, including
  `PrtSc = 0x6E`) verified against the final capture bundle, shared with the
  confirmed per-key RGB upload table.
- Calibrated effect palettes (`CALIBRATED_PALETTES` in `src/lighting.rs`)
  derived from the bundle previews, used as fallback when the keyboard is
  disconnected or the app runs with `--dry-run`.
- Unit tests for the `GET_FEATURE` decoder (REPORT.md sample blocks, ACK and
  malformed rejection), 82-key mapping coverage, calibrated palettes, the
  live state merge/expiry cycle and EN/ZH translation completeness.
- Full Simplified Chinese interface translation regenerated into the bundled
  Noto Sans SC subset (461 glyphs); the UI now exposes only English and Chinese.

### Changed

- Studio theme polish: darker amber accent (`#D96B00`) with white text on
  primary buttons and active sidebar tabs, readable `Active:` profile label and
  Diagnostics table headers, subtle dark keycaps with coloured legends and
  clearer key geometry (`Space 6.25u`, right modifiers `1u`).
- Knob renders as a standalone round dial with the centred `Knob` label; the TFT
  tile is a readable square above the right arrow with the live clock.
- Lighting tab layout rebalanced so the Parameters panel and colour picker stay
  fully inside a 1260×840 window; the Single color option is disabled for
  `06_colourful` and `08_spectrum` (`NO_SINGLE_SUPPORT`).
- TFT editor simplified: timeline keeps `+`, `Duplicate`, trash and a small ms
  field (drag-and-drop reordering only), tools are a compact icon strip, the
  text input/size appear only after clicking `T`, Save/Export GIF are one
  button, and technical blob/source/path text is gone.
- Main tabs no longer show protocol jargon or internal paths; technical details
  remain in Diagnostics only. Tray menu labels follow the selected language.
- Bumped version to 0.7.0 across Cargo, Arch/Debian/Fedora packaging, website
  download links, docs and screenshots.

## [0.6.0] - 2026-12-25

### Added

- Complete **Studio** redesign of the native `egui`/`eframe` GUI: fixed sidebar
  navigation (`Przegląd`, `Podświetlenie`, `Per-Key RGB`, `Klawisze & Makra`,
  `Ekranik TFT`, `Ustawienia`, `Diagnostyka`, `O aplikacji`), context topbar
  with device/status mode, profile selector, save state and apply action,
  unified card/typography/accent design system, and independent scroll state
  for every tab.
- Interactive 75% keyboard widget (`src/gui/keyboard.rs`) with real key
  proportions, knob, TFT tile, per-key colours, action badges, selected key
  and changed-key markers, plus click and drag painting.
- Per-Key RGB editor (`src/gui/perkey.rs`): group selection (all, deselect,
  WASD, arrows, number row, F1–F12, modifiers), click/drag painting, eraser,
  fill selected, clear, 2D colour picker with hue/RGB/HEX/presets/recent and
  the confirmed `0x20 -> 8×64 B -> 0x02` upload.
- Rebuilt **Klawisze & Makra** tab (`src/gui/keys_tab.rs`, `src/gui/picker.rs`):
  selectable keyboard, physical key/combo recording, searchable categorised
  action picker (basic, function, numpad, multimedia, mouse, system combos,
  macros, disable), Base/Fn layers, default restore per key or whole keyboard,
  and a macro editor with recording, manual events, duplicate/delete and
  import/export.
- Shared colour picker (`src/gui/color_picker.rs`) reused by Lighting, Per-Key
  RGB and TFT: 2D saturation/value area, hue strip, RGB fields, validated HEX,
  quick swatches and recent-colour history.
- Diagnostics: version badge, frame category previews, copy report/copy frames
  and readable boxed hex frame dump; TFT timeline frame reordering, duplicate,
  delete and set-all-frames duration.

### Changed

- Lighting tab: all 20 effects fit at 1260×840, larger keyboard preview with
  scaled key labels, custom sliders, Colorful vs single colour, direction only
  for supported modes, and click-reactive preview pulses.
- TFT editor restyled to the Studio design system with clearer 1:1/zoomed
  preview, timeline thumbnails and controls, pencil/eraser/fill, text with
  font size, undo/redo, PNG/GIF import, Time Sync, GIF save/export and `0x72`
  upload.
- Settings and About refreshed: device (Sleep Time, Key Response, Win lock),
  application (tray, autostart, dry-run) and profile cards, clean changelog
  with styled version headings and no raw Markdown or tofu arrows.
- Topbar profile selector uses chips up to four profiles and a combo box above
  that; tray/close behavior preserved (X hides, tray/menu/Ctrl+Q quits).

### Fixed

- Pointer interactions on release now fall back to the context pointer
  position, fixing clicks on keyboard keys, TFT canvas, sliders and colour
  pickers.
- Diagnostics frame preview no longer nests a scroll area inside the page
  scroll, so all generated frames are reachable; labels inside two-column
  cards are no longer stretched/justified.
- `Ctrl+Q` is ignored while recording a key or macro; switching tabs cancels
  an in-progress recording.

## [0.5.1] - 2026-12-25

### Added

- Confirmed HID frames from the 2026-12-24 vendor captures wired into CLI and
  GUI: TFT PNG/GIF upload (`0x72` + 4097-byte screen reports → `0x02`,
  `ak820ctl tft-upload`), real-time per-key RGB table (`0x20` → 8×64 B →
  `0x02`, 128 `[light_index, R, G, B]` records, `ak820ctl per-key`), Sleep
  Time + Key Response Time transaction (`0x17` data frame, `ak820ctl
  power-settings`) and the five Lighting Direction bytes (`payload[11]` for
  scrolling, rolling, rotating, flowing, tilt).
- Rebuilt **Ekranik TFT** tab as a 3-column editor modelled on the original
  Windows app: LED preview with frame counter and Nowy/Importuj/Usuń, centre
  canvas with Edycja/Podgląd, grid, frame timeline with thumbnails and per-frame
  ms, text/font-size toolbar, add/duplicate/delete frame, brush/pencil, undo,
  fill/clear, right-side 2D colour picker + hue strip + R/G/B + swatches and
  Time Sync / Save GIF / Export GIF / Upload to keyboard actions.
- Settings tab Sleep Time and Key Response dropdowns send the confirmed HID
  transaction; PROTOCOL.md §3/§7.7–§7.10 document all new captures and README
  documents the new CLI commands.

### Changed

- RGB preview: `01 — static` is motionless for both single colour and rainbow
  (static rainbow columns left→right); `single` strictly uses the selected
  colour while `rgb` uses the multi-colour palette; Lighting Direction arrows
  (◀/▶ or ▲/▼) appear only for the five supporting modes and reverse motion;
  reactive modes fire a pulse on key click with an automatic periodic demo
  from the centre keys. Unit tests cover static motionlessness, single-colour
  strictness and direction reversal.
- All tabs and scrolling panels (including Settings and Diagnostics) use a
  visible vertical ScrollArea so bottom controls are reachable at 1260×840.
- Release notes in About are rendered as clean text (Markdown headings,
  fences, `**` and inline links stripped).

### Fixed

- Closing the window with the `X` button now hides to the system tray when
  `Chowaj do zasobnika po zamknięciu okna` is enabled (`ViewportCommand::
  CancelClose`); tray left-click / Otwórz restores it, Ctrl+Q or tray Zakończ
  exits fully.
- Keys & Macros preview shows the `TFT` label once (no duplicate `TFT TFT`).
- Sleep Time / Key Response controls in Settings are no longer clipped at
  1260×840.

## [0.5.0] - 2026-12-24

### Added

- `PROTOCOL.md` §7: captured host→device frames from the vendor Ajazz
  application (Beta 1.0.0.5, wired `0C45:8009`) with exact 65-byte payloads,
  opcodes `0x19`/`0x15` (macro write), `0x11` (keymap table write),
  `0x17` (Win lock), `0x20`/`0x01` (real-time per-key loop envelope),
  `GET_FEATURE` ACK (`payload[3] = 0x01`) and measured 37–105 ms gaps.
- Confirmed write templates in Rust and both frontends: macro write
  (`macro_confirmed_sequence`, CLI `macro-send`), keymap write
  (`keymap_confirmed_sequence`, CLI `keymap-send`) and Win lock
  (`win_lock_sequence`, CLI `win-lock on|off`, GUI checkbox sends immediately).
- GUI sends the confirmed templates from the Keys & Macros tab for the captured
  F6 macro (`F6 down 26 ms + F6 up 0 ms`, Once) and its F6 keymap assignment.
- Unit tests checking every captured macro/keymap frame byte-for-byte, Win lock
  value encoding and RGB preview axes.

### Changed

- Keyboard preview layout matches the physical 75% board: top row is
  `Esc F1–F12 PrtSc Del Knob` (no TFT tile), right column below Knob is
  `Home`, `PgUp`, `PgDn`, and the TFT tile moved to the lower-right corner
  directly under `PgDn`, right of `↑` and above `→`.
- RGB preview now drives effects from real key geometry (`x`/`y`): static +
  rainbow flows across columns left→right instead of rows, falling uses the
  vertical axis, scrolling/rolling/flowing use columns, outward/ripples use
  radial distance; modes without captured direction reference remain labelled
  for verification.
- GUI clarifies that TFT menu language is an application-UI-only setting
  (confirmed zero HID traffic), polling rate is absent from the vendor
  application, and sleep/backlight/debounce/clock-style frames were not
  captured; only Win lock HID is sent among hardware settings.
- TFT PNG/GIF upload stays disabled (capture loaded an image into the editor
  but never pressed Upload to keyboard); per-key RGB colours stay local
  (real-time loop envelope captured, colour payload not decoded).

### Fixed

- Sidebar and lighting notes use ASCII arrows (`->`) so protocol sequences
  render without missing-glyph boxes with the bundled fonts.

## [0.4.1] - 2026-12-24

### Changed

- Clock synchronization is now startup-only: `systemd/ak820-sync.timer` keeps a
  single `OnStartupSec=5s` trigger (no `OnUnitActiveSec=1h`, no `Persistent=true`)
  and udev still starts the oneshot `ak820-sync.service` on plug-in. The
  keyboard RTC keeps counting time after the initial sync, so no hourly refresh
  is needed. GUI status cards in `Przegląd` and `Diagnostyka`, `README.md` and
  both website languages now describe the startup + plug-in behavior and offer
  **Synchronizuj czas teraz**.
- Bumped to 0.4.1 across Cargo, Arch/Debian/Fedora packaging, website and docs.

### Fixed

- Sidebar navigation: vector icons and labels now live in separate columns
  (22 px gap) and the sidebar is slightly wider (240 px), so icons never touch
  or overlap the first letter of a label, including `O aplikacji / Aktualizacje`.
- Lighting tab: thin modern sliders with orange `#ff7a00` fill from the left
  and a small filled round handle; labels and values aligned in a Grid.
  `Efekt` and `Tryb koloru` dropdowns share one width in an aligned Grid, and
  quick colour presets are circular swatches with tooltips plus a clear active
  ring and checkmark.
- Sidebar device footer shows a distinct status dot (green `Połączono` / red
  `Brak urządzenia`) above `Ajazz AK820 Pro · 75%`, with clearer spacing and a
  separator.

## [0.4.0] - 2026-12-24

### Added

- Rebuilt the native egui GUI in the Ajazz AK820 Pro style: graphite dark
  palette with orange primary accents and a left sidebar with seven vector
  icons/tabs (`Przegląd`, `Podświetlenie`, `Ekranik TFT`, `Klawisze & Makra`,
  `Ustawienia`, `Diagnostyka`, `O aplikacji / Aktualizacje`), branded logo kept
  in its original colours.
- Dashboard cards for device status, quick actions (time sync, profile,
  brightness/mode) and the background `ak820-sync.timer` status; technical HID
  table (with radio selection) and raw systemd states moved to `Diagnostyka`.
- Live RGB keyboard preview (shared 75% + knob + TFT visual component) that
  simulates all 20 effects, colour, brightness, speed and direction, including
  white-balance R/G/B gains, gamma and a raw vs corrected preview switch.
- Per-key RGB painting on the preview, stored in the profile with a clear
  "Wymaga potwierdzenia ramki HID" status (`PROTOCOL.md` §7).
- Keymap editor with Base/Fn layers: target key, Ctrl/Shift/Alt/Super combos,
  media keys, mouse buttons, disabled action, or macro assignment; all local
  until remapping frames are captured/verified.
- Macro manager: create, rename, duplicate, delete, playback modes (once/hold/
  loop), event sequence editor with key down/up and delays.
- TFT image/GIF tab with 1:1 128×128 nearest-neighbour preview (1x–4x zoom),
  Play/Pause and frame counter, Fit/Crop/Stretch, speed/FPS, brightness,
  contrast and frame-limit controls, estimated RGB565 upload blob size vs the
  140-frame/256-byte header limits from `PROTOCOL.md` §5. Upload remains
  disabled pending hardware confirmation of the transfer path.
- Profiles (`~/.config/ak820-linux/profiles/<name>.json`) with add/switch and
  JSON/TOML import/export; application settings in
  `~/.config/ak820-linux/app.json`.
- `StatusNotifierItem` system tray (ksni): close-to-tray (default ON), left
  click restore/hide, menu with Open, active profile submenu, Sync time now and
  Quit; Ctrl+Q quits. `--minimized` starts hidden.
- XDG autostart management for `~/.config/autostart/ak820-linux.desktop`,
  with start-minimized option and automatic clock sync on app startup
  (`sync_clock_on_start`, default ON).
- Hardware settings UI (TFT menu language English/中文 — bundled Noto Sans SC
  subset with OFL license, Win lock, sleep/backlight timeouts, polling rate,
  debounce, TFT clock style); stored locally with pending HID-frame badges.
- In-app updates tab: background check against GitHub Releases, manual
  "Sprawdź teraz", release notes, detected install method, verified download
  and installation (SHA-256SUMS + Ed25519 signature, package managers via
  pkexec, atomic binary/AppImage replacement, local verified fallback),
  changelog and restart prompt.

### Fixed

- Replaced the duplicated Dry-run toggle with a single Settings control and
  removed the missing-glyph `▯` from the HID selection column.

### Changed

- Bumped to 0.4.0 across Cargo, Arch/Debian/Fedora packaging, CI/website
  version links, docs and release notes. `ak820ctl` CLI and `config.toml`
  remain backward compatible.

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

- Official one-command installer at `https://ak820.atomcode.pl/install.sh`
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

[0.4.0]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.4.0
[0.3.1]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.3.1
[0.3.0]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.3.0
[0.1.0]: https://github.com/Atom-66/AK820-Linux/releases/tag/v0.1.0
