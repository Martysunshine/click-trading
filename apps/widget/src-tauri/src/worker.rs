//! The device worker: the only code that talks to the pad.
//!
//! Runs on its own thread. Everything else (the panel UI, the pipe to Click Trading) sends it
//! [`Job`]s and receives [`WidgetState`] snapshots and key events.
//!
//! Trading mode ("claimed"): switch the pad to the trading layer, whose keys are mapped to
//! nothing, poll the physical key bitmap at 125 Hz and forward presses; lights are written into
//! LED slots in RAM. Releasing switches back to layer 0. Flash is written only by `Save`.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use clicker::backup::Backup;
use clicker::device::{find, hidapi::HidApi, Clicker, DeviceError};
use clicker::ipc::{DeviceSummary, LightFrame, LightPattern, ToTrading};
use clicker::model::{KeyAction, KeySlot, LedAction, LedEffect, LedSlot, Rgb};
use clicker::v2::BroadcastItem;
use serde::Serialize;
use serde_json::{json, Value};

use crate::config::{backups_dir, Config, Profile, Settings};

/// Layer used in trading mode. Factory mapping leaves layers 2-4 empty; the widget reserves 4.
pub const TRADING_LAYER: usize = 4;
const POLL_CLAIMED: Duration = Duration::from_millis(8);
const POLL_IDLE: Duration = Duration::from_millis(40);
const RECONNECT_EVERY: Duration = Duration::from_secs(3);
const FLASH_FOR: Duration = Duration::from_millis(160);

pub type Reply = Sender<Result<Value, String>>;

pub enum Cmd {
    SetKey { key: u8, action: KeyAction },
    SetLed { key: u8, action: LedAction },
    Save,
    Revert,
    BackupNow,
    Restore { path: PathBuf },
    SaveProfile { name: String },
    ApplyProfile { name: String },
    DeleteProfile { name: String },
    UpdateSettings(Settings),
    Refresh,
    // From Click Trading, via the pipe.
    TradingConnected(bool),
    Claim { labels: [String; 3] },
    Release { reason: String },
    Lights(LightFrame),
}

pub struct Job {
    pub cmd: Cmd,
    pub reply: Option<Reply>,
}

impl Job {
    pub fn new(cmd: Cmd) -> Self {
        Self { cmd, reply: None }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DeviceView {
    pub name: String,
    pub serial_tail: String,
    pub model_code: u16,
    pub firmware: u16,
    pub layers: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct KeyView {
    pub index: u8,
    pub action: KeyAction,
    pub describe: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LedView {
    pub index: u8,
    pub action: LedAction,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupEntry {
    pub file: String,
    pub path: String,
    pub modified: String,
}

/// Everything the panel shows.
#[derive(Debug, Clone, Serialize)]
pub struct WidgetState {
    pub connected: bool,
    pub device: Option<DeviceView>,
    pub keys: Vec<KeyView>,
    pub leds: Vec<LedView>,
    pub dirty: bool,
    pub trading_connected: bool,
    pub claimed: Option<[String; 3]>,
    pub trading_lights: Option<LightFrame>,
    pub pressed: [bool; 3],
    pub settings: Settings,
    pub profiles: Vec<String>,
    pub backups: Vec<BackupEntry>,
    pub error: Option<String>,
}

pub struct Worker {
    jobs: Receiver<Job>,
    emit: Box<dyn Fn(&WidgetState) + Send>,
    to_trading: tokio::sync::broadcast::Sender<ToTrading>,
    api: Option<HidApi>,
    pad: Option<Clicker>,
    keys: Vec<KeySlot>,
    leds: Vec<LedSlot>,
    /// What was on the pad at connect or last save, for Revert.
    saved: Option<(Vec<KeySlot>, Vec<LedSlot>)>,
    dirty: bool,
    config: Config,
    trading_connected: bool,
    claimed: Option<[String; 3]>,
    /// LED slots before trading lights touched them, restored on release.
    led_snapshot: Option<Vec<LedSlot>>,
    /// Key slots before claim, when the pad has no spare layer and layer 0 is rewritten.
    key_snapshot: Option<Vec<KeySlot>>,
    light_layer: usize,
    frame: Option<LightFrame>,
    flash_until: Option<Instant>,
    pressed: [bool; 3],
    last_connect_try: Option<Instant>,
    error: Option<String>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Worker {
    pub fn new(
        jobs: Receiver<Job>,
        emit: Box<dyn Fn(&WidgetState) + Send>,
        to_trading: tokio::sync::broadcast::Sender<ToTrading>,
    ) -> Self {
        Self {
            jobs,
            emit,
            to_trading,
            api: None,
            pad: None,
            keys: vec![],
            leds: vec![],
            saved: None,
            dirty: false,
            config: Config::load(),
            trading_connected: false,
            claimed: None,
            led_snapshot: None,
            key_snapshot: None,
            light_layer: 0,
            frame: None,
            flash_until: None,
            pressed: [false; 3],
            last_connect_try: None,
            error: None,
        }
    }

    pub fn run(mut self) {
        self.publish();
        loop {
            if self.pad.is_none() {
                self.try_connect();
            }
            let wait = if self.claimed.is_some() {
                POLL_CLAIMED
            } else {
                POLL_IDLE
            };
            match self.jobs.recv_timeout(wait) {
                Ok(job) => self.handle(job),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
            // Drain any further queued jobs before polling, so bursts of light frames coalesce.
            while let Ok(job) = self.jobs.try_recv() {
                self.handle(job);
            }
            self.tick();
        }
        // App is quitting: never leave the pad in trading mode.
        self.release_internal("widget closed");
    }

    // -- connection --------------------------------------------------------------------------

    fn try_connect(&mut self) {
        if self
            .last_connect_try
            .is_some_and(|t| t.elapsed() < RECONNECT_EVERY)
        {
            return;
        }
        self.last_connect_try = Some(Instant::now());
        let api = match self.api.take() {
            Some(mut api) => {
                let _ = api.refresh_devices();
                api
            }
            None => match HidApi::new() {
                Ok(a) => a,
                Err(e) => {
                    self.error = Some(format!("HID unavailable: {e}"));
                    return self.publish();
                }
            },
        };
        let found = find(&api).into_iter().next();
        let opened = found.map(|f| Clicker::open_found(&api, f));
        self.api = Some(api);
        match opened {
            None => {}
            Some(Err(e)) => {
                self.error = Some(format!("Could not open the pad: {e}"));
                self.publish();
            }
            Some(Ok(mut pad)) => {
                // A previous session may have left trading mode on (crash, kill): reset it.
                if pad.info.key_fn != 0 {
                    let _ = pad.set_layer(0);
                }
                self.pad = Some(pad);
                self.error = None;
                match self.reload() {
                    Ok(()) => {
                        self.saved = Some((self.keys.clone(), self.leds.clone()));
                        self.dirty = false;
                        self.ensure_auto_backup();
                    }
                    Err(e) => self.error = Some(e),
                }
                let _ = self.to_trading.send(ToTrading::Device {
                    device: self.summary(),
                });
                self.publish();
            }
        }
    }

    fn on_device_error(&mut self, e: &DeviceError) {
        let gone = matches!(e, DeviceError::Hid(_) | DeviceError::Timeout { .. });
        if gone {
            self.pad = None;
            self.pressed = [false; 3];
            if self.claimed.take().is_some() {
                let _ = self.to_trading.send(ToTrading::Released {
                    reason: "the pad was unplugged".into(),
                });
            }
            self.led_snapshot = None;
            self.key_snapshot = None;
            self.frame = None;
            let _ = self.to_trading.send(ToTrading::Device { device: None });
            self.error = Some("The pad was disconnected.".into());
        } else {
            self.error = Some(e.to_string());
        }
        self.publish();
    }

    fn reload(&mut self) -> Result<(), String> {
        let pad = self.pad.as_mut().ok_or("not connected")?;
        self.keys = pad.keys().map_err(err)?;
        self.leds = pad.leds().map_err(err)?;
        Ok(())
    }

    fn summary(&self) -> Option<DeviceSummary> {
        self.pad.as_ref().map(|p| DeviceSummary {
            name: p.found.product.clone(),
            model_code: p.info.model_code,
            firmware: p.info.firmware,
            keys: self.keys.len() as u8,
            live_lights: true,
        })
    }

    /// The first time a given pad is seen, keep a backup of how it was.
    fn ensure_auto_backup(&mut self) {
        let Some(pad) = self.pad.as_mut() else { return };
        let tail: String = pad
            .found
            .serial
            .chars()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let path = backups_dir().join(format!("first-seen-{tail}.clicker-backup.json"));
        if path.exists() {
            return;
        }
        if let Ok(b) = Backup::capture(pad, chrono::Local::now().to_rfc3339()) {
            let _ = std::fs::create_dir_all(backups_dir());
            let _ = std::fs::write(&path, serde_json::to_string_pretty(&b).unwrap_or_default());
        }
    }

    // -- periodic work ----------------------------------------------------------------------

    fn tick(&mut self) {
        let Some(pad) = self.pad.as_mut() else { return };
        // Keys: physical bitmap (bit set = released) plus any press broadcasts.
        let state = pad.key_state();
        let broadcasts = pad.poll_broadcasts(Duration::ZERO);
        match (state, broadcasts) {
            (Ok(bits), Ok(items)) => {
                let mut now = self.pressed;
                for (i, p) in now.iter_mut().enumerate() {
                    if let Some(&b) = bits.first() {
                        *p = b & (1 << i) == 0;
                    }
                }
                for item in items {
                    match item {
                        BroadcastItem::KeyPress(k) if (k as usize) < 3 => now[k as usize] = true,
                        BroadcastItem::KeyRelease(k) if (k as usize) < 3 => now[k as usize] = false,
                        _ => {}
                    }
                }
                if now != self.pressed {
                    if self.claimed.is_some() {
                        for (k, (&n, &was)) in now.iter().zip(self.pressed.iter()).enumerate() {
                            if n != was {
                                let _ = self.to_trading.send(ToTrading::Key {
                                    key: k as u8,
                                    pressed: n,
                                });
                            }
                        }
                    }
                    self.pressed = now;
                    self.publish();
                }
            }
            (Err(e), _) | (_, Err(e)) => return self.on_device_error(&e),
        }
        if self.flash_until.is_some_and(|t| Instant::now() >= t) {
            self.flash_until = None;
            if let Some(f) = self.frame {
                if let Err(e) = self.write_frame(f, false) {
                    self.error = Some(e);
                }
            }
        }
    }

    // -- jobs --------------------------------------------------------------------------------

    fn handle(&mut self, job: Job) {
        let result = self.run_cmd(job.cmd);
        if let Err(e) = &result {
            self.error = Some(e.clone());
        }
        if let Some(r) = job.reply {
            let _ = r.send(result);
        }
        self.publish();
    }

    fn run_cmd(&mut self, cmd: Cmd) -> Result<Value, String> {
        match cmd {
            Cmd::Refresh => {
                self.error = None;
                if self.pad.is_some() {
                    self.reload()?;
                } else {
                    self.last_connect_try = None;
                }
                Ok(Value::Null)
            }
            Cmd::SetKey { key, action } => {
                self.not_while_claimed()?;
                let mut slot = self.slot_key(key)?;
                slot.layers[0] = action;
                self.pad()?.write_key(&slot).map_err(err)?;
                self.keys[key as usize] = slot;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::SetLed { key, action } => {
                self.not_while_claimed()?;
                let mut slot = self.slot_led(key)?;
                slot.layers[0] = action;
                self.pad()?.write_led(&slot).map_err(err)?;
                self.leds[key as usize] = slot;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::Save => {
                self.not_while_claimed()?;
                self.pad()?.save().map_err(err)?;
                self.saved = Some((self.keys.clone(), self.leds.clone()));
                self.dirty = false;
                Ok(json!("saved"))
            }
            Cmd::Revert => {
                self.not_while_claimed()?;
                let (keys, leds) = self.saved.clone().ok_or("nothing to revert to")?;
                let pad = self.pad()?;
                for k in &keys {
                    pad.write_key(k).map_err(err)?;
                }
                for l in &leds {
                    pad.write_led(l).map_err(err)?;
                }
                self.keys = keys;
                self.leds = leds;
                self.dirty = false;
                Ok(Value::Null)
            }
            Cmd::BackupNow => {
                let pad = self.pad()?;
                let b = Backup::capture(pad, chrono::Local::now().to_rfc3339()).map_err(err)?;
                std::fs::create_dir_all(backups_dir()).map_err(err)?;
                let path = backups_dir().join(format!(
                    "{}.clicker-backup.json",
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                ));
                std::fs::write(&path, serde_json::to_string_pretty(&b).map_err(err)?)
                    .map_err(err)?;
                Ok(json!(path.display().to_string()))
            }
            Cmd::Restore { path } => {
                self.not_while_claimed()?;
                let b: Backup = serde_json::from_str(&std::fs::read_to_string(&path).map_err(err)?)
                    .map_err(err)?;
                let pad = self.pad()?;
                if !b.matches(&pad.info, &pad.found.serial) {
                    return Err("That backup is from a different pad.".into());
                }
                b.restore(pad).map_err(err)?;
                self.reload()?;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::SaveProfile { name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err("Give the profile a name.".into());
                }
                let p = Profile {
                    name,
                    keys: self.keys.iter().map(|k| k.layers[0]).collect(),
                    leds: self.leds.iter().map(|l| l.layers[0]).collect(),
                };
                self.config.upsert_profile(p);
                self.config.save().map_err(err)?;
                Ok(Value::Null)
            }
            Cmd::ApplyProfile { name } => {
                self.not_while_claimed()?;
                let p = self
                    .config
                    .profiles
                    .iter()
                    .find(|p| p.name == name)
                    .cloned()
                    .ok_or("no such profile")?;
                for (i, a) in p.keys.iter().enumerate().take(self.keys.len()) {
                    let mut slot = self.keys[i].clone();
                    slot.layers[0] = *a;
                    self.pad()?.write_key(&slot).map_err(err)?;
                    self.keys[i] = slot;
                }
                for (i, a) in p.leds.iter().enumerate().take(self.leds.len()) {
                    let mut slot = self.leds[i].clone();
                    slot.layers[0] = *a;
                    self.pad()?.write_led(&slot).map_err(err)?;
                    self.leds[i] = slot;
                }
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::DeleteProfile { name } => {
                self.config.profiles.retain(|p| p.name != name);
                self.config.save().map_err(err)?;
                Ok(Value::Null)
            }
            Cmd::UpdateSettings(s) => {
                let mut s = s;
                s.trading_brightness = s.trading_brightness.clamp(5, 100);
                self.config.settings = s;
                self.config.save().map_err(err)?;
                Ok(Value::Null)
            }
            Cmd::TradingConnected(on) => {
                self.trading_connected = on;
                if !on {
                    self.release_internal("Click Trading disconnected");
                }
                Ok(Value::Null)
            }
            Cmd::Claim { labels } => {
                self.claim(labels)?;
                Ok(Value::Null)
            }
            Cmd::Release { reason } => {
                self.release_internal(&reason);
                Ok(Value::Null)
            }
            Cmd::Lights(frame) => {
                if self.claimed.is_none() {
                    return Ok(Value::Null);
                }
                self.frame = Some(frame);
                self.write_frame(frame, true)?;
                Ok(Value::Null)
            }
        }
    }

    fn pad(&mut self) -> Result<&mut Clicker, String> {
        self.pad
            .as_mut()
            .ok_or_else(|| "The pad is not connected.".to_string())
    }

    fn not_while_claimed(&self) -> Result<(), String> {
        if self.claimed.is_some() {
            Err("Click Trading has the keys right now. Release them in Click Trading first.".into())
        } else {
            Ok(())
        }
    }

    fn slot_key(&self, key: u8) -> Result<KeySlot, String> {
        self.keys
            .get(key as usize)
            .cloned()
            .ok_or_else(|| format!("no key {key}"))
    }

    fn slot_led(&self, key: u8) -> Result<LedSlot, String> {
        self.leds
            .get(key as usize)
            .cloned()
            .ok_or_else(|| format!("no LED {key}"))
    }

    // -- trading mode ------------------------------------------------------------------------

    fn claim(&mut self, labels: [String; 3]) -> Result<(), String> {
        if self.claimed.is_some() {
            self.claimed = Some(labels);
            return Ok(());
        }
        let layers = self.keys.first().map_or(0, |k| k.layers.len());
        let follow = self.config.settings.lights_follow_layer;
        let pad = self.pad.as_mut().ok_or("The pad is not connected.")?;
        if layers > TRADING_LAYER {
            // Make sure the trading layer types nothing, then switch to it.
            for slot in &mut self.keys {
                if slot.layers[TRADING_LAYER] != KeyAction::none() {
                    slot.layers[TRADING_LAYER] = KeyAction::none();
                    pad.write_key(slot).map_err(err)?;
                }
            }
            pad.set_layer(TRADING_LAYER as u8).map_err(err)?;
            self.light_layer = if follow { TRADING_LAYER } else { 0 };
        } else {
            // No spare layer: silence layer 0 in RAM and restore it on release.
            self.key_snapshot = Some(self.keys.clone());
            for slot in &mut self.keys {
                slot.layers[0] = KeyAction::none();
                pad.write_key(slot).map_err(err)?;
            }
            self.light_layer = 0;
        }
        self.led_snapshot = Some(self.leds.clone());
        self.claimed = Some(labels);
        let _ = self.to_trading.send(ToTrading::Claimed);
        let amber = LightFrame::solid(Rgb::new(255, 150, 0).scaled(25));
        self.frame = Some(amber);
        self.write_frame(amber, false)?;
        Ok(())
    }

    fn release_internal(&mut self, reason: &str) {
        if self.claimed.take().is_none() {
            return;
        }
        self.frame = None;
        self.flash_until = None;
        if let Some(pad) = self.pad.as_mut() {
            let _ = pad.set_layer(0);
            if let Some(keys) = self.key_snapshot.take() {
                for k in &keys {
                    let _ = pad.write_key(k);
                }
                self.keys = keys;
            }
            if let Some(leds) = self.led_snapshot.take() {
                for (orig, now) in leds.iter().zip(self.leds.iter()) {
                    if orig != now {
                        let _ = pad.write_led(orig);
                    }
                }
                self.leds = leds;
            }
        }
        let _ = self.to_trading.send(ToTrading::Released {
            reason: reason.into(),
        });
    }

    /// Map a frame to LED-slot effects and write the slots that changed.
    fn write_frame(&mut self, frame: LightFrame, allow_flash: bool) -> Result<(), String> {
        let bright = self.config.settings.trading_brightness;
        let layer = self.light_layer;
        let flashing = allow_flash && frame.pattern == LightPattern::Flash;
        if flashing {
            self.flash_until = Some(Instant::now() + FLASH_FOR);
        }
        let pad = self.pad.as_mut().ok_or("The pad is not connected.")?;
        for (i, slot) in self.leds.iter_mut().enumerate() {
            let color = frame
                .colors
                .get(i)
                .copied()
                .unwrap_or(Rgb::OFF)
                .scaled(bright);
            let mut a = slot.layers[layer];
            a.mode &= !0x30; // static colour source
            a.event = 0;
            a.color_table = 0;
            match frame.pattern {
                LightPattern::Solid | LightPattern::Flash => {
                    a.set(LedEffect::Static, 0);
                    a.color = if flashing {
                        Rgb::new(255, 255, 255).scaled(bright)
                    } else {
                        color
                    };
                }
                LightPattern::Pulse => {
                    a.set(LedEffect::Breathing, 1);
                    a.on_time = 60;
                    a.off_time = 60;
                    a.color = color;
                }
                LightPattern::Blink => {
                    a.set(LedEffect::Blink, 0);
                    a.on_time = 15;
                    a.off_time = 15;
                    a.color = color;
                }
                LightPattern::Off => {
                    a.set(LedEffect::Static, 0);
                    a.color = Rgb::OFF;
                }
            }
            if slot.layers[layer] != a {
                let mut next = slot.clone();
                next.layers[layer] = a;
                pad.write_led(&next).map_err(err)?;
                *slot = next;
            }
        }
        Ok(())
    }

    // -- state -------------------------------------------------------------------------------

    fn backups(&self) -> Vec<BackupEntry> {
        let mut v: Vec<BackupEntry> = std::fs::read_dir(backups_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .ends_with(".clicker-backup.json")
            })
            .map(|e| {
                let modified = e
                    .metadata()
                    .and_then(|m| m.modified())
                    .map(|t| {
                        chrono::DateTime::<chrono::Local>::from(t)
                            .format("%Y-%m-%d %H:%M")
                            .to_string()
                    })
                    .unwrap_or_default();
                BackupEntry {
                    file: e.file_name().to_string_lossy().into_owned(),
                    path: e.path().display().to_string(),
                    modified,
                }
            })
            .collect();
        v.sort_by(|a, b| b.modified.cmp(&a.modified));
        v
    }

    fn publish(&self) {
        let state = WidgetState {
            connected: self.pad.is_some(),
            device: self.pad.as_ref().map(|p| DeviceView {
                name: p.found.product.clone(),
                serial_tail: p
                    .found
                    .serial
                    .chars()
                    .rev()
                    .take(6)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect(),
                model_code: p.info.model_code,
                firmware: p.info.firmware,
                layers: self.keys.first().map_or(0, |k| k.layers.len()),
            }),
            keys: self
                .keys
                .iter()
                .map(|k| KeyView {
                    index: k.index,
                    action: k.layers[0],
                    describe: k.layers[0].describe(),
                })
                .collect(),
            leds: self
                .leds
                .iter()
                .map(|l| LedView {
                    index: l.index,
                    action: l.layers[0],
                })
                .collect(),
            dirty: self.dirty,
            trading_connected: self.trading_connected,
            claimed: self.claimed.clone(),
            trading_lights: if self.claimed.is_some() {
                self.frame
            } else {
                None
            },
            pressed: self.pressed,
            settings: self.config.settings.clone(),
            profiles: self
                .config
                .profiles
                .iter()
                .map(|p| p.name.clone())
                .collect(),
            backups: self.backups(),
            error: self.error.clone(),
        };
        (self.emit)(&state);
    }
}
