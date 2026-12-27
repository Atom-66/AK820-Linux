//! `ak820ctl` — small Linux CLI for the Ajazz AK820 Pro (AK820-Linux).

use std::path::PathBuf;

use ak820_linux::{apply, config::Config, device, hidlock, protocol, tft};
use clap::{Parser, Subcommand};

use protocol::{time_sequence, DateTime, Rgb};

#[derive(Parser)]
#[command(
    name = "ak820ctl",
    version,
    about = "AK820-Linux: control Ajazz AK820 Pro backlight and TFT clock over USB HID",
    long_about = None
)]
struct Cli {
    /// Print the raw hex frames instead of sending them to the keyboard
    #[arg(long, global = true)]
    dry_run: bool,

    /// Open a specific HID device path (e.g. /dev/hidraw3) instead of auto-selecting
    #[arg(long, global = true, value_name = "PATH")]
    device: Option<String>,

    /// Profile path (default: ~/.config/ak820-linux/config.toml, or $AK820LINUX_CONFIG)
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List detected Ajazz AK820 Pro HID interfaces
    Info,

    /// Sync the TFT screen clock with the local system time
    TimeSync {
        /// 1-based screen slot to update
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=140))]
        slot: u8,
    },

    /// Set the backlight to a static colour
    Rgb {
        /// Colour as RRGGBB or #RRGGBB
        color: String,

        /// Brightness 0..=5
        #[arg(long, default_value_t = protocol::LIGHT_DEFAULT_BRIGHTNESS, value_parser = clap::value_parser!(u8).range(0..=5))]
        brightness: u8,

        /// Effect speed 0..=5
        #[arg(long, default_value_t = protocol::LIGHT_DEFAULT_SPEED, value_parser = clap::value_parser!(u8).range(0..=5))]
        speed: u8,

        /// Effect direction 0..=3
        #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u8).range(0..=3))]
        direction: u8,
    },

    /// Enable or disable the Windows-key lock (captured 0x18 → 0x17 → 0x02)
    WinLock {
        /// on or off
        #[arg(value_parser = ["on", "off"])]
        state: String,
    },

    /// Send the captured macro-write template (F6 down 26 ms + up, repeat 1)
    MacroSend,

    /// Send the captured keymap-write template (assign macro to F6)
    KeymapSend,

    /// Send the confirmed Sleep Time + Key Response Time settings transaction
    /// (captured 0x18 -> 0x17 -> data -> 0x02)
    PowerSettings {
        /// Sleep Time option: off, 1, 5 or 30 minutes
        #[arg(long, value_parser = ["off", "1", "5", "30"])]
        sleep: String,
        /// Key Response Time / debounce level 1..=5
        #[arg(long = "key-response", default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=5))]
        key_response: u8,
    },

    /// Send a confirmed real-time per-key RGB table (loop 0x20 -> 8×64 B -> 0x02).
    /// Assignments are `KEY=RRGGBB` using GUI key ids (e.g. esc=#ff0000 a=00ff00).
    PerKey {
        /// Key assignments; no assignment sends an all-off table
        assignments: Vec<String>,
    },

    /// Upload a PNG/GIF to the TFT screen (confirmed 0x18 -> 0x72 -> 4097 B chunks -> 0x02)
    TftUpload {
        /// Image or GIF file (128×128 target; shown fit by default)
        path: PathBuf,
        /// 1-based screen slot
        #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=140))]
        slot: u8,
    },

    /// Apply the saved profile: time sync (if enabled) and lighting settings.
    /// Without a profile file only the TFT clock is synchronized.
    Apply,
}

fn main() {
    let cli = Cli::parse();
    if let Err(error) = run(cli) {
        eprintln!("ak820ctl: {error}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<(), String> {
    let Cli {
        dry_run,
        device: device_path,
        config: config_path,
        command,
    } = cli;
    let (config_path, default_config) = match config_path {
        Some(path) => (path, false),
        None => (Config::default_path(), true),
    };
    let mut api = device::api()?;

    match command {
        Command::Info => {
            let interfaces = device::find_interfaces(&api);
            print_interfaces(&interfaces);
            Ok(())
        }
        Command::TimeSync { slot } => {
            let frames = time_sequence(slot, DateTime::now_local());
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::Rgb {
            color,
            brightness,
            speed,
            direction,
        } => {
            let rgb = Rgb::parse_hex(&color)?;
            let frames = protocol::rgb_sequence(rgb, brightness, speed, direction);
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::WinLock { state } => {
            let frames = protocol::win_lock_sequence(state == "on");
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::MacroSend => {
            let frames = protocol::macro_confirmed_sequence();
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::KeymapSend => {
            let frames = protocol::keymap_confirmed_sequence();
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::PowerSettings {
            sleep,
            key_response,
        } => {
            let sleep_option = match sleep.as_str() {
                "off" => protocol::SLEEP_OPTION_OFF,
                "1" => protocol::SLEEP_OPTION_1_MIN,
                "5" => protocol::SLEEP_OPTION_5_MIN,
                "30" => protocol::SLEEP_OPTION_30_MIN,
                _ => return Err(format!("invalid sleep option '{sleep}'")),
            };
            let frames = protocol::power_settings_sequence(sleep_option, key_response);
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::PerKey { assignments } => {
            let mut mapped = Vec::new();
            for assignment in assignments {
                let (key, color) = assignment
                    .split_once('=')
                    .ok_or_else(|| format!("expected KEY=RRGGBB, got '{assignment}'"))?;
                let index = protocol::gui_key_light_index(key.trim()).ok_or_else(|| {
                    format!("unknown key id '{key}' (use GUI key ids like esc, a, space)")
                })?;
                mapped.push((index, Rgb::parse_hex(color)?));
            }
            let frames = protocol::per_key_rgb_sequence(&mapped)?;
            emit(dry_run, device_path.as_deref(), &mut api, &frames)
        }
        Command::TftUpload { path, slot } => {
            let raw = tft::load_animation(&path)?;
            let processed = tft::process_animation(&raw, tft::TftOptions::default());
            let blob = tft::build_blob(&processed)?;
            emit_tft_upload(dry_run, device_path.as_deref(), &mut api, slot, &blob)
        }
        Command::Apply => {
            if !dry_run {
                if hidlock::gui_running() {
                    eprintln!(
                        "ak820ctl: AK820-Linux GUI is running and owns the keyboard; skipping startup sync"
                    );
                    return Ok(());
                }
                if !hidlock::force_sync_requested()
                    && hidlock::sync_recently_completed(hidlock::SYNC_DEBOUNCE)
                {
                    eprintln!(
                        "ak820ctl: startup sync already completed moments ago; skipping (set {}={} to force)",
                        hidlock::FORCE_SYNC_ENV,
                        1
                    );
                    return Ok(());
                }
            }
            let loaded = if default_config {
                Config::load_migrating(&config_path)?
            } else {
                Config::load(&config_path)?
            };
            let frames = match loaded {
                Some(config) => {
                    if !dry_run && !config.time_sync {
                        eprintln!(
                            "ak820ctl: {}: time_sync disabled, applying lighting only",
                            config_path.display()
                        );
                    }
                    apply::config_frames(&config)?
                }
                None => {
                    if !dry_run {
                        eprintln!(
                            "ak820ctl: no profile at {}, running time sync only",
                            config_path.display()
                        );
                    }
                    apply::default_time_frames(1)
                }
            };
            emit(dry_run, device_path.as_deref(), &mut api, &frames)?;
            if !dry_run {
                hidlock::mark_sync_completed();
            }
            Ok(())
        }
    }
}

fn print_interfaces(interfaces: &[device::Interface]) {
    if interfaces.is_empty() {
        println!("No Ajazz AK820 Pro HID interfaces found.");
        return;
    }
    let selected = device::select_control(interfaces).map(|i| i.path.as_c_str());
    println!(
        "Found {} Ajazz AK820 Pro HID interface(s):",
        interfaces.len()
    );
    for interface in interfaces {
        let marker = if selected == Some(interface.path.as_c_str()) {
            "*"
        } else {
            " "
        };
        println!(
            "{marker} {path}  vid={vid:04x} pid={pid:04x}  usage_page=0x{page:04x} usage=0x{usage:04x}  iface={iface}  product={product}",
            path = interface.path_display(),
            vid = interface.vendor_id,
            pid = interface.product_id,
            page = interface.usage_page,
            usage = interface.usage,
            iface = interface.interface,
            product = interface.product.as_deref().unwrap_or("-"),
        );
    }
}

fn emit(
    dry_run: bool,
    device_path: Option<&str>,
    api: &mut hidapi::HidApi,
    frames: &[protocol::Frame],
) -> Result<(), String> {
    if dry_run {
        print!("{}", apply::frame_dump(frames));
        return Ok(());
    }

    // Serialize HID writes with the GUI / other CLI invocations and wait out
    // the short hidraw readiness window right after login or hot-plug.
    let _lock = hidlock::HidLock::acquire()?;
    let (hid, _interfaces) = device::open_control_retry(api, device_path)?;
    device::send_sequence(&hid, frames)
}

fn emit_tft_upload(
    dry_run: bool,
    device_path: Option<&str>,
    api: &mut hidapi::HidApi,
    slot: u8,
    blob: &[u8],
) -> Result<(), String> {
    let chunks = protocol::screen_upload_chunks(blob)?;
    let chunk_count = chunks.len() as u16;
    let preamble = protocol::screen_upload_preamble(slot, chunk_count);
    if dry_run {
        print!("{}", apply::frame_dump(&preamble));
        for (index, chunk) in chunks.iter().enumerate() {
            println!(
                "output chunk {}: {}",
                index + 1,
                protocol::hex_string(chunk)
            );
        }
        println!(
            "frame {}: {}  [readback=true]",
            preamble.len() + chunks.len() + 1,
            protocol::hex_string(&protocol::wire(&protocol::screen_upload_commit().payload))
        );
        return Ok(());
    }
    let _lock = hidlock::HidLock::acquire()?;
    let (hid, interfaces) = device::open_control_retry(api, device_path)?;
    let screen = device::select_screen(&interfaces).ok_or_else(|| {
        "no screen collection (usage page 0xFF68/0xFF67) found for TFT upload".to_owned()
    })?;
    let written = device::send_screen_upload(&hid, &screen.path_display(), slot, blob)?;
    println!(
        "TFT upload: slot {slot}, {written} chunks ({} bytes) sent.",
        blob.len()
    );
    Ok(())
}
