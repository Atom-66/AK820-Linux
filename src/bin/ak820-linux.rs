//! `ak820-linux` — lightweight native egui frontend for the Ajazz AK820 Pro (AK820-Linux).
//!
//! Built only with `--features gui`; it shares the protocol, device and
//! profile code with the CLI. Closing the window ends the process and frees
//! all memory (no background daemon or tray icon).

use std::path::PathBuf;
use std::process::Command;

use ak820_linux::apply;
use ak820_linux::config::Config;
use ak820_linux::device;
use ak820_linux::protocol::{
    self, lighting_sequence, time_sequence, DateTime, Frame, Rgb, LIGHT_MODES, TFT_SLOT_MAX,
};
use eframe::egui;

const ACCENT: egui::Color32 = egui::Color32::from_rgb(255, 128, 0);
const APP_ICON_PNG: &[u8] = include_bytes!("../../packaging/icons/ak820-linux-256.png");

fn load_icon() -> Option<egui::IconData> {
    let image = image::load_from_memory(APP_ICON_PNG).ok()?.to_rgba8();
    let (width, height) = image.dimensions();
    Some(egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    })
}

fn load_icon_texture(ctx: &egui::Context, icon: &egui::IconData) -> egui::TextureHandle {
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    ctx.load_texture("ak820-linux-icon", image, egui::TextureOptions::LINEAR)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Status,
    Lighting,
    Tft,
    Keys,
    Settings,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Status,
        Tab::Lighting,
        Tab::Tft,
        Tab::Keys,
        Tab::Settings,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::Status => "Status",
            Tab::Lighting => "Podświetlenie",
            Tab::Tft => "Ekranik TFT",
            Tab::Keys => "Klawisze",
            Tab::Settings => "Ustawienia",
        }
    }
}

#[derive(Clone)]
struct UnitStatus {
    active: String,
    enabled: String,
}

impl UnitStatus {
    fn fetch(unit: &str) -> Self {
        Self {
            active: systemctl(&["is-active", unit]),
            enabled: systemctl(&["is-enabled", unit]),
        }
    }

    fn is_enabled(&self) -> bool {
        self.enabled == "enabled"
    }
}

fn systemctl(args: &[&str]) -> String {
    match Command::new("systemctl").arg("--user").args(args).output() {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if text.is_empty() {
                let err = String::from_utf8_lossy(&output.stderr).trim().to_owned();
                if err.is_empty() {
                    format!("exit {}", output.status.code().unwrap_or(-1))
                } else {
                    err
                }
            } else {
                text
            }
        }
        Err(error) => format!("niedostępny ({error})"),
    }
}

struct PreviewImage {
    texture: egui::TextureHandle,
    size: [usize; 2],
    format: String,
}

struct KeyDef {
    label: &'static str,
    width: f32,
}

const fn k(label: &'static str, width: f32) -> KeyDef {
    KeyDef { label, width }
}

const KEY_ROWS: [&[KeyDef]; 6] = [
    &[
        k("Esc", 1.0),
        k("F1", 1.0),
        k("F2", 1.0),
        k("F3", 1.0),
        k("F4", 1.0),
        k("F5", 1.0),
        k("F6", 1.0),
        k("F7", 1.0),
        k("F8", 1.0),
        k("F9", 1.0),
        k("F10", 1.0),
        k("F11", 1.0),
        k("F12", 1.0),
        k("PrtSc", 1.0),
        k("Del", 1.0),
        k("Knob", 1.0),
    ],
    &[
        k("~", 1.0),
        k("1", 1.0),
        k("2", 1.0),
        k("3", 1.0),
        k("4", 1.0),
        k("5", 1.0),
        k("6", 1.0),
        k("7", 1.0),
        k("8", 1.0),
        k("9", 1.0),
        k("0", 1.0),
        k("-", 1.0),
        k("=", 1.0),
        k("Bksp", 2.0),
        k("Home", 1.0),
    ],
    &[
        k("Tab", 1.5),
        k("Q", 1.0),
        k("W", 1.0),
        k("E", 1.0),
        k("R", 1.0),
        k("T", 1.0),
        k("Y", 1.0),
        k("U", 1.0),
        k("I", 1.0),
        k("O", 1.0),
        k("P", 1.0),
        k("[", 1.0),
        k("]", 1.0),
        k("\\", 1.5),
        k("PgUp", 1.0),
    ],
    &[
        k("CapsLock", 1.75),
        k("A", 1.0),
        k("S", 1.0),
        k("D", 1.0),
        k("F", 1.0),
        k("G", 1.0),
        k("H", 1.0),
        k("J", 1.0),
        k("K", 1.0),
        k("L", 1.0),
        k(";", 1.0),
        k("'", 1.0),
        k("Enter", 2.25),
        k("PgDn", 1.0),
    ],
    &[
        k("Shift", 2.25),
        k("Z", 1.0),
        k("X", 1.0),
        k("C", 1.0),
        k("V", 1.0),
        k("B", 1.0),
        k("N", 1.0),
        k("M", 1.0),
        k(",", 1.0),
        k(".", 1.0),
        k("/", 1.0),
        k("Shift", 1.75),
        k("Up", 1.0),
        k("End", 1.0),
    ],
    &[
        k("Ctrl", 1.25),
        k("Win", 1.25),
        k("Alt", 1.25),
        k("Space", 5.5),
        k("Alt", 1.25),
        k("Fn", 1.25),
        k("Ctrl", 1.25),
        k("Left", 1.0),
        k("Down", 1.0),
        k("Right", 1.0),
    ],
];

const ROW_UNITS: f32 = 16.0;

struct GuiApp {
    icon_texture: Option<egui::TextureHandle>,
    config_path: PathBuf,
    config: Config,
    saved_config: Config,
    tab: Tab,
    dry_run: bool,
    status: String,
    last_dump: Option<String>,
    interfaces: Vec<device::Interface>,
    selected_key: Option<String>,
    keymap_edit: String,
    timer: UnitStatus,
    service: UnitStatus,
    preview: Option<PreviewImage>,
    preview_error: Option<String>,
    preview_path: String,
    load_error: Option<String>,
}

impl GuiApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config_path = Config::default_path();
        let (config, load_error) = match Config::load_migrating(&config_path) {
            Ok(Some(config)) => (config, None),
            Ok(None) => (Config::default(), None),
            Err(error) => (Config::default(), Some(error)),
        };
        let icon_texture = load_icon().map(|icon| load_icon_texture(&cc.egui_ctx, &icon));
        let mut app = Self {
            icon_texture,
            config_path,
            saved_config: config.clone(),
            config,
            tab: Tab::Status,
            dry_run: false,
            status: "Gotowe. Uruchomiono w trybie bez zapisu ramek (dry-run wyłączony).".to_owned(),
            last_dump: None,
            interfaces: Vec::new(),
            selected_key: None,
            keymap_edit: String::new(),
            timer: UnitStatus {
                active: "?".to_owned(),
                enabled: "?".to_owned(),
            },
            service: UnitStatus {
                active: "?".to_owned(),
                enabled: "?".to_owned(),
            },
            preview: None,
            preview_error: None,
            preview_path: String::new(),
            load_error,
        };
        app.refresh_devices();
        app.refresh_units();
        if let Some(error) = app.load_error.clone() {
            app.status = format!("Błąd konfiguracji: {error}");
        }
        app.refresh_preview(&cc.egui_ctx);
        app
    }

    fn refresh_devices(&mut self) {
        match device::api() {
            Ok(api) => self.interfaces = device::find_interfaces(&api),
            Err(error) => {
                self.interfaces.clear();
                self.status = error;
            }
        }
    }

    fn refresh_units(&mut self) {
        self.timer = UnitStatus::fetch("ak820-sync.timer");
        self.service = UnitStatus::fetch("ak820-sync.service");
    }

    fn refresh_preview(&mut self, ctx: &egui::Context) {
        let path = self.config.tft.last_image.trim().to_owned();
        self.preview = None;
        self.preview_error = None;
        self.preview_path = path.clone();
        if path.is_empty() {
            return;
        }
        match load_preview(&path, ctx) {
            Ok(preview) => {
                self.status = format!(
                    "Wczytano podgląd: {} ({}×{}, {})",
                    path, preview.size[0], preview.size[1], preview.format
                );
                self.preview = Some(preview);
            }
            Err(error) => self.preview_error = Some(error),
        }
    }

    fn save_config(&mut self) -> bool {
        match self.config.save(&self.config_path) {
            Ok(()) => {
                self.saved_config = self.config.clone();
                self.status = format!("Zapisano profil: {}", self.config_path.display());
                true
            }
            Err(error) => {
                self.status = format!("Nie zapisano profilu: {error}");
                false
            }
        }
    }

    fn send_frames(&mut self, frames: &[Frame], what: &str) {
        if self.dry_run {
            let dump = apply::frame_dump(frames);
            self.last_dump = Some(dump);
            self.status = format!(
                "Dry-run: {what} — {} ramek, nic nie wysłano do urządzenia.",
                frames.len()
            );
            return;
        }
        match self.transmit(frames) {
            Ok(()) => {
                self.last_dump = None;
                self.status = format!("{what}: wysłano {} ramek.", frames.len());
            }
            Err(error) => {
                self.status = format!("{what}: błąd — {error}");
            }
        }
    }

    fn transmit(&mut self, frames: &[Frame]) -> Result<(), String> {
        let api = device::api()?;
        self.interfaces = device::find_interfaces(&api);
        let interface = device::select_control(&self.interfaces).ok_or_else(|| {
            "nie wykryto interfejsu Ajazz AK820 Pro (sprawdź kabel i regułę udev)".to_owned()
        })?;
        let hid = device::open_interface(&api, interface)?;
        device::send_sequence(&hid, frames)
    }

    fn sync_time_now(&mut self) {
        let slot = self.config.tft.slot;
        let frames = time_sequence(slot, DateTime::now_local());
        self.send_frames(&frames, &format!("Synchronizacja czasu (slot {slot})"));
    }

    fn apply_profile(&mut self) {
        if !self.save_config() {
            return;
        }
        match apply::config_frames(&self.config) {
            Ok(frames) => self.send_frames(&frames, "Zastosowanie profilu"),
            Err(error) => self.status = format!("Nieprawidłowy profil: {error}"),
        }
    }

    fn apply_lighting(&mut self) {
        let Some(rgb) = self.config.rgb().ok() else {
            self.status = "Nieprawidłowy kolor RGB (oczekiwano #RRGGBB).".to_owned();
            return;
        };
        if let Err(error) = self.config.validate() {
            self.status = format!("Nieprawidłowy profil: {error}");
            return;
        }
        if !self.save_config() {
            return;
        }
        let frames = lighting_sequence(
            self.config.rgb_mode,
            rgb,
            self.config.rgb_color_mode,
            self.config.brightness,
            self.config.speed,
            self.config.direction,
        );
        self.send_frames(&frames, "Podświetlenie");
    }

    fn enable_timer(&mut self) {
        let result = systemctl(&["enable", "--now", "ak820-sync.timer"]);
        self.refresh_units();
        self.status = format!("systemctl --user enable --now ak820-sync.timer: {result}");
    }

    fn disable_timer(&mut self) {
        let result = systemctl(&["disable", "--now", "ak820-sync.timer"]);
        self.refresh_units();
        self.status = format!("systemctl --user disable --now ak820-sync.timer: {result}");
    }

    fn top_bar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::top("top").show(root_ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(texture) = &self.icon_texture {
                    ui.add(
                        egui::Image::new((texture.id(), egui::vec2(24.0, 24.0)))
                            .maintain_aspect_ratio(true),
                    );
                }
                ui.heading("AK820-Linux");
                ui.separator();
                for tab in Tab::ALL {
                    if ui.selectable_label(self.tab == tab, tab.label()).clicked() {
                        self.tab = tab;
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.dry_run, "Dry-run")
                    .on_hover_text("Buduje i pokazuje ramki bez wysyłania ich do klawiatury");
                if self.config != self.saved_config {
                    ui.colored_label(egui::Color32::from_rgb(255, 190, 0), "● niezapisane zmiany");
                }
            });
            ui.add_space(4.0);
        });
    }

    fn status_bar(&mut self, root_ui: &mut egui::Ui) {
        egui::Panel::bottom("status").show(root_ui, |ui| {
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(&self.status);
            });
            ui.add_space(2.0);
        });
    }

    fn show_dump(&self, ui: &mut egui::Ui) {
        if let Some(dump) = &self.last_dump {
            ui.collapsing("Ramki (dry-run)", |ui| {
                egui::ScrollArea::both().max_height(150.0).show(ui, |ui| {
                    ui.monospace(dump);
                });
            });
        }
    }

    fn tab_status(&mut self, ui: &mut egui::Ui) {
        ui.heading("Status urządzenia");
        ui.add_space(4.0);
        let mut refresh = false;
        if ui.button("Odśwież urządzenia").clicked() {
            refresh = true;
        }
        if refresh {
            self.refresh_devices();
        }
        ui.add_space(4.0);

        if self.interfaces.is_empty() {
            ui.colored_label(
                egui::Color32::from_rgb(220, 90, 90),
                "Nie wykryto urządzenia Ajazz AK820 Pro (VID 0c45, PID 8009/800a/fdfd).",
            );
            ui.label("Sprawdź połączenie USB/dongle oraz regułę udev.");
        } else {
            let selected = device::select_control(&self.interfaces).map(|i| i.path.as_c_str());
            egui::Grid::new("device_grid").striped(true).show(ui, |ui| {
                ui.strong("Wybór");
                ui.strong("Ścieżka");
                ui.strong("VID:PID");
                ui.strong("Interfejs");
                ui.strong("Usage page/usage");
                ui.strong("Produkt");
                ui.end_row();
                for interface in &self.interfaces {
                    let mark = if selected == Some(interface.path.as_c_str()) {
                        "★"
                    } else {
                        ""
                    };
                    ui.label(mark);
                    ui.monospace(interface.path_display());
                    ui.monospace(format!(
                        "{:04x}:{:04x}",
                        interface.vendor_id, interface.product_id
                    ));
                    ui.monospace(format!("iface {}", interface.interface));
                    ui.monospace(format!(
                        "0x{:04x}/0x{:04x}",
                        interface.usage_page, interface.usage
                    ));
                    ui.label(interface.product.as_deref().unwrap_or("-"));
                    ui.end_row();
                }
            });
        }

        ui.add_space(12.0);
        ui.heading("Synchronizacja zegara");
        ui.horizontal(|ui| {
            ui.label("Slot ekranu:");
            ui.add(
                egui::DragValue::new(&mut self.config.tft.slot)
                    .range(1..=TFT_SLOT_MAX)
                    .speed(0.1),
            );
        });
        if ui
            .add(
                egui::Button::new(
                    egui::RichText::new("Synchronizuj czas teraz").color(egui::Color32::BLACK),
                )
                .fill(ACCENT),
            )
            .clicked()
        {
            self.sync_time_now();
        }

        ui.add_space(12.0);
        ui.heading("Usługa i timer systemd --user");
        if ui.button("Odśwież status usług").clicked() {
            self.refresh_units();
        }
        egui::Grid::new("units_grid")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.strong("Jednostka");
                ui.strong("Stan");
                ui.end_row();
                ui.monospace("ak820-sync.timer");
                ui.monospace(unit_summary(&self.timer));
                ui.end_row();
                ui.monospace("ak820-sync.service");
                ui.monospace(unit_summary(&self.service));
                ui.end_row();
            });

        ui.add_space(10.0);
        ui.checkbox(
            &mut self.dry_run,
            "Tryb Dry-run (bezpieczne testy bez wysyłania ramek)",
        );
        self.show_dump(ui);
    }

    fn tab_lighting(&mut self, ui: &mut egui::Ui) {
        ui.heading("Podświetlenie RGB");
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            ui.label("Efekt:");
            let current = protocol::light_mode_name(self.config.rgb_mode)
                .map(|name| name.to_owned())
                .unwrap_or_else(|| format!("?{}", self.config.rgb_mode));
            egui::ComboBox::from_id_salt("rgb_mode")
                .selected_text(format!("{:02} — {current}", self.config.rgb_mode))
                .width(220.0)
                .show_ui(ui, |ui| {
                    for (id, name) in LIGHT_MODES.iter().enumerate() {
                        ui.selectable_value(
                            &mut self.config.rgb_mode,
                            id as u8,
                            format!("{id:02} — {name}"),
                        );
                    }
                });
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Kolor:");
            let parsed = self.config.rgb().unwrap_or(Rgb {
                r: 255,
                g: 128,
                b: 0,
            });
            let mut srgb = [parsed.r, parsed.g, parsed.b];
            let picker = egui::color_picker::color_edit_button_srgb(ui, &mut srgb);
            if picker.changed() {
                self.config.rgb_color = format!("#{:02x}{:02x}{:02x}", srgb[0], srgb[1], srgb[2]);
            }
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.config.rgb_color)
                    .desired_width(90.0)
                    .hint_text("#RRGGBB"),
            );
            if !edit.changed() && self.config.rgb().is_err() {
                ui.colored_label(egui::Color32::from_rgb(220, 90, 90), "nieprawidłowy HEX");
            }
            ui.label(format!("RGB({}, {}, {})", srgb[0], srgb[1], srgb[2]));
        });

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Tryb koloru:");
            egui::ComboBox::from_id_salt("rgb_color_mode")
                .selected_text(match self.config.rgb_color_mode {
                    0 => "Jednolity kolor",
                    _ => "Tęcza (rainbow)",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.config.rgb_color_mode, 0, "Jednolity kolor");
                    ui.selectable_value(&mut self.config.rgb_color_mode, 1, "Tęcza (rainbow)");
                });
        });

        ui.add_space(8.0);
        ui.add(
            egui::Slider::new(
                &mut self.config.brightness,
                0..=protocol::LIGHT_BRIGHTNESS_MAX,
            )
            .text("Jasność"),
        );
        ui.add(
            egui::Slider::new(&mut self.config.speed, 0..=protocol::LIGHT_SPEED_MAX)
                .text("Prędkość efektu"),
        );
        ui.add(
            egui::Slider::new(
                &mut self.config.direction,
                0..=protocol::LIGHT_DIRECTION_MAX,
            )
            .text("Kierunek"),
        );

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Zastosuj i zapisz").color(egui::Color32::BLACK),
                    )
                    .fill(ACCENT),
                )
                .clicked()
            {
                self.apply_lighting();
            }
            if ui.button("Zapisz sam profil").clicked() {
                self.save_config();
            }
        });

        ui.add_space(10.0);
        self.show_dump(ui);
        ui.colored_label(
            egui::Color32::GRAY,
            "Efekty i kolory pochodzą z tabeli rgb-keyboard.xml (PROTOCOL.md §3).",
        );
    }

    fn tab_tft(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ekranik TFT");
        ui.add_space(8.0);
        ui.label("Zegar na ekraniku jest synchronizowany z lokalnym czasem systemowym.");
        ui.horizontal(|ui| {
            ui.label("Slot:");
            ui.add(
                egui::DragValue::new(&mut self.config.tft.slot)
                    .range(1..=TFT_SLOT_MAX)
                    .speed(0.1),
            );
            if ui.button("Synchronizuj czas teraz").clicked() {
                self.sync_time_now();
            }
        });

        ui.add_space(14.0);
        ui.heading("Obraz / GIF");
        ui.colored_label(
            egui::Color32::from_rgb(255, 170, 0),
            "W trakcie weryfikacji protokołu — przesyłanie obrazu/GIF-a do TFT jest zablokowane.",
        );
        ui.label(
            "Protokół z PROTOCOL.md §5 nie został jeszcze potwierdzony na sprzęcie, więc aplikacja \
             nie wysyła nieznanych ramek. Wybraną ścieżkę można zapisać w profilu.",
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Ścieżka:");
            ui.add(
                egui::TextEdit::singleline(&mut self.config.tft.last_image)
                    .desired_width(420.0)
                    .hint_text("/ścieżka/do/obrazu.png lub .gif"),
            );
            if ui.button("Wczytaj podgląd").clicked() {
                let path = self.config.tft.last_image.trim().to_owned();
                match load_preview(&path, ui.ctx()) {
                    Ok(preview) => {
                        self.status = format!(
                            "Wczytano podgląd: {} ({}×{}, {})",
                            path, preview.size[0], preview.size[1], preview.format
                        );
                        self.preview = Some(preview);
                        self.preview_error = None;
                        self.preview_path = path;
                    }
                    Err(error) => {
                        self.preview = None;
                        self.preview_path = path;
                        self.preview_error = Some(error);
                    }
                }
            }
            if ui.button("Wyczyść").clicked() {
                self.config.tft.last_image.clear();
                self.preview = None;
                self.preview_error = None;
                self.preview_path.clear();
            }
        });
        ui.label("Możesz też przeciągnąć plik obrazu/GIF wprost na okno.");
        if self.preview.is_some() || self.preview_error.is_some() {
            if ui.button("Zapisz ścieżkę w profilu").clicked() {
                self.save_config();
            }
        } else if ui.button("Zapisz profil").clicked() {
            self.save_config();
        }

        ui.add_space(10.0);
        if let Some(error) = &self.preview_error {
            ui.colored_label(egui::Color32::from_rgb(220, 90, 90), error);
        }
        if let Some(preview) = &self.preview {
            let max_dim = preview.size[0].max(preview.size[1]).max(1) as f32;
            let scale = (256.0 / max_dim).min(2.0);
            let size = egui::vec2(
                preview.size[0] as f32 * scale,
                preview.size[1] as f32 * scale,
            );
            ui.add(
                egui::Image::new(egui::load::SizedTexture::new(preview.texture.id(), size))
                    .corner_radius(4.0),
            );
            ui.label(format!(
                "{}×{} px, {} — podgląd pierwszej klatki",
                preview.size[0], preview.size[1], preview.format
            ));
        }

        ui.add_space(10.0);
        ui.add_enabled(
            false,
            egui::Button::new("Wyślij obraz do TFT (protokół w weryfikacji)"),
        );
    }

    fn tab_keys(&mut self, ui: &mut egui::Ui) {
        ui.heading("Klawisze / makra (75%)");
        ui.label(
            "Szkielet mapowania 75% (82 klawisze + pokrętło). Protokół remapowania (opcode 0x11, \
             0x23, 0x27) nie jest jeszcze opisany w PROTOCOL.md §7, więc zmiany zapisują się \
             wyłącznie w profilu lokalnym — nic nie jest wysyłane do klawiatury.",
        );
        ui.add_space(8.0);

        let mut clicked_key: Option<&'static str> = None;
        let avail = ui.available_width().max(640.0);
        let gap = 3.0;
        let unit = ((avail - gap * ROW_UNITS) / ROW_UNITS).max(18.0);
        let height = 34.0;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            for row in KEY_ROWS {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
                    for key in row {
                        let mapped = self.config.keymaps.get(key.label);
                        let text = match mapped {
                            Some(mapping) => format!("{}→{}", key.label, mapping),
                            None => key.label.to_owned(),
                        };
                        let selected = self.selected_key.as_deref() == Some(key.label);
                        let mut rich = egui::RichText::new(text).size(if mapped.is_some() {
                            9.0
                        } else {
                            10.0
                        });
                        if mapped.is_some() {
                            rich = rich.color(ACCENT);
                        }
                        let button = egui::Button::new(rich)
                            .min_size(egui::vec2(unit * key.width, height))
                            .selected(selected);
                        let response = ui.add(button);
                        if response.clicked() {
                            clicked_key = Some(key.label);
                        }
                        if let Some(mapping) = mapped {
                            response.on_hover_text(format!("{} → {}", key.label, mapping));
                        }
                    }
                });
                ui.add_space(gap);
            }
        });

        if let Some(label) = clicked_key {
            self.selected_key = Some(label.to_owned());
            self.keymap_edit = self.config.keymaps.get(label).cloned().unwrap_or_default();
        }

        ui.add_space(8.0);
        if let Some(selected) = self.selected_key.clone() {
            ui.horizontal(|ui| {
                ui.strong(format!("Klawisz: {selected}"));
                ui.label("Mapowanie:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.keymap_edit)
                        .desired_width(180.0)
                        .hint_text("np. Esc / MediaPlayPause"),
                );
            });
            ui.horizontal(|ui| {
                if ui.button("Zapisz mapowanie w profilu").clicked() {
                    let value = self.keymap_edit.trim().to_owned();
                    if value.is_empty() {
                        self.config.keymaps.remove(&selected);
                    } else {
                        self.config.keymaps.insert(selected.clone(), value);
                    }
                    self.save_config();
                }
                if ui.button("Usuń mapowanie").clicked() {
                    self.config.keymaps.remove(&selected);
                    self.keymap_edit.clear();
                    self.save_config();
                }
            });
        } else {
            ui.colored_label(
                egui::Color32::GRAY,
                "Kliknij klawisz, aby edytować wpis w profilu.",
            );
        }

        if !self.config.keymaps.is_empty() {
            ui.add_space(8.0);
            ui.collapsing(
                format!("Mapowania w profilu ({})", self.config.keymaps.len()),
                |ui| {
                    for (key, value) in &self.config.keymaps {
                        ui.monospace(format!("{key} → {value}"));
                    }
                },
            );
        }
    }

    fn tab_settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Ustawienia / Tło");
        ui.add_space(8.0);
        ui.label("Włączanie i wyłączanie timera systemd --user:");
        let mut timer_on = self.timer.is_enabled();
        if ui
            .checkbox(&mut timer_on, "Timer ak820-sync.timer włączony")
            .changed()
        {
            if timer_on {
                self.enable_timer();
            } else {
                self.disable_timer();
            }
        }
        ui.horizontal(|ui| {
            if ui.button("Włącz timer (enable --now)").clicked() {
                self.enable_timer();
            }
            if ui.button("Wyłącz timer (disable --now)").clicked() {
                self.disable_timer();
            }
            if ui.button("Odśwież status").clicked() {
                self.refresh_units();
            }
        });
        ui.colored_label(
            if self.timer.is_enabled() {
                egui::Color32::from_rgb(120, 200, 120)
            } else {
                egui::Color32::GRAY
            },
            format!(
                "ak820-sync.timer: {} / {}, ak820-sync.service: {}",
                self.timer.active, self.timer.enabled, self.service.active
            ),
        );
        ui.label(
            "Timer jest jednorazowy (Type=oneshot) — brak procesu w tle; wyzwalany przy starcie \
             i co godzinę, aby zegar TFT nie rozjechał się po uśpieniu.",
        );

        ui.add_space(14.0);
        ui.heading("Profil");
        ui.horizontal(|ui| {
            ui.label("Ścieżka konfiguracji:");
            ui.monospace(self.config_path.display().to_string());
        });
        ui.horizontal(|ui| {
            if ui.button("Zapisz konfigurację").clicked() {
                self.save_config();
            }
            if ui
                .add(
                    egui::Button::new(
                        egui::RichText::new("Zastosuj profil przy starcie")
                            .color(egui::Color32::BLACK),
                    )
                    .fill(ACCENT),
                )
                .on_hover_text("Zapisuje profil i włącza ak820-sync.timer")
                .clicked()
                && self.save_config()
            {
                self.enable_timer();
            }
            if ui.button("Zastosuj teraz").clicked() {
                self.apply_profile();
            }
        });

        ui.add_space(14.0);
        ui.heading("Podgląd config.toml");
        match self.config.to_toml() {
            Ok(text) => {
                egui::ScrollArea::vertical()
                    .max_height(180.0)
                    .show(ui, |ui| {
                        ui.monospace(text);
                    });
            }
            Err(error) => {
                ui.colored_label(
                    egui::Color32::from_rgb(220, 90, 90),
                    format!("Profil niepoprawny: {error}"),
                );
            }
        }
        self.show_dump(ui);
    }
}

fn unit_summary(status: &UnitStatus) -> String {
    format!("{} / {}", status.active, status.enabled)
}

fn load_preview(path: &str, ctx: &egui::Context) -> Result<PreviewImage, String> {
    if path.trim().is_empty() {
        return Err("Nie wybrano pliku.".to_owned());
    }
    let reader = image::ImageReader::open(path)
        .map_err(|e| format!("Nie można otworzyć {path}: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("Nie można rozpoznać formatu {path}: {e}"))?;
    let format = reader
        .format()
        .map(|format| format!("{format:?}").to_uppercase())
        .unwrap_or_else(|| "?".to_owned());
    let decoded = reader
        .decode()
        .map_err(|e| format!("Nie można zdekodować {path}: {e}"))?;
    let width = decoded.width() as usize;
    let height = decoded.height() as usize;
    if width == 0 || height == 0 {
        return Err(format!("Obraz {path} ma zerowy rozmiar."));
    }
    let rgba = decoded.to_rgba8();
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([width, height], rgba.as_raw().as_slice());
    let texture = ctx.load_texture("tft_preview", color_image, egui::TextureOptions::LINEAR);
    Ok(PreviewImage {
        texture,
        size: [width, height],
        format,
    })
}

impl eframe::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        for path in dropped {
            self.config.tft.last_image = path.display().to_string();
            self.tab = Tab::Tft;
            self.refresh_preview(&ctx);
        }

        self.top_bar(ui);
        self.status_bar(ui);

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match self.tab {
                    Tab::Status => self.tab_status(ui),
                    Tab::Lighting => self.tab_lighting(ui),
                    Tab::Tft => self.tab_tft(ui),
                    Tab::Keys => self.tab_keys(ui),
                    Tab::Settings => self.tab_settings(ui),
                });
        });
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version" || arg == "-V") {
        println!("ak820-linux {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "ak820-linux {}\n\n\
             AK820-Linux native GUI for the Ajazz AK820 Pro (backlight, TFT clock, profile, systemd sync).\n\
             Usage: ak820-linux [--version] [--help]\n\
             Profile: ~/.config/ak820-linux/config.toml (override with AK820LINUX_CONFIG).",
            env!("CARGO_PKG_VERSION")
        );
        return Ok(());
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AK820-Linux")
        .with_app_id("ak820-linux")
        .with_inner_size([1000.0, 760.0])
        .with_min_inner_size([760.0, 560.0]);
    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "ak820-linux",
        options,
        Box::new(|cc| Ok(Box::new(GuiApp::new(cc)))),
    )
}
