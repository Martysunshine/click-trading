//! Full snapshot of a pad's editable configuration, for safe experiments and restore.

use serde::{Deserialize, Serialize};

use crate::model::{hex_bytes, DeviceInfo, KeySlot, LedSlot, SystemInfo};

pub const FORMAT: &str = "click-trading/clicker-backup";
pub const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawSlot {
    pub index: u8,
    #[serde(with = "hex_bytes")]
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backup {
    pub format: String,
    pub version: u32,
    pub taken_at: String,
    pub product: String,
    pub serial: String,
    pub name: String,
    pub info: DeviceInfo,
    pub system: Option<SystemInfo>,
    pub keys: Vec<KeySlot>,
    pub leds: Vec<LedSlot>,
    pub color_tables: Vec<RawSlot>,
    #[serde(default, with = "opt_hex")]
    pub led_effect: Option<Vec<u8>>,
}

impl Backup {
    /// Is this backup from the pad described by `info` / `serial`?
    pub fn matches(&self, info: &DeviceInfo, serial: &str) -> bool {
        self.info.model_code == info.model_code && self.serial == serial
    }
}

#[cfg(feature = "hid")]
impl Backup {
    /// Read everything restorable from the pad. Reads only.
    pub fn capture(
        c: &mut crate::device::Clicker,
        taken_at: String,
    ) -> Result<Self, crate::device::DeviceError> {
        let info = c.device_info()?;
        let name = c.name(0).unwrap_or_default();
        let system = c.system_info().ok();
        let keys = c.keys()?;
        let leds = c.leds()?;
        let color_tables = match c.color_tables() {
            Ok(t) => t
                .into_iter()
                .map(|(index, data)| RawSlot { index, data })
                .collect(),
            Err(crate::device::DeviceError::Unsupported(_)) => Vec::new(),
            Err(e) => return Err(e),
        };
        let led_effect = match c.led_effect() {
            Ok(b) => Some(b),
            Err(crate::device::DeviceError::Unsupported(_)) => None,
            Err(e) => return Err(e),
        };
        Ok(Self {
            format: FORMAT.into(),
            version: VERSION,
            taken_at,
            product: c.found.product.clone(),
            serial: c.found.serial.clone(),
            name,
            info,
            system,
            keys,
            leds,
            color_tables,
            led_effect,
        })
    }

    /// Write the backup's keys, LEDs, colour tables and global effect back into RAM, verifying
    /// each by read-back. Does not save to flash; the caller decides.
    pub fn restore(
        &self,
        c: &mut crate::device::Clicker,
    ) -> Result<usize, crate::device::DeviceError> {
        use crate::v2::cmd;
        let mut n = 0;
        for t in &self.color_tables {
            c.write_raw_checked(cmd::COLOR_TABLE, t.index, t.data.clone())?;
            n += 1;
        }
        for k in &self.keys {
            c.write_key(k)?;
            n += 1;
        }
        for l in &self.leds {
            c.write_led(l)?;
            n += 1;
        }
        if let Some(e) = &self.led_effect {
            c.write_raw_checked(cmd::LED_EFFECT, 0, e.clone())?;
            n += 1;
        }
        Ok(n)
    }
}

mod opt_hex {
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(b: &Option<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        match b {
            Some(b) => s.serialize_some(&hex::encode(b)),
            None => s.serialize_none(),
        }
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Vec<u8>>, D::Error> {
        Option::<String>::deserialize(d)?
            .map(|s| hex::decode(s).map_err(serde::de::Error::custom))
            .transpose()
    }
}
