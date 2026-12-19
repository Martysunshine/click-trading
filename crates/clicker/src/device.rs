//! Talking to a real pad over hidapi.
//!
//! Only the vendor collection (usage page `0xFF11`) is opened. Windows owns the keyboard and
//! mouse collections exclusively, so this never sees or blocks ordinary typing.

use std::collections::VecDeque;
use std::ffi::CString;
use std::time::{Duration, Instant};

pub use hidapi;
use hidapi::{HidApi, HidDevice};
use thiserror::Error;

use crate::model::{DeviceInfo, KeySlot, LedSlot, ParseError, Rgb, SystemInfo};
use crate::v2::{self, cmd, BroadcastItem, CodecError, Entity, Request, Status, REPORT_LEN};
use crate::{PRODUCT_ID, USAGE_PAGE_V2, USAGE_V2, VENDOR_ID};

const REPLY_TIMEOUT: Duration = Duration::from_millis(600);
/// Upper bound when enumerating keys / LEDs, far above any SayoDevice pad.
const MAX_SLOTS: u8 = 64;

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("no SayoDevice pad with the API v2 vendor channel is connected")]
    NotFound,
    #[error("HID error: {0}")]
    Hid(#[from] hidapi::HidError),
    #[error(transparent)]
    Codec(#[from] CodecError),
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error("device answered 0x{status:02X} ({}) to command 0x{cmd:02X} index {index}", Status(*status).describe())]
    Status { cmd: u8, index: u8, status: u8 },
    #[error("no reply to command 0x{cmd:02X} index {index} within {REPLY_TIMEOUT:?}")]
    Timeout { cmd: u8, index: u8 },
    #[error("device rejected the packet's checksum")]
    ChecksumRejected,
    #[error("this firmware does not implement command 0x{0:02X}")]
    Unsupported(u8),
    #[error(
        "read-back after writing command 0x{cmd:02X} index {index} does not match what was written"
    )]
    VerifyFailed { cmd: u8, index: u8 },
}

impl DeviceError {
    pub fn is_no_such_index(&self) -> bool {
        matches!(self, DeviceError::Status { status: 0x10, .. })
    }
}

/// A pad found on the bus (not yet opened).
#[derive(Debug, Clone)]
pub struct Found {
    pub path: CString,
    pub product: String,
    pub serial: String,
}

/// Every connected pad that exposes the API v2 vendor channel.
pub fn find(api: &HidApi) -> Vec<Found> {
    api.device_list()
        .filter(|d| {
            d.vendor_id() == VENDOR_ID
                && d.product_id() == PRODUCT_ID
                && d.usage_page() == USAGE_PAGE_V2
                && d.usage() == USAGE_V2
        })
        .map(|d| Found {
            path: d.path().to_owned(),
            product: d.product_string().unwrap_or("SayoDevice").to_string(),
            serial: d.serial_number().unwrap_or("").to_string(),
        })
        .collect()
}

pub struct Clicker {
    dev: HidDevice,
    pub found: Found,
    pub info: DeviceInfo,
    /// This session's echo byte. Replies with any other echo are not ours.
    echo: u8,
    pending: VecDeque<BroadcastItem>,
}

impl Clicker {
    /// Open the first connected pad and read its device info.
    pub fn open(api: &HidApi) -> Result<Self, DeviceError> {
        let found = find(api).into_iter().next().ok_or(DeviceError::NotFound)?;
        Self::open_found(api, found)
    }

    pub fn open_found(api: &HidApi, found: Found) -> Result<Self, DeviceError> {
        let dev = api.open_path(&found.path)?;
        let mut c = Self {
            dev,
            found,
            info: DeviceInfo {
                model_code: 0,
                firmware: 0,
                battery: 0,
                key_fn: 0,
                api_list: vec![],
                raw: vec![],
            },
            echo: v2::session_echo(),
            pending: VecDeque::new(),
        };
        c.drain();
        c.info = c.device_info()?;
        Ok(c)
    }

    /// Discard reports already queued on the handle (replies meant for an earlier session).
    fn drain(&self) {
        let mut buf = [0u8; REPORT_LEN + 1];
        let mut n = 0;
        while n < 256 && matches!(self.dev.read_timeout(&mut buf, 0), Ok(len) if len > 0) {
            n += 1;
        }
        if n > 0 {
            trace_note(&format!("drained {n} stale report(s) at open"));
        }
    }

    pub fn echo(&self) -> u8 {
        self.echo
    }

    // -- transport -------------------------------------------------------------------------

    fn send(&self, req: &Request) -> Result<(), DeviceError> {
        let out = v2::encode(self.echo, req);
        trace("TX", &out);
        self.dev.write(&out)?;
        Ok(())
    }

    /// Read one raw report, normalising the report-ID byte across platforms.
    fn recv(&self, timeout: Duration) -> Result<Option<[u8; REPORT_LEN]>, DeviceError> {
        let mut buf = [0u8; REPORT_LEN + 1];
        let n = self
            .dev
            .read_timeout(&mut buf, timeout.as_millis().min(i32::MAX as u128) as i32)?;
        let mut r = [0u8; REPORT_LEN];
        match n {
            0 => return Ok(None),
            REPORT_LEN if buf[0] == v2::REPORT_ID => r.copy_from_slice(&buf[..REPORT_LEN]),
            // Some backends strip the report ID.
            l if l == REPORT_LEN - 1 => {
                r[0] = v2::REPORT_ID;
                r[1..].copy_from_slice(&buf[..REPORT_LEN - 1]);
            }
            _ => return Ok(None), // another report on this collection; not ours
        }
        trace("RX", &r);
        Ok(Some(r))
    }

    /// Queue broadcast items; report a device-side checksum rejection.
    fn absorb_broadcast(&mut self, entities: &[Entity]) -> Result<(), DeviceError> {
        for e in entities {
            if e.status.0 == 0x3C {
                return Err(DeviceError::ChecksumRejected);
            }
            if e.cmd == cmd::BROADCAST {
                self.pending.extend(v2::parse_broadcast(&e.data));
            }
        }
        Ok(())
    }

    /// Send a request and collect its reply entities (following "more data" continuations).
    pub fn transact(&mut self, req: &Request) -> Result<Vec<Entity>, DeviceError> {
        self.send(req)?;
        let deadline = Instant::now() + REPLY_TIMEOUT;
        let mut got = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(DeviceError::Timeout {
                    cmd: req.cmd(),
                    index: req.index(),
                });
            }
            let Some(raw) = self.recv(left)? else {
                continue;
            };
            let Ok(reply) = v2::decode(&raw) else {
                continue;
            };
            if reply.is_broadcast() {
                self.absorb_broadcast(&reply.entities)?;
                continue;
            }
            if reply.echo != self.echo {
                continue; // someone else's conversation (e.g. the vendor configurator)
            }
            for e in reply.entities {
                if e.cmd != req.cmd() || e.index != req.index() {
                    continue;
                }
                if !e.status.is_ok() {
                    return Err(DeviceError::Status {
                        cmd: e.cmd,
                        index: e.index,
                        status: e.status.0,
                    });
                }
                let more = e.status == Status::MORE;
                got.push(e);
                if !more {
                    return Ok(got);
                }
            }
        }
    }

    /// Read a command's data (continuations concatenated) and the final status.
    pub fn read(&mut self, command: u8, index: u8) -> Result<(Status, Vec<u8>), DeviceError> {
        let ents = self.transact(&Request::read(command, index)?)?;
        let status = ents.last().map(|e| e.status).unwrap_or(Status::OK);
        Ok((status, ents.into_iter().flat_map(|e| e.data).collect()))
    }

    fn write(&mut self, command: u8, index: u8, data: Vec<u8>) -> Result<(), DeviceError> {
        self.transact(&Request::write(command, index, data)?)?;
        Ok(())
    }

    fn require(&self, command: u8) -> Result<(), DeviceError> {
        // An empty list means the info read failed to populate; let the device answer instead.
        if self.info.api_list.is_empty() || self.info.supports(command) {
            Ok(())
        } else {
            Err(DeviceError::Unsupported(command))
        }
    }

    // -- reads -----------------------------------------------------------------------------

    pub fn device_info(&mut self) -> Result<DeviceInfo, DeviceError> {
        let (_, d) = self.read(cmd::DEVICE_INFO, 0)?;
        Ok(DeviceInfo::parse(&d)?)
    }

    /// Index 0 = device name, 1 = serial number.
    pub fn name(&mut self, index: u8) -> Result<String, DeviceError> {
        let (status, d) = self.read(cmd::DEVICE_NAME, index)?;
        Ok(decode_string(status, &d))
    }

    pub fn system_info(&mut self) -> Result<SystemInfo, DeviceError> {
        let (_, d) = self.read(cmd::SYSTEM_INFO, 0)?;
        Ok(SystemInfo::parse(&d)?)
    }

    /// Read every slot of a command until the device says "no such index".
    fn slots(&mut self, command: u8) -> Result<Vec<(u8, Vec<u8>)>, DeviceError> {
        self.require(command)?;
        let mut out = Vec::new();
        for i in 0..MAX_SLOTS {
            match self.read(command, i) {
                Ok((_, d)) => out.push((i, d)),
                Err(e) if e.is_no_such_index() => break,
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }

    pub fn keys(&mut self) -> Result<Vec<KeySlot>, DeviceError> {
        self.slots(cmd::KEY_DATA)?
            .into_iter()
            .map(|(i, d)| Ok(KeySlot::parse(i, &d)?))
            .collect()
    }

    pub fn leds(&mut self) -> Result<Vec<LedSlot>, DeviceError> {
        self.slots(cmd::LED_DATA)?
            .into_iter()
            .map(|(i, d)| Ok(LedSlot::parse(i, &d)?))
            .collect()
    }

    /// Raw colour tables (CMD 0x12), kept as bytes for backup and restore.
    pub fn color_tables(&mut self) -> Result<Vec<(u8, Vec<u8>)>, DeviceError> {
        self.slots(cmd::COLOR_TABLE)
    }

    /// Raw global lighting effect (CMD 0x26).
    pub fn led_effect(&mut self) -> Result<Vec<u8>, DeviceError> {
        self.require(cmd::LED_EFFECT)?;
        Ok(self.read(cmd::LED_EFFECT, 0)?.1)
    }

    /// Physical key state bitmap (CMD 0x1E): bit set = released.
    pub fn key_state(&mut self) -> Result<Vec<u8>, DeviceError> {
        self.require(cmd::KEY_STATE)?;
        Ok(self.read(cmd::KEY_STATE, 0)?.1)
    }

    // -- writes (RAM only unless `save` is called) -----------------------------------------

    /// Write a key slot and confirm it by reading it back.
    pub fn write_key(&mut self, slot: &KeySlot) -> Result<(), DeviceError> {
        let bytes = slot.to_bytes();
        self.write(cmd::KEY_DATA, slot.index, bytes.clone())?;
        let (_, back) = self.read(cmd::KEY_DATA, slot.index)?;
        if back != bytes {
            return Err(DeviceError::VerifyFailed {
                cmd: cmd::KEY_DATA,
                index: slot.index,
            });
        }
        Ok(())
    }

    pub fn write_led(&mut self, slot: &LedSlot) -> Result<(), DeviceError> {
        let bytes = slot.to_bytes();
        self.write(cmd::LED_DATA, slot.index, bytes.clone())?;
        let (_, back) = self.read(cmd::LED_DATA, slot.index)?;
        if back != bytes {
            return Err(DeviceError::VerifyFailed {
                cmd: cmd::LED_DATA,
                index: slot.index,
            });
        }
        Ok(())
    }

    pub fn write_raw_checked(
        &mut self,
        command: u8,
        index: u8,
        bytes: Vec<u8>,
    ) -> Result<(), DeviceError> {
        self.write(command, index, bytes.clone())?;
        let (_, back) = self.read(command, index)?;
        if back != bytes {
            return Err(DeviceError::VerifyFailed {
                cmd: command,
                index,
            });
        }
        Ok(())
    }

    /// Select the active key layer (RAM only; resets on replug).
    pub fn set_layer(&mut self, layer: u8) -> Result<(), DeviceError> {
        let payload = self.info.with_key_fn(layer);
        self.write(cmd::DEVICE_INFO, 0, payload)?;
        self.info = self.device_info()?;
        if self.info.key_fn != layer {
            return Err(DeviceError::VerifyFailed {
                cmd: cmd::DEVICE_INFO,
                index: 0,
            });
        }
        Ok(())
    }

    pub fn live_lights_supported(&self) -> bool {
        self.info.supports(cmd::LIVE_LED)
    }

    /// Host-driven colours starting at LED `start` (CMD 0x27). Never touches flash.
    pub fn live_lights(&mut self, start: u8, colors: &[Rgb]) -> Result<(), DeviceError> {
        self.require(cmd::LIVE_LED)?;
        let data: Vec<u8> = colors.iter().flat_map(|c| [c.r, c.g, c.b, 0xFF]).collect();
        self.write(cmd::LIVE_LED, start, data)
    }

    /// Read the live colours currently shown, starting at LED `start`.
    pub fn read_live_lights(&mut self, start: u8) -> Result<Vec<(Rgb, u8)>, DeviceError> {
        self.require(cmd::LIVE_LED)?;
        let (_, d) = self.read(cmd::LIVE_LED, start)?;
        Ok(d.chunks_exact(4)
            .map(|c| (Rgb::new(c[0], c[1], c[2]), c[3]))
            .collect())
    }

    /// Persist the current RAM configuration to flash. Call sparingly.
    pub fn save(&mut self) -> Result<(), DeviceError> {
        self.transact(&Request::save())?;
        Ok(())
    }

    // -- broadcasts ------------------------------------------------------------------------

    /// Next broadcast items (key presses, layer changes), waiting at most `timeout`.
    pub fn poll_broadcasts(
        &mut self,
        timeout: Duration,
    ) -> Result<Vec<BroadcastItem>, DeviceError> {
        if !self.pending.is_empty() {
            return Ok(self.pending.drain(..).collect());
        }
        let deadline = Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Some(raw) = self.recv(left)? else {
                return Ok(Vec::new());
            };
            if let Ok(reply) = v2::decode(&raw) {
                if reply.is_broadcast() {
                    self.absorb_broadcast(&reply.entities)?;
                    if !self.pending.is_empty() {
                        return Ok(self.pending.drain(..).collect());
                    }
                }
            }
            if Instant::now() >= deadline {
                return Ok(Vec::new());
            }
        }
    }
}

/// Packet trace to stderr when `CLICKER_TRACE` is set.
fn trace(dir: &str, r: &[u8]) {
    use std::sync::OnceLock;
    static ON: OnceLock<bool> = OnceLock::new();
    static T0: OnceLock<Instant> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("CLICKER_TRACE").is_some()) {
        let t = T0.get_or_init(Instant::now).elapsed();
        let wall = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() % 100_000)
            .unwrap_or(0);
        let end = r
            .iter()
            .rposition(|&b| b != 0)
            .map_or(8, |p| (p + 1).max(8));
        eprintln!(
            "pid {} wall {wall:>5} {:>8.3}ms {dir} {}",
            std::process::id(),
            t.as_secs_f64() * 1000.0,
            hex::encode(&r[..end])
        );
    }
}

fn trace_note(msg: &str) {
    if std::env::var_os("CLICKER_TRACE").is_some() {
        eprintln!("pid {} note {msg}", std::process::id());
    }
}

/// Strings come back as GB18030 (status 2, ASCII-compatible) or UTF-16LE (status 3).
fn decode_string(status: Status, d: &[u8]) -> String {
    if status.0 == 0x03 {
        let units: Vec<u16> = d
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        let end = d.iter().position(|&b| b == 0).unwrap_or(d.len());
        String::from_utf8_lossy(&d[..end]).into_owned()
    }
}
