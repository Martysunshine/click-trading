//! Driver for SayoDevice macro pads.
//!
//! The pad exposes a vendor HID collection (usage page `0xFF11`, report ID `0x21`, 64-byte
//! reports) that speaks the vendor's "API v2". This crate implements that protocol from the
//! vendor's published specification (see `docs/device.md`), written independently because the
//! vendor's own implementations carry no licence.
//!
//! Layers:
//! - [`v2`]: packet framing, checksum, and the command allowlist. Nothing outside the
//!   allowlist can be encoded, so commands that can brick or re-identify the device
//!   (bootloader, factory reset, VID/PID, USB option bytes, passwords) are unreachable.
//! - [`model`]: typed views of device info, key slots and LED slots, with exact round-tripping.
//! - [`keycodes`]: human names for HID key codes and modifiers.
//! - [`device`] (feature `hid`): discovery and request/response transport over hidapi.
//! - [`ipc`]: messages between Click Widget (device owner) and Click Trading.

pub mod backup;
pub mod ipc;
pub mod keycodes;
pub mod model;
pub mod v2;

#[cfg(feature = "hid")]
pub mod device;

/// SayoDevice USB vendor ID.
pub const VENDOR_ID: u16 = 0x8089;
/// Product ID shared by the 1x3 family (and eleven other models; tell them apart by `model_code`).
pub const PRODUCT_ID: u16 = 0x000C;
/// Vendor collection for API v2, 64-byte reports.
pub const USAGE_PAGE_V2: u16 = 0xFF11;
pub const USAGE_V2: u16 = 0x0002;
/// `model_code` reported by the 1x3 RGB pad (vendor firmware index: `1X3_RGB_V2`).
pub const MODEL_CODE_1X3: u16 = 7;
