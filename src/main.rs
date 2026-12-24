//! `ak820ctl` — small Linux CLI for the Ajazz AK820 Pro.

mod device;
mod protocol;

use clap::{Parser, Subcommand};

use protocol::{hex_string, time_sequence, wire, DateTime, Rgb};

#[derive(Parser)]
#[command(
    name = "ak820ctl",
    version,
    about = "Control Ajazz AK820 Pro backlight and TFT clock over USB HID",
    long_about = None
)]
struct Cli {
    /// Print the raw hex frames instead of sending them to the keyboard
    #[arg(long, global = true)]
    dry_run: bool,

    /// Open a specific HID device path (e.g. /dev/hidraw3) instead of auto-selecting
    #[arg(long, global = true, value_name = "PATH")]
    device: Option<String>,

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
        command,
    } = cli;
    let api = device::api()?;
    let interfaces = device::find_interfaces(&api);

    match command {
        Command::Info => {
            print_interfaces(&interfaces);
            Ok(())
        }
        Command::TimeSync { slot } => {
            let frames = time_sequence(slot, DateTime::now_local());
            emit(dry_run, device_path.as_deref(), &api, &interfaces, &frames)
        }
        Command::Rgb {
            color,
            brightness,
            speed,
            direction,
        } => {
            let rgb = Rgb::parse_hex(&color)?;
            let frames = protocol::rgb_sequence(rgb, brightness, speed, direction);
            emit(dry_run, device_path.as_deref(), &api, &interfaces, &frames)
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
    api: &hidapi::HidApi,
    interfaces: &[device::Interface],
    frames: &[protocol::Frame],
) -> Result<(), String> {
    if dry_run {
        println!(
            "# {} frame(s), 65 bytes each (report ID + 64-byte payload)",
            frames.len()
        );
        for (index, frame) in frames.iter().enumerate() {
            println!(
                "frame {}: {}  [readback={}]",
                index + 1,
                hex_string(&wire(&frame.payload)),
                frame.readback
            );
        }
        return Ok(());
    }

    let hid = if let Some(path) = device_path {
        device::open_path(api, path)?
    } else {
        let interface = device::select_control(interfaces).ok_or_else(|| {
            "no Ajazz AK820 Pro HID interface found (check cable and udev rule)".to_owned()
        })?;
        device::open_interface(api, interface)?
    };
    device::send_sequence(&hid, frames)
}
