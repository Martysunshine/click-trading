//! API v2 framing (vendor spec sheet "1. 基本数据格式").
//!
//! ```text
//! report  [0] report ID 0x21   [1] echo   [2..3] checksum (u16 LE)   [4..] entities
//! entity  [0..1] length|status<<10 (u16 LE; length = data + 4)   [2] cmd   [3] index
//!         [4..] data, zero-padded to a 4-byte boundary (padding not counted in length)
//! ```
//! An empty `data` is a read; a non-empty `data` is a write. A zero length ends the list.
//! Checksum: zero the field, sum the whole 64-byte report as u16 little-endian words.

use thiserror::Error;

pub const REPORT_ID: u8 = 0x21;
pub const REPORT_LEN: usize = 64;
const REPORT_HEADER: usize = 4;
const ENTITY_HEADER: usize = 4;
/// Largest `data` one entity can carry in a 64-byte report.
pub const MAX_DATA: usize = REPORT_LEN - REPORT_HEADER - ENTITY_HEADER;

/// Default echo byte. The vendor reserves 0..=127 for its own tools ("128 and above =
/// third-party custom"); replies carrying another echo belong to someone else.
///
/// The device transport picks a fresh echo per session from this range instead (see
/// [`session_echo`]): replies to an earlier session's identical requests can reach a new handle,
/// and with a shared echo they are indistinguishable from fresh replies.
pub const ECHO: u8 = 0x8C;

/// A per-session echo in `0x80..=0xFE`, derived from the process id and the clock.
pub fn session_echo() -> u8 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let mix = nanos ^ std::process::id().rotate_left(13) ^ (nanos >> 7);
    0x80 + (mix % 0x7F) as u8
}
/// Echo used by device-initiated broadcasts.
pub const ECHO_BROADCAST: u8 = 0x00;

/// Commands, named after the vendor's table ("2.API指令").
pub mod cmd {
    pub const DEVICE_INFO: u8 = 0x00;
    pub const DEVICE_NAME: u8 = 0x01;
    pub const SYSTEM_INFO: u8 = 0x02;
    pub const OPTION_BYTES: u8 = 0x03;
    pub const SAVE: u8 = 0x0D;
    pub const KEY_DATA: u8 = 0x10;
    pub const LED_DATA: u8 = 0x11;
    pub const COLOR_TABLE: u8 = 0x12;
    pub const KEY_STATE: u8 = 0x1E;
    pub const LED_EFFECT: u8 = 0x26;
    pub const LIVE_LED: u8 = 0x27;
    pub const BROADCAST: u8 = 0xFF;
}

/// Magic value the Save command requires.
const SAVE_MAGIC: [u8; 2] = [0x96, 0x72]; // u16 0x7296, little-endian

/// What this software is allowed to ask the device. Everything else is refused at encode time.
///
/// Deliberately absent, because they can brick, lock or re-identify the pad:
/// `0x02` writes (VID/PID), `0x03` writes (USB option bytes), `0x04` radio, `0x05`/`0x06`
/// password (an empty `0x05` *clears* the password), `0x07`/`0x08` GPIO, `0x0E` reboot /
/// factory reset / bootloader, `0x1A` scripts, `0x1F` HID injection, `0x55`/`0x96` reserved,
/// and any request for `0xFF` (broadcast is device-initiated only).
fn may_read(cmd: u8) -> bool {
    matches!(
        cmd,
        cmd::DEVICE_INFO
            | cmd::DEVICE_NAME
            | cmd::SYSTEM_INFO
            | cmd::OPTION_BYTES
            | cmd::KEY_DATA
            | cmd::LED_DATA
            | cmd::COLOR_TABLE
            | cmd::KEY_STATE
            | cmd::LED_EFFECT
            | cmd::LIVE_LED
    )
}

fn may_write(cmd: u8) -> bool {
    matches!(
        cmd,
        // 0x00: only `key_fn` (active layer) is writable per the vendor; the rest is ignored.
        cmd::DEVICE_INFO
            | cmd::KEY_DATA
            | cmd::LED_DATA
            | cmd::COLOR_TABLE
            | cmd::LED_EFFECT
            | cmd::LIVE_LED
    )
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CodecError {
    #[error("command 0x{0:02X} is not on this software's read allowlist")]
    ReadForbidden(u8),
    #[error("command 0x{0:02X} is not on this software's write allowlist")]
    WriteForbidden(u8),
    #[error("payload of {0} bytes exceeds the {MAX_DATA}-byte limit of one report")]
    TooLong(usize),
    #[error("report is {0} bytes, expected {REPORT_LEN}")]
    BadLength(usize),
    #[error("report ID 0x{0:02X}, expected 0x21")]
    BadReportId(u8),
    #[error("checksum mismatch: report says 0x{got:04X}, computed 0x{want:04X}")]
    BadChecksum { got: u16, want: u16 },
    #[error("entity at offset {0} runs past the end of the report")]
    Truncated(usize),
}

/// A validated request. Only constructible through the allowlisted constructors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    cmd: u8,
    index: u8,
    data: Vec<u8>,
}

impl Request {
    pub fn read(cmd: u8, index: u8) -> Result<Self, CodecError> {
        if !may_read(cmd) {
            return Err(CodecError::ReadForbidden(cmd));
        }
        Ok(Self {
            cmd,
            index,
            data: Vec::new(),
        })
    }

    pub fn write(cmd: u8, index: u8, data: Vec<u8>) -> Result<Self, CodecError> {
        if !may_write(cmd) {
            return Err(CodecError::WriteForbidden(cmd));
        }
        if data.is_empty() {
            // An empty payload would turn the write into a read; refuse rather than surprise.
            return Err(CodecError::TooLong(0));
        }
        if data.len() > MAX_DATA {
            return Err(CodecError::TooLong(data.len()));
        }
        Ok(Self { cmd, index, data })
    }

    /// Persist the current RAM configuration to flash. The only path to a flash write.
    pub fn save() -> Self {
        Self {
            cmd: cmd::SAVE,
            index: 0,
            data: SAVE_MAGIC.to_vec(),
        }
    }

    pub fn cmd(&self) -> u8 {
        self.cmd
    }
    pub fn index(&self) -> u8 {
        self.index
    }
    pub fn data(&self) -> &[u8] {
        &self.data
    }
    pub fn is_write(&self) -> bool {
        !self.data.is_empty()
    }
}

/// Sum of the report as u16 little-endian words, with the checksum field counted as zero.
pub fn checksum(report: &[u8; REPORT_LEN]) -> u16 {
    report
        .chunks_exact(2)
        .enumerate()
        .map(|(i, w)| {
            if i == 1 {
                0
            } else {
                u16::from_le_bytes([w[0], w[1]])
            }
        })
        .fold(0u16, u16::wrapping_add)
}

const fn align4(n: usize) -> usize {
    (n + 3) & !3
}

/// Encode one request into a 64-byte report (report ID first, as hidapi expects).
pub fn encode(echo: u8, req: &Request) -> [u8; REPORT_LEN] {
    let mut r = [0u8; REPORT_LEN];
    r[0] = REPORT_ID;
    r[1] = echo;
    let len = (req.data.len() + ENTITY_HEADER) as u16;
    r[4..6].copy_from_slice(&len.to_le_bytes());
    r[6] = req.cmd;
    r[7] = req.index;
    r[8..8 + req.data.len()].copy_from_slice(&req.data);
    // The rest stays zero, which also serves as the terminating empty entity.
    let cs = checksum(&r);
    r[2..4].copy_from_slice(&cs.to_le_bytes());
    r
}

/// Status codes from the vendor table (note 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status(pub u8);

impl Status {
    pub const OK: Status = Status(0x00);
    pub const MORE: Status = Status(0x01);
    pub const NO_SUCH_INDEX: Status = Status(0x10);

    pub fn is_ok(self) -> bool {
        matches!(self.0, 0x00..=0x03)
    }

    pub fn describe(self) -> &'static str {
        match self.0 {
            0x00 => "success",
            0x01 => "more data follows",
            0x02 => "hint string (GB18030)",
            0x03 => "hint string (UTF-16LE)",
            0x10 => "no such index",
            0x11 => "length or address over the limit",
            0x12 => "length too short",
            0x13 => "specific data required",
            0x14 => "data not aligned",
            0x3C => "checksum error",
            0x3D => "packet too long",
            0x3E => "command is read-only",
            0x3F => "no such command",
            _ => "unknown status",
        }
    }
}

/// One entity of a reply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity {
    pub status: Status,
    pub cmd: u8,
    pub index: u8,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub echo: u8,
    pub entities: Vec<Entity>,
}

impl Reply {
    pub fn is_broadcast(&self) -> bool {
        self.echo == ECHO_BROADCAST
    }
}

/// Decode a 64-byte report, report ID in byte 0 (as hidapi returns it on every OS).
pub fn decode(buf: &[u8]) -> Result<Reply, CodecError> {
    if buf.len() != REPORT_LEN {
        return Err(CodecError::BadLength(buf.len()));
    }
    let mut r = [0u8; REPORT_LEN];
    r.copy_from_slice(buf);
    if r[0] != REPORT_ID {
        return Err(CodecError::BadReportId(r[0]));
    }
    let got = u16::from_le_bytes([r[2], r[3]]);
    let want = checksum(&r);
    if got != want {
        return Err(CodecError::BadChecksum { got, want });
    }

    let mut entities = Vec::new();
    let mut off = REPORT_HEADER;
    while off + ENTITY_HEADER <= REPORT_LEN {
        let ls = u16::from_le_bytes([r[off], r[off + 1]]);
        let len = (ls & 0x03FF) as usize;
        let status = Status((ls >> 10) as u8);
        if len == 0 {
            break;
        }
        if len < ENTITY_HEADER || off + len > REPORT_LEN {
            return Err(CodecError::Truncated(off));
        }
        entities.push(Entity {
            status,
            cmd: r[off + 2],
            index: r[off + 3],
            data: r[off + ENTITY_HEADER..off + len].to_vec(),
        });
        off += align4(len);
    }
    Ok(Reply {
        echo: r[1],
        entities,
    })
}

/// One item of a device broadcast (vendor sheet "-1.广播包格式").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BroadcastItem {
    /// A physical key went down (key number, 0-based).
    KeyPress(u8),
    /// A physical key came up.
    KeyRelease(u8),
    /// The active key layer changed.
    LayerChanged(u8),
    /// The active profile changed.
    ProfileChanged(u8),
    Other {
        kind: u8,
        data: Vec<u8>,
    },
}

/// Parse the data of a broadcast entity (`cmd == 0xFF`) into items.
pub fn parse_broadcast(data: &[u8]) -> Vec<BroadcastItem> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let kind = data[i];
        if kind == 0x00 {
            break; // BRD_STOP
        }
        i += 1;
        let n = match kind {
            0x01..=0x7F => 1,
            0x80..=0xBF => 2,
            0xC0..=0xDF => 4,
            _ => {
                // 0xE0+: data[0] is the length, including itself.
                match data.get(i) {
                    Some(&l) if l >= 1 => l as usize,
                    _ => break,
                }
            }
        };
        let Some(payload) = data.get(i..i + n) else {
            break;
        };
        out.push(match kind {
            0x10 => BroadcastItem::KeyPress(payload[0]),
            0x11 => BroadcastItem::KeyRelease(payload[0]),
            0x03 => BroadcastItem::LayerChanged(payload[0]),
            0x05 => BroadcastItem::ProfileChanged(payload[0]),
            _ => BroadcastItem::Other {
                kind,
                data: payload.to_vec(),
            },
        });
        i += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn device_info_read_matches_the_spec_algorithm() {
        // Worked example: words 0x8021 + 0x0004 = 0x8025.
        let r = encode(0x80, &Request::read(cmd::DEVICE_INFO, 0).unwrap());
        assert_eq!(hex(&r[..8]), "21 80 25 80 04 00 00 00");
        assert!(r[8..].iter().all(|&b| b == 0));
    }

    #[test]
    fn reproduces_a_header_captured_by_a_third_party_tool() {
        // slinkybuky/sayo-signalrgb sends `22 04 28 04 04 00 02 00` (report 0x22, cmd 0x02).
        // Same checksum algorithm over the 64-byte variant: 0x0422 + 0x0004 + 0x0002.
        let mut r = [0u8; REPORT_LEN];
        r[..8].copy_from_slice(&[0x22, 0x04, 0, 0, 0x04, 0x00, 0x02, 0x00]);
        assert_eq!(checksum(&r), 0x0428);
    }

    #[test]
    fn save_carries_the_magic_and_nothing_else_can_write_flash() {
        let r = encode(ECHO, &Request::save());
        assert_eq!(&r[4..10], &[0x06, 0x00, 0x0D, 0x00, 0x96, 0x72]);
        assert_eq!(
            Request::write(cmd::SAVE, 0, vec![0x96, 0x72]),
            Err(CodecError::WriteForbidden(0x0D))
        );
        assert_eq!(
            Request::read(cmd::SAVE, 0),
            Err(CodecError::ReadForbidden(0x0D))
        );
    }

    #[test]
    fn dangerous_commands_cannot_be_encoded() {
        // VID/PID, option bytes, radio, password set/unlock, GPIO, reboot/reset/bootloader,
        // scripts, HID injection, reserved, broadcast.
        for c in [
            0x02u8, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x0E, 0x1A, 0x1E, 0x1F, 0x55, 0x96, 0xFF,
        ] {
            assert_eq!(
                Request::write(c, 0, vec![1]),
                Err(CodecError::WriteForbidden(c)),
                "write 0x{c:02X}"
            );
        }
        for c in [
            0x04u8, 0x05, 0x06, 0x07, 0x08, 0x0E, 0x1A, 0x1F, 0x55, 0x96, 0xFF,
        ] {
            assert_eq!(
                Request::read(c, 0),
                Err(CodecError::ReadForbidden(c)),
                "read 0x{c:02X}"
            );
        }
    }

    #[test]
    fn write_payload_limits() {
        assert!(Request::write(cmd::LIVE_LED, 0, vec![0; MAX_DATA]).is_ok());
        assert_eq!(
            Request::write(cmd::LIVE_LED, 0, vec![0; MAX_DATA + 1]),
            Err(CodecError::TooLong(57))
        );
        assert!(Request::write(cmd::LIVE_LED, 0, vec![]).is_err());
    }

    #[test]
    fn live_led_frame_for_three_keys() {
        let colors = [0xFF, 0, 0, 0xFF, 0, 0xFF, 0, 0xFF, 0, 0, 0xFF, 0xFF];
        let r = encode(
            ECHO,
            &Request::write(cmd::LIVE_LED, 0, colors.to_vec()).unwrap(),
        );
        assert_eq!(hex(&r[4..8]), "10 00 27 00");
        assert_eq!(&r[8..20], &colors);
        assert_eq!(decode(&r).unwrap().entities[0].data, colors);
    }

    #[test]
    fn decode_round_trip_and_alignment() {
        // Build a reply by hand with two entities, the first with a 5-byte payload (padded to 8).
        let mut r = [0u8; REPORT_LEN];
        r[0] = REPORT_ID;
        r[1] = ECHO;
        r[4..6].copy_from_slice(&(9u16 | (0x01 << 10)).to_le_bytes()); // status MORE
        r[6] = 0x10;
        r[7] = 2;
        r[8..13].copy_from_slice(&[1, 2, 3, 4, 5]);
        r[16..18].copy_from_slice(&6u16.to_le_bytes());
        r[18] = 0x11;
        r[19] = 0;
        r[20..22].copy_from_slice(&[9, 9]);
        let cs = checksum(&r);
        r[2..4].copy_from_slice(&cs.to_le_bytes());

        let reply = decode(&r).unwrap();
        assert_eq!(reply.entities.len(), 2);
        assert_eq!(reply.entities[0].status, Status::MORE);
        assert_eq!(reply.entities[0].data, vec![1, 2, 3, 4, 5]);
        assert_eq!(reply.entities[1].cmd, 0x11);
        assert_eq!(reply.entities[1].data, vec![9, 9]);
    }

    #[test]
    fn decode_rejects_corruption() {
        let mut r = encode(ECHO, &Request::read(cmd::KEY_DATA, 0).unwrap());
        r[10] ^= 1;
        assert!(matches!(decode(&r), Err(CodecError::BadChecksum { .. })));
        assert_eq!(decode(&r[..63]), Err(CodecError::BadLength(63)));
    }

    #[test]
    fn broadcast_items() {
        // key 1 down, layer 0, a 2-byte item, a variable item whose length byte (3) counts
        // itself, then a key-release whose data byte is missing (truncated: ignored).
        let data = [0x10, 1, 0x03, 0, 0x81, 0xAA, 0xBB, 0xE0, 3, 7, 0x00, 0x11];
        assert_eq!(
            parse_broadcast(&data),
            vec![
                BroadcastItem::KeyPress(1),
                BroadcastItem::LayerChanged(0),
                BroadcastItem::Other {
                    kind: 0x81,
                    data: vec![0xAA, 0xBB]
                },
                BroadcastItem::Other {
                    kind: 0xE0,
                    data: vec![3, 7, 0x00]
                },
            ]
        );
        // A stop byte ends the list.
        assert_eq!(
            parse_broadcast(&[0x11, 2, 0x00, 0x10, 0]),
            vec![BroadcastItem::KeyRelease(2)]
        );
    }
}
