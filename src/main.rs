use anyhow::{Context, Result};
use clap::{Parser, ValueEnum};
use rusb::{Context as UsbContext, Device, DeviceDescriptor, UsbContext as UsbContextTrait};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "which-usb",
    about = "List all currently connected USB devices",
    version = "0.1.0"
)]
struct Args {
    /// Output format
    #[arg(short, long, value_enum, default_value_t = OutputFormat::Table)]
    format: OutputFormat,

    /// Show verbose device information
    #[arg(short, long)]
    verbose: bool,

    /// Filter by vendor ID (hexadecimal, e.g., 1234)
    #[arg(long)]
    vendor: Option<String>,

    /// Filter by product ID (hexadecimal, e.g., 5678)
    #[arg(long)]
    product: Option<String>,
}

#[derive(ValueEnum, Clone)]
enum OutputFormat {
    Table,
    Json,
    Csv,
}

#[derive(Debug, Serialize, Deserialize)]
struct UsbDeviceInfo {
    bus: u8,
    address: u8,
    vendor_id: u16,
    product_id: u16,
    device_version: u16,
    manufacturer: Option<String>,
    product: Option<String>,
    serial_number: Option<String>,
    class: u8,
    subclass: u8,
    protocol: u8,
    max_packet_size: u8,
    num_configurations: u8,
    speed: String,
}

fn main() -> Result<()> {
    let args = Args::parse();

    let context = UsbContext::new().context("Failed to create USB context")?;
    let devices = context
        .devices()
        .context("Failed to get USB device list")?;

    let mut usb_devices = Vec::new();

    for device in devices.iter() {
        match get_device_info(&device, args.verbose) {
            Ok(info) => {
                // Apply filters if specified
                if let Some(vendor_filter) = &args.vendor {
                    if let Ok(vendor_id) = u16::from_str_radix(vendor_filter, 16) {
                        if info.vendor_id != vendor_id {
                            continue;
                        }
                    }
                }

                if let Some(product_filter) = &args.product {
                    if let Ok(product_id) = u16::from_str_radix(product_filter, 16) {
                        if info.product_id != product_id {
                            continue;
                        }
                    }
                }

                usb_devices.push(info);
            }
            Err(e) => {
                if args.verbose {
                    eprintln!("Warning: Failed to get device info: {}", e);
                }
            }
        }
    }

    match args.format {
        OutputFormat::Table => print_table(&usb_devices, args.verbose),
        OutputFormat::Json => print_json(&usb_devices)?,
        OutputFormat::Csv => print_csv(&usb_devices, args.verbose)?,
    }

    Ok(())
}

fn get_device_info(device: &Device<UsbContext>, verbose: bool) -> Result<UsbDeviceInfo> {
    let device_desc = device
        .device_descriptor()
        .context("Failed to get device descriptor")?;

    let bus = device.bus_number();
    let address = device.address();

    // Try to get string descriptors
    let (manufacturer, product, serial_number) = if verbose {
        get_string_descriptors(device, &device_desc)
    } else {
        (None, None, None)
    };

    let speed = match device.speed() {
        rusb::Speed::Low => "Low (1.5 Mbps)".to_string(),
        rusb::Speed::Full => "Full (12 Mbps)".to_string(),
        rusb::Speed::High => "High (480 Mbps)".to_string(),
        rusb::Speed::Super => "Super (5 Gbps)".to_string(),
        rusb::Speed::SuperPlus => "Super+ (10+ Gbps)".to_string(),
        _ => "Unknown".to_string(),
    };

    Ok(UsbDeviceInfo {
        bus,
        address,
        vendor_id: device_desc.vendor_id(),
        product_id: device_desc.product_id(),
        device_version: {
            let version = device_desc.device_version();
            (version.major() as u16) << 8 | (version.minor() as u16) << 4 | (version.sub_minor() as u16)
        },
        manufacturer,
        product,
        serial_number,
        class: device_desc.class_code(),
        subclass: device_desc.sub_class_code(),
        protocol: device_desc.protocol_code(),
        max_packet_size: device_desc.max_packet_size(),
        num_configurations: device_desc.num_configurations(),
        speed,
    })
}

fn get_string_descriptors(
    device: &Device<UsbContext>,
    desc: &DeviceDescriptor,
) -> (Option<String>, Option<String>, Option<String>) {
    let timeout = Duration::from_millis(1000);

    // Try to open the device handle
    let handle = match device.open() {
        Ok(handle) => handle,
        Err(_) => return (None, None, None),
    };

    let languages = match handle.read_languages(timeout) {
        Ok(langs) => langs,
        Err(_) => return (None, None, None),
    };

    let language = if let Some(&lang) = languages.get(0) {
        lang
    } else {
        // Return early if no languages are available
        return (None, None, None);
    };

    let manufacturer = if let Some(idx) = desc.manufacturer_string_index() {
        if idx > 0 {
            handle
                .read_manufacturer_string(language, desc, timeout)
                .ok()
        } else {
            None
        }
    } else {
        None
    };

    let product = if let Some(idx) = desc.product_string_index() {
        if idx > 0 {
            handle
                .read_product_string(language, desc, timeout)
                .ok()
        } else {
            None
        }
    } else {
        None
    };

    let serial_number = if let Some(idx) = desc.serial_number_string_index() {
        if idx > 0 {
            handle
                .read_serial_number_string(language, desc, timeout)
                .ok()
        } else {
            None
        }
    } else {
        None
    };

    (manufacturer, product, serial_number)
}

fn print_table(devices: &[UsbDeviceInfo], verbose: bool) {
    if devices.is_empty() {
        println!("No USB devices found.");
        return;
    }

    if verbose {
        println!("{:<4} {:<4} {:<6} {:<6} {:<20} {:<30} {:<15} {:<15}",
                 "Bus", "Addr", "VID", "PID", "Manufacturer", "Product", "Serial", "Speed");
        println!("{}", "-".repeat(110));

        for device in devices {
            println!(
                "{:<4} {:<4} {:04x} {:04x} {:<20} {:<30} {:<15} {:<15}",
                device.bus,
                device.address,
                device.vendor_id,
                device.product_id,
                device.manufacturer.as_deref().unwrap_or("N/A"),
                device.product.as_deref().unwrap_or("N/A"),
                device.serial_number.as_deref().unwrap_or("N/A"),
                device.speed
            );
        }
    } else {
        println!("{:<4} {:<4} {:<6} {:<6} {:<15}",
                 "Bus", "Addr", "VID", "PID", "Speed");
        println!("{}", "-".repeat(40));

        for device in devices {
            println!(
                "{:<4} {:<4} {:04x} {:04x} {:<15}",
                device.bus,
                device.address,
                device.vendor_id,
                device.product_id,
                device.speed
            );
        }
    }

    println!("\nTotal devices found: {}", devices.len());
}

fn print_json(devices: &[UsbDeviceInfo]) -> Result<()> {
    let json = serde_json::to_string_pretty(devices)
        .context("Failed to serialize devices to JSON")?;
    println!("{}", json);
    Ok(())
}

fn print_csv(devices: &[UsbDeviceInfo], verbose: bool) -> Result<()> {
    if verbose {
        println!("Bus,Address,VendorID,ProductID,Manufacturer,Product,SerialNumber,Speed,Class,Subclass,Protocol");
        for device in devices {
            println!(
                "{},{},{:04x},{:04x},{},{},{},{},{},{},{}",
                device.bus,
                device.address,
                device.vendor_id,
                device.product_id,
                device.manufacturer.as_deref().unwrap_or(""),
                device.product.as_deref().unwrap_or(""),
                device.serial_number.as_deref().unwrap_or(""),
                device.speed,
                device.class,
                device.subclass,
                device.protocol
            );
        }
    } else {
        println!("Bus,Address,VendorID,ProductID,Speed");
        for device in devices {
            println!(
                "{},{},{:04x},{:04x},{}",
                device.bus,
                device.address,
                device.vendor_id,
                device.product_id,
                device.speed
            );
        }
    }
    Ok(())
}
