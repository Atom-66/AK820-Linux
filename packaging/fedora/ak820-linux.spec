%global debug_package %{nil}
%global _build_id_links none

Name:           ak820-linux
Version:        0.8.1
Release:        1
Summary:        AK820-Linux native GUI + CLI for Ajazz AK820 Pro backlight and TFT clock
License:        GPL-3.0-or-later
URL:            https://ak820.atomcode.pl
Source0:        ak820-linux-%{version}-x86_64-linux.tar.gz
BuildArch:      x86_64
AutoReqProv:    no
Requires:       glibc
Requires:       systemd-libs
Requires:       hicolor-icon-theme
Requires:       libX11
Requires:       libXcursor
Requires:       libXi
Requires:       libXrandr
Requires:       libXinerama
Requires:       libxkbcommon
Requires:       libxkbcommon-x11
Requires:       libglvnd-glx
Requires:       wayland-libs-client
Requires:       openssl
Obsoletes:      ak820ctl < 0.3.0
Conflicts:      ak820ctl < 0.3.0

%description
AK820-Linux provides a lightweight native egui GUI (ak820-linux) and a small
CLI (ak820ctl) for the Ajazz AK820 Pro keyboard, covering RGB lighting, the TFT
screen clock, profile configuration and an event-driven udev/systemd user timer
that keeps the clock in sync without a resident daemon.

%prep
%setup -q -n ak820-linux-%{version}

%build

%install
mkdir -p %{buildroot}
cp -a usr %{buildroot}/

%files
/usr/bin/ak820ctl
/usr/bin/ak820-linux
/usr/lib/udev/rules.d/99-ajazz-ak820-pro.rules
/usr/lib/systemd/user/ak820-sync.service
/usr/lib/systemd/user/ak820-sync.timer
/usr/lib/systemd/user-preset/90-ak820-linux.preset
/usr/share/applications/ak820-linux.desktop
/usr/share/ak820-linux/ak820-linux-autostart.desktop
/usr/share/icons/hicolor/scalable/apps/ak820-linux.svg
/usr/share/icons/hicolor/16x16/apps/ak820-linux.png
/usr/share/icons/hicolor/24x24/apps/ak820-linux.png
/usr/share/icons/hicolor/32x32/apps/ak820-linux.png
/usr/share/icons/hicolor/48x48/apps/ak820-linux.png
/usr/share/icons/hicolor/64x64/apps/ak820-linux.png
/usr/share/icons/hicolor/128x128/apps/ak820-linux.png
/usr/share/icons/hicolor/192x192/apps/ak820-linux.png
/usr/share/icons/hicolor/256x256/apps/ak820-linux.png
/usr/share/icons/hicolor/512x512/apps/ak820-linux.png
/usr/share/licenses/ak820-linux/LICENSE
/usr/share/doc/ak820-linux/README.md
/usr/share/doc/ak820-linux/CHANGELOG.md
/usr/share/doc/ak820-linux/PROTOCOL.md
/usr/share/doc/ak820-linux/OFL-NotoSansSC.txt
/usr/share/doc/ak820-linux/ak820-cjk-subset.otf

%changelog
* Tue Dec 29 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.8.1-1
- Fix post-update Restart now: release gui.lock and stop preview polling
  before launching the replacement through a detached delayed helper, and
  resolve the newly installed binary path instead of a deleted executable;
  the restarted instance now starts and holds gui.lock.
* Tue Dec 29 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.8.0-1
- Ship a default XDG autostart template (`Exec=ak820-linux --minimized`) and
  install it for first-time users so the app starts in the system tray;
  uninstall removes the entry.
- Rename the Settings switches to Start with system and Start minimized to
  tray, rewrite the autostart Exec immediately when either changes, and
  reconcile the switches with the actual desktop entry at startup.
- Accept `--tray` as an alias for `--minimized`.
* Sun Dec 27 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.8-1
- Make Apply lighting / Apply to keyboard reliable on the first click: hold
  the HID lock for the whole live-query cycle, pause polling through the full
  write plus post-write settle, add a 45 ms report gap, retry transient
  feature-report I/O and flush the final save ACK; extend the GUI hidraw wait
  to 3 s and retry a failed sequence once.
- Rename displayed effect labels to `single-on` / `single-off` (numeric
  profile/CLI compatibility preserved).
- Show post-update Restart now in a top action banner and update card header
  instead of below the About scroll.
* Sun Dec 27 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.7-1
- Serialize HID writes with per-user flock locks (`hid.lock`), skip the
  startup sync while the GUI owns the device (`gui.lock`) and debounce
  repeated udev/timer `ak820ctl apply` starts.
- Retry opening the hidraw control node for up to 5 s so login/hot-plug
  readiness delays no longer fail with "cannot open /dev/hidrawN".
- Trigger the udev user service only on real add events.
* Sat Dec 26 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.6-1
- Extend the live-preview pause settle time (`PAUSE_SETTLE_MS`) so an in-flight
  Save phase (`SAVE_DELAY_MS` + `04 02` commit + `QUERY_ACK_DELAY_MS`) or poll
  step finishes before the GUI opens the control HID interface for writes.
- Match the GUI lighting mode numbers 1:1 with the physical AK820 Pro TFT
  menu (`00`..`19`) while keeping wire mode IDs unchanged.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.5-1
- Fix live preview stuck forever: run the real vendor 04 F5 read transaction on
  the control collection (SET 04 F5 arg8=9, drain echo/ACK, 9 x 65-byte
  GET_FEATURE colour blocks, SET 04 02 commit + ACK) instead of passive
  GET_FEATURE reads that only returned zeros/echoes; remove multi-interface
  probing that hit EPIPE/zeros; add frame/phase tests.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.4-1
- Fix live preview stuck on "Waiting for live GET_FEATURE": probe all unique
  vendor HID collections (0xFFFF/0xFF68/0xFF13), rotate on invalid ACKs and
  lock onto the collection returning the nine-block colour table; show request
  and raw diagnostics, keep polling in a focused window.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.3-1
- Fix live preview on Linux: decode 64-byte hidraw GET_FEATURE payloads, log
  raw frames/status, never mask live failures as "Calibrated palette"; connected
  keyboards show only real device colours and offline palettes are explicitly
  labelled OFFLINE FALLBACK.
- Rebuild the preview keyboard 1:1 with physical AK820 Pro geometry: F-row
  groups, knob column, C/W/B LED gap, arrow cluster and TFT placement, exact
  key widths, fitting 1260x840.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.2-1
- Fix live GET_FEATURE RGB index mapping: 81 real key LEDs per vendor layout,
  remove bogus PrtSc/0x6E entry and per-key table slot shift; ignore 0x6E.
- Keep raw device colours in the Lighting preview over local fallbacks/correction;
  add real static-red capture decoding test.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.1-1
- Fix close button (X) to hide to the system tray on X11 and Wayland desktops via
  the X11/XWayland backend; close normally when the tray or hide backend is unavailable.
- Poll GET_FEATURE only while the visible window has Lighting or Per-Key RGB open;
  stop HID polling completely when hidden, minimized, occluded or on other tabs.
- Move Lighting Parameters directly below the wide keyboard preview in a 2-column layout
  that fits 1260x840 with nothing clipped; verify mode numbering 00..19 against REPORT.md.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.7.0-1
- Final UI/UX polish: readable white-on-orange contrast, fully contained Lighting
  parameters panel, standalone round knob and clearer TFT tile/keyboard proportions,
  EN/ZH-only interface with regenerated CJK font subset, declined technical jargon
  on main tabs, compact TFT timeline/icon tools and hidden text tool.
- Live Device -> Host RGB synchronization via GET_FEATURE (82-key mapping incl.
  PrtSc), calibrated fallback palettes, no single-colour mode for modes 06/08.
* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.6.0-1
- Complete Studio GUI redesign: sidebar/topbar design system, interactive 75% keyboard,
  Per-Key RGB editor, key/combo recorder with searchable action picker, macro editor,
  shared colour picker, diagnostics frame preview and TFT timeline improvements

* Fri Dec 25 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.5.1-1
- New TFT editor/upload, per-key RGB, Sleep/Key Response and Lighting Direction; tray/UI fixes

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.5.0-1
- Confirmed macro/keymap/Win lock HID templates, 75% layout and RGB preview axes

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.4.1-1
- Startup-only clock sync (no hourly timer refresh), clearer GUI status
  cards, and visual GUI fixes for sidebar icons, sliders, color swatches
  and lighting settings alignment.
* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.4.0-1
- Rebuild the native GUI in Ajazz style with sidebar, live RGB and TFT
  previews, keymap/macros, profiles, tray, autostart and verified updates.
* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.3.1-1
- Replace the logo pack with the corrected AK820-Linux assets (horizontal
  wordmark no longer shows the old ak820ctl name) and refresh packaged icons.

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.3.0-1
- Rename project, repository and GUI binary to AK820-Linux / ak820-linux;
  keep the ak820ctl CLI name for systemd/udev compatibility.
- New logo pack, app icons, desktop entry and config path
  (~/.config/ak820-linux/config.toml) with legacy profile migration.

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.3-1
- Installer exits 0 after --uninstall/--purge (EXIT trap cleanup with unset TMP).

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.2-1
- Declare all X11 cursor/input runtime dependencies so the native GUI starts on minimal installs.

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.1-1
- First published stable release: official one-command installer, signed
  checksums and native Arch/Fedora/Debian packages; RPM ships all icon sizes.

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.0-1
- Official one-command release installer with Ed25519-signed checksums and
  native Arch/Fedora/Debian packages.
- Shared config.toml profile, systemd user timer and native egui GUI.
