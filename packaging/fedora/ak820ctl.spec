%global debug_package %{nil}
%global _build_id_links none

Name:           ak820ctl
Version:        0.2.3
Release:        1
Summary:        Control Ajazz AK820 Pro backlight and TFT clock (CLI + native GUI)
License:        GPL-3.0-or-later
URL:            https://ak820.atomicmc.pl
Source0:        ak820ctl-%{version}-x86_64-linux.tar.gz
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

%description
Linux CLI and lightweight native egui GUI for the Ajazz AK820 Pro keyboard,
covering RGB lighting, the TFT screen clock, profile configuration and an
event-driven udev/systemd user timer that keeps the clock in sync without a
resident daemon.

%prep
%setup -q -n ak820ctl-%{version}

%build

%install
mkdir -p %{buildroot}
cp -a usr %{buildroot}/

%files
/usr/bin/ak820ctl
/usr/bin/ak820ctl-gui
/usr/lib/udev/rules.d/99-ajazz-ak820-pro.rules
/usr/lib/systemd/user/ak820-sync.service
/usr/lib/systemd/user/ak820-sync.timer
/usr/lib/systemd/user-preset/90-ak820ctl.preset
/usr/share/applications/ak820ctl-gui.desktop
/usr/share/icons/hicolor/scalable/apps/ak820ctl.svg
/usr/share/icons/hicolor/48x48/apps/ak820ctl.png
/usr/share/icons/hicolor/128x128/apps/ak820ctl.png
/usr/share/icons/hicolor/256x256/apps/ak820ctl.png
/usr/share/icons/hicolor/512x512/apps/ak820ctl.png
/usr/share/licenses/ak820ctl/LICENSE
/usr/share/doc/ak820ctl/README.md
/usr/share/doc/ak820ctl/CHANGELOG.md
/usr/share/doc/ak820ctl/PROTOCOL.md

%changelog
* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.3-1
- Installer exits 0 after --uninstall/--purge (EXIT trap cleanup with unset TMP).

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.3-1
- Declare all X11 cursor/input runtime dependencies so the native GUI starts on minimal installs.

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.1-1
- First published stable release: official one-command installer, signed
  checksums and native Arch/Fedora/Debian packages; RPM ships all icon sizes.

* Thu Dec 24 2026 Atom-66 <wojtekkrawiec66@gmail.com> - 0.2.0-1
- Official one-command release installer with Ed25519-signed checksums and
  native Arch/Fedora/Debian packages.
- Shared config.toml profile, systemd user timer and native egui GUI.
