//! `ak820-linux` — native egui frontend for the Ajazz AK820 Pro (AK820-Linux).
//!
//! Built only with `--features gui`; the application implementation lives in
//! the library `gui` module so it shares protocol, config and update code.

fn main() -> eframe::Result {
    ak820_linux::gui::run()
}
