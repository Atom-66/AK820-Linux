//! XDG autostart entry for "Uruchamiaj AK820-Linux z systemem".
//!
//! Writes/removes `~/.config/autostart/ak820-linux.desktop`. The entry launches
//! the current executable, optionally with `--minimized` so the app starts in
//! the system tray. All functions take the config home explicitly so tests can
//! run against a temporary directory.

use std::fs;
use std::path::{Path, PathBuf};

pub const DESKTOP_FILE: &str = "ak820-linux.desktop";

/// Resolves the XDG config home (`$XDG_CONFIG_HOME`, else `$HOME/.config`).
pub fn config_home() -> PathBuf {
    if let Some(value) = std::env::var_os("XDG_CONFIG_HOME") {
        let path = PathBuf::from(value);
        if !path.as_os_str().is_empty() {
            return path;
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let path = PathBuf::from(home);
        if !path.as_os_str().is_empty() {
            return path.join(".config");
        }
    }
    PathBuf::from(".config")
}

pub fn desktop_file_path(config_home: &Path) -> PathBuf {
    config_home.join("autostart").join(DESKTOP_FILE)
}

pub fn is_enabled(config_home: &Path) -> bool {
    desktop_file_path(config_home).is_file()
}

/// Quotes an executable path for a desktop-entry `Exec=` line.
pub fn quote_exec(path: &str) -> String {
    if path
        .chars()
        .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '\\'))
    {
        format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        path.to_owned()
    }
}

/// Builds the `Exec=` command line for the autostart entry.
pub fn exec_line(path: &str, minimized: bool) -> String {
    let quoted = quote_exec(path);
    if minimized {
        format!("{quoted} --minimized")
    } else {
        quoted
    }
}

/// Returns whether an existing autostart entry launches the app minimized,
/// or `None` when the entry does not exist.
pub fn is_minimized(config_home: &Path) -> Option<bool> {
    let body = fs::read_to_string(desktop_file_path(config_home)).ok()?;
    Some(desktop_exec_minimized(&body))
}

/// True when the `.desktop` body's `Exec=` line carries `--minimized`.
pub fn desktop_exec_minimized(body: &str) -> bool {
    body.lines()
        .find_map(|line| line.strip_prefix("Exec="))
        .map(|exec| exec.split_whitespace().any(|arg| arg == "--minimized"))
        .unwrap_or(false)
}

/// Renders the `.desktop` body.
pub fn desktop_entry(exec: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=AK820-Linux\n\
         Comment=Ajazz AK820 Pro control panel and TFT clock sync\n\
         Exec={exec}\n\
         Icon=ak820-linux\n\
         Terminal=false\n\
         Categories=Settings;HardwareSettings;Utility;\n\
         X-GNOME-Autostart-enabled=true\n"
    )
}

/// Enables autostart by writing the desktop entry atomically.
pub fn enable(config_home: &Path, exe: &str, minimized: bool) -> Result<(), String> {
    let path = desktop_file_path(config_home);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    let body = desktop_entry(&exec_line(exe, minimized));
    let tmp = path.with_extension("desktop.tmp");
    fs::write(&tmp, body).map_err(|err| format!("cannot write {}: {err}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|err| format!("cannot replace {}: {err}", path.display()))?;
    Ok(())
}

/// Disables autostart (idempotent).
pub fn disable(config_home: &Path) -> Result<(), String> {
    let path = desktop_file_path(config_home);
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("cannot remove {}: {err}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ak820-autostart-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn enable_writes_desktop_entry_and_disable_removes_it() {
        let home = temp_home("roundtrip");
        assert!(!is_enabled(&home));
        enable(&home, "/usr/bin/ak820-linux", true).unwrap();
        assert!(is_enabled(&home));
        let path = desktop_file_path(&home);
        assert_eq!(path.file_name().unwrap(), "ak820-linux.desktop");
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("Name=AK820-Linux"));
        assert!(body.contains("Exec=/usr/bin/ak820-linux --minimized"));
        assert!(body.contains("X-GNOME-Autostart-enabled=true"));
        disable(&home).unwrap();
        assert!(!is_enabled(&home));
        disable(&home).unwrap();
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn exec_line_quotes_paths_with_spaces() {
        assert_eq!(
            exec_line("/usr/bin/ak820-linux", false),
            "/usr/bin/ak820-linux"
        );
        assert_eq!(
            exec_line("/home/user/My Apps/ak820-linux", true),
            "\"/home/user/My Apps/ak820-linux\" --minimized"
        );
    }

    #[test]
    fn minimized_flag_roundtrips_through_the_desktop_file() {
        let home = temp_home("minimized");
        assert_eq!(is_minimized(&home), None);
        enable(&home, "/usr/bin/ak820-linux", false).unwrap();
        assert_eq!(is_minimized(&home), Some(false));
        enable(&home, "/usr/bin/ak820-linux", true).unwrap();
        assert_eq!(is_minimized(&home), Some(true));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn installed_autostart_template_launches_minimized() {
        let body = include_str!("../packaging/ak820-linux-autostart.desktop");
        assert!(body.contains("Name=AK820-Linux"));
        assert!(body.contains("Exec=ak820-linux --minimized"));
        assert!(desktop_exec_minimized(body));
    }
}
