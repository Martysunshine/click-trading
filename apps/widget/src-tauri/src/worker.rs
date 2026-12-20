//! The device worker: the only code that talks to the pad.
//!
//! Runs on its own thread. Everything else (the panel UI, the pipe to Click Trading) sends it
//! [`Job`]s and receives [`WidgetState`] snapshots and key events.
//!
//! Layers on the pad:
//! - **Layer 0** holds the mapping the pad performs by itself (and keeps on other computers).
//! - **Layer 2** is the quick lock: silent keys, lights off.
//! - **Layer 3** is used while Click Widget handles the keys (quick lock, PC actions, combos):
//!   keys whose action this PC can reproduce send nothing and Click Widget performs them; keys
//!   only the pad can do (screen brightness, mouse, ...) keep their own action. LED settings are
//!   mirrored from layer 0 so the lights look the same.
//! - **Layer 4** is Click Trading's: silent keys, live trading lights.
//!
//! Flash is written only by `Save`, always with layer 0 active.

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

use crate::chords::{Chords, Press};
use crate::config::{backups_dir, Combo, Config, PadPrefs, Profile, Settings};
use crate::hostactions::{self, Outcome, PcAction};
use crate::lockgesture::{Gesture, LockGesture, AGAIN_WITHIN};

/// Layer used while the pad is locked: silent keys, lights off.
pub const LOCK_LAYER: usize = 2;
/// Layer used while Click Widget performs actions on the PC.
pub const WIDGET_LAYER: usize = 3;
/// Layer used in trading mode. Factory mapping leaves layers 2-4 empty; the widget reserves 3-4.
pub const TRADING_LAYER: usize = 4;
const POLL_FAST: Duration = Duration::from_millis(8);
const POLL_IDLE: Duration = Duration::from_millis(40);
const RECONNECT_EVERY: Duration = Duration::from_secs(3);
const FLASH_FOR: Duration = Duration::from_millis(160);
/// A problem is shown for this long, then cleared (the panel must not keep a stale message).
const ERROR_FOR: Duration = Duration::from_secs(6);
/// One press of a brightness key changes the lights by this much, in percent.
const BRIGHTNESS_STEP: u8 = 10;
/// How often to look again whether this system lets Click Widget type.
const TYPING_CHECK: Duration = Duration::from_secs(5);
/// All three keys.
const ALL_KEYS: u8 = 0b111;

pub type Reply = Sender<Result<Value, String>>;

pub enum Cmd {
    SetKey {
        key: u8,
        action: KeyAction,
    },
    SetLed {
        key: u8,
        action: LedAction,
    },
    SetPcAction {
        key: u8,
        action: Option<PcAction>,
    },
    SetCombo {
        keys: Vec<u8>,
        action: Option<PcAction>,
    },
    SetBrightness(u8),
    TryAction(PcAction),
    Save,
    Revert,
    BackupNow,
    Restore {
        path: PathBuf,
    },
    SaveProfile {
        name: String,
    },
    ApplyProfile {
        name: String,
    },
    DeleteProfile {
        name: String,
    },
    UpdateSettings(Settings),
    /// Lock (keys and lights off) or unlock the pad, as the quick-lock gesture does.
    SetLocked(bool),
    Refresh,
    /// The app is quitting: hand the keys back and leave the pad on its normal layer.
    Shutdown,
    // From Click Trading, via the pipe.
    TradingConnected(bool),
    Claim {
        labels: [String; 3],
    },
    Release {
        reason: String,
    },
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
    /// What the pad does by itself (layer 0), also on other computers.
    pub action: KeyAction,
    pub describe: String,
    /// What Click Widget does instead on this PC, if set.
    pub pc_action: Option<PcAction>,
    pub pc_describe: Option<String>,
    /// Click Widget can do the pad's own action itself while it handles the keys. When false
    /// (mouse, tap/hold, layer keys) the key does nothing then, and the panel says so.
    pub widget_can_do: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LedView {
    pub index: u8,
    /// The light as chosen: colour at full brightness.
    pub action: LedAction,
    /// The colour the pad actually shows (after brightness).
    pub shown: Rgb,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComboView {
    pub keys: Vec<u8>,
    pub action: PcAction,
    pub describe: String,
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
    pub combos: Vec<ComboView>,
    pub brightness: u8,
    /// Click Widget is handling the keys (PC actions or combos are set).
    pub widget_mode: bool,
    pub dirty: bool,
    pub trading_connected: bool,
    pub claimed: Option<[String; 3]>,
    pub trading_lights: Option<LightFrame>,
    pub pressed: [bool; 3],
    pub settings: Settings,
    pub profiles: Vec<String>,
    pub backups: Vec<BackupEntry>,
    pub error: Option<String>,
    /// Increments every time a pad is plugged in while the app runs (not at start-up).
    pub plug_seq: u64,
    /// The pad is locked: its keys do nothing and its lights are off until it is unlocked.
    pub locked: bool,
}

pub struct Worker {
    jobs: Receiver<Job>,
    emit: Box<dyn Fn(&WidgetState) + Send>,
    to_trading: tokio::sync::broadcast::Sender<ToTrading>,
    api: Option<HidApi>,
    pad: Option<Clicker>,
    pad_id: String,
    keys: Vec<KeySlot>,
    leds: Vec<LedSlot>,
    /// What was on the pad at connect or last save, for Revert (with the per-pad prefs then).
    saved: Option<(Vec<KeySlot>, Vec<LedSlot>, PadPrefs)>,
    dirty: bool,
    config: Config,
    widget_mode: bool,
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
    /// Widget mode: which keys count as pressed together, and held-key repeat.
    chords: Chords,
    /// Key sets that have a combo action, cached for the poll loop.
    combo_masks: Vec<u8>,
    /// The problem being shown and since when, so it can expire.
    error_shown: Option<(String, Instant)>,
    /// Brightness before a "lights off" key, restored by "lights on".
    lights_were: Option<u8>,
    /// Quick lock: the pad is silent and dark until the gesture (or the panel) unlocks it.
    locked: bool,
    lock: LockGesture,
    /// A three-key press that may be the first half of the lock gesture; if no second one
    /// follows in time it does its combo (if one is set).
    pending_triple: Option<Instant>,
    /// For a pad that shows layer-0 lights whatever the layer: those lights, to put back on unlock.
    lock_led_snapshot: Option<Vec<LedSlot>>,
    last_connect_try: Option<Instant>,
    ever_connected: bool,
    plug_seq: u64,
    error: Option<String>,
    /// Why the pad cannot be opened (no access to it, no HID). Unlike `error`, which clears
    /// after a while, it shows for as long as it lasts, through every retry.
    connect_error: Option<String>,
    /// Whether this system lets Click Widget type, as last checked: it decides which keys
    /// Click Widget performs and which stay on the pad. On macOS the Accessibility permission
    /// can be granted, or taken back, while Click Widget runs.
    typing: bool,
    typing_checked: Instant,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Short, distinctive id for a pad: SayoDevice serials end in padding (`…FFFFFFFF00`), so use
/// the start.
fn serial_id(serial: &str) -> String {
    serial
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect()
}

/// The same light switched off: static, black, and dark when pressed too.
fn dark(mut a: LedAction) -> LedAction {
    a.mode &= !0x30; // static colour source
    a.set(LedEffect::Static, 0);
    a.color = Rgb::OFF;
    a.event = 0;
    a.color_table = 0;
    a
}

fn mask_of(p: &[bool; 3]) -> u8 {
    p.iter()
        .enumerate()
        .fold(0, |m, (i, &on)| if on { m | (1 << i) } else { m })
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
            pad_id: String::new(),
            keys: vec![],
            leds: vec![],
            saved: None,
            dirty: false,
            config: Config::load(),
            widget_mode: false,
            trading_connected: false,
            claimed: None,
            led_snapshot: None,
            key_snapshot: None,
            light_layer: 0,
            frame: None,
            flash_until: None,
            pressed: [false; 3],
            chords: Chords::default(),
            combo_masks: vec![],
            error_shown: None,
            lights_were: None,
            locked: false,
            lock: LockGesture::default(),
            pending_triple: None,
            lock_led_snapshot: None,
            last_connect_try: None,
            ever_connected: false,
            plug_seq: 0,
            error: None,
            connect_error: None,
            typing: hostactions::typing_available(),
            typing_checked: Instant::now(),
        }
    }

    pub fn run(mut self) {
        self.publish();
        loop {
            if self.pad.is_none() {
                self.try_connect();
            }
            let wait = if self.claimed.is_some() || self.widget_mode || self.locked {
                POLL_FAST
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
        self.shutdown();
    }

    /// Never leave the pad locked, or in trading or widget mode, when the app goes away.
    fn shutdown(&mut self) {
        if let Err(e) = self.set_locked(false) {
            self.error = Some(e);
        }
        self.release_internal("Click Widget closed");
        if let Some(pad) = self.pad.as_mut() {
            let _ = pad.set_layer(0);
        }
        self.widget_mode = false;
        hostactions::release_input();
    }

    // -- per-pad preferences -----------------------------------------------------------------

    fn prefs(&self) -> PadPrefs {
        self.config
            .pads
            .get(&self.pad_id)
            .cloned()
            .unwrap_or_default()
    }

    fn prefs_mut(&mut self) -> &mut PadPrefs {
        self.config.pads.entry(self.pad_id.clone()).or_default()
    }

    fn save_config(&mut self) -> Result<(), String> {
        self.config.save().map_err(err)
    }

    /// The colour chosen for a key, at full brightness.
    fn base_color(&self, i: usize) -> Rgb {
        let fallback = self
            .leds
            .get(i)
            .map(|l| l.layers[0].color)
            .unwrap_or_default();
        self.prefs().base_color(i).unwrap_or(fallback)
    }

    fn base_layer(&self) -> u8 {
        if self.widget_mode {
            WIDGET_LAYER as u8
        } else {
            0
        }
    }

    fn layer_count(&self) -> usize {
        self.keys.first().map_or(0, |k| k.layers.len())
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
                    self.connect_error = Some(format!("HID unavailable: {e}"));
                    return self.publish();
                }
            },
        };
        let found = find(&api).into_iter().next();
        let opened = found.map(|f| Clicker::open_found(&api, f));
        self.api = Some(api);
        match opened {
            None => {
                // No pad on the bus: a problem opening the last one is no longer news.
                if self.connect_error.take().is_some() {
                    self.publish();
                }
            }
            Some(Err(e)) => {
                self.connect_error = Some(format!("Could not open the pad: {e}"));
                self.publish();
            }
            Some(Ok(mut pad)) => {
                self.connect_error = None;
                // A previous session may have left trading or widget mode on: reset it.
                if pad.info.key_fn != 0 {
                    let _ = pad.set_layer(0);
                }
                self.pad_id = serial_id(&pad.found.serial);
                self.pad = Some(pad);
                self.widget_mode = false;
                self.forget_lock();
                self.error = None;
                if self.ever_connected {
                    self.plug_seq += 1;
                }
                self.ever_connected = true;
                match self.reload() {
                    Ok(()) => {
                        self.ensure_auto_backup();
                        if let Err(e) = self.after_connect() {
                            self.error = Some(e);
                        }
                        self.saved = Some((self.keys.clone(), self.leds.clone(), self.prefs()));
                        self.dirty = false;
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

    /// Bring a freshly connected pad in line with what Click Widget remembers about it.
    fn after_connect(&mut self) -> Result<(), String> {
        let n = self.leds.len();
        let colors: Vec<Rgb> = self.leds.iter().map(|l| l.layers[0].color).collect();
        let prefs = self.prefs_mut();
        if prefs.base_colors.len() < n {
            // First time: the pad's colours are the chosen colours.
            for (i, c) in colors.iter().enumerate() {
                if prefs.base_color(i).is_none() {
                    prefs.set_base_color(i, *c);
                }
            }
        }
        self.save_config()?;
        if self.prefs().brightness != 100 {
            self.apply_brightness()?;
        }
        self.sync_mode()
    }

    fn on_device_error(&mut self, e: &DeviceError) {
        let gone = matches!(e, DeviceError::Hid(_) | DeviceError::Timeout { .. });
        if gone {
            self.pad = None;
            self.pressed = [false; 3];
            self.widget_mode = false;
            self.chords.reset(0);
            // Unplugged: the pad comes back with its saved settings, so unlocked.
            self.forget_lock();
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
        let id = serial_id(&pad.found.serial);
        let path = backups_dir().join(format!("first-seen-{id}.clicker-backup.json"));
        if path.exists() {
            return;
        }
        if let Ok(b) = Backup::capture(pad, chrono::Local::now().to_rfc3339()) {
            let _ = std::fs::create_dir_all(backups_dir());
            let _ = std::fs::write(&path, serde_json::to_string_pretty(&b).unwrap_or_default());
        }
    }

    // -- widget mode -------------------------------------------------------------------------

    /// Enter or leave widget mode to match the settings. Trading mode takes precedence: the
    /// layer is switched when the trading app releases the keys.
    fn sync_mode(&mut self) -> Result<(), String> {
        let prefs = self.prefs();
        let quick_lock = self.config.settings.quick_lock;
        let want = prefs.needs_widget() || quick_lock;
        self.combo_masks = prefs.combos.iter().map(Combo::mask).collect();
        if quick_lock && !self.combo_masks.contains(&ALL_KEYS) {
            // So a key waits for the other two: three keys together is the lock gesture.
            self.combo_masks.push(ALL_KEYS);
        }
        if self.pad.is_none() {
            return Ok(());
        }
        if want && self.layer_count() <= WIDGET_LAYER {
            return Err(
                "This pad has no spare layer for quick lock, PC actions and combos.".into(),
            );
        }
        if want {
            // Keys Click Widget performs go silent; keys only the pad can do keep their action.
            // The normal lights are mirrored onto the layer.
            let mirror: Vec<LedSlot> = self.leds.clone();
            let pad = self.pad.as_mut().ok_or("The pad is not connected.")?;
            for (i, slot) in self.keys.iter_mut().enumerate() {
                let action =
                    hostactions::widget_layer_action(&slot.layers[0], prefs.pc_action(i).is_some());
                if slot.layers[WIDGET_LAYER] != action {
                    slot.layers[WIDGET_LAYER] = action;
                    pad.write_key(slot).map_err(err)?;
                }
            }
            for (slot, src) in self.leds.iter_mut().zip(mirror) {
                if slot.layers[WIDGET_LAYER] != src.layers[0] {
                    slot.layers[WIDGET_LAYER] = src.layers[0];
                    pad.write_led(slot).map_err(err)?;
                }
            }
        }
        let changed = want != self.widget_mode;
        self.widget_mode = want;
        if changed {
            // A key that is down right now must not fire late in the new mode.
            self.chords.reset(mask_of(&self.pressed));
        }
        if changed && self.claimed.is_none() && !self.locked {
            let layer = self.base_layer();
            self.pad()?.set_layer(layer).map_err(err)?;
        }
        Ok(())
    }

    /// Write a layer-0 light, mirrored to the widget layer while in widget mode.
    fn put_led(&mut self, i: usize, action: LedAction) -> Result<(), String> {
        let mut slot = self.slot_led(i as u8)?;
        slot.layers[0] = action;
        if self.widget_mode && slot.layers.len() > WIDGET_LAYER {
            slot.layers[WIDGET_LAYER] = action;
        }
        self.pad()?.write_led(&slot).map_err(err)?;
        self.leds[i] = slot;
        Ok(())
    }

    fn apply_brightness(&mut self) -> Result<(), String> {
        let pct = self.prefs().brightness;
        for i in 0..self.leds.len() {
            let mut a = self.leds[i].layers[0];
            a.color = self.base_color(i).scaled(pct);
            if a != self.leds[i].layers[0] {
                self.put_led(i, a)?;
            }
        }
        Ok(())
    }

    /// Set the brightness preference and the lights to match.
    fn set_brightness(&mut self, pct: u8) -> Result<(), String> {
        let pct = pct.min(100);
        if pct == self.prefs().brightness {
            return Ok(());
        }
        self.prefs_mut().brightness = pct;
        self.save_config()?;
        self.apply_brightness()
    }

    fn adjust_brightness(&mut self, step: i8) -> Result<(), String> {
        if step == 0 {
            return self.pad_control(KeyAction::OP_LIGHTS_TOGGLE);
        }
        let next = (self.prefs().brightness as i16 + step as i16).clamp(0, 100);
        self.set_brightness(next as u8)
    }

    /// The pad's own light controls, done by Click Widget while it handles the keys (the pad
    /// cannot see the press then). Brightness is remembered with the pad's preferences; effect
    /// and speed changes are live on the pad until saved, like edits in the panel.
    fn pad_control(&mut self, op: u8) -> Result<(), String> {
        let cur = self.prefs().brightness;
        match op {
            KeyAction::OP_BRIGHTNESS_UP => self.set_brightness(cur.saturating_add(BRIGHTNESS_STEP)),
            KeyAction::OP_BRIGHTNESS_DOWN => {
                self.set_brightness(cur.saturating_sub(BRIGHTNESS_STEP))
            }
            KeyAction::OP_LIGHTS_OFF => self.lights_off(),
            KeyAction::OP_LIGHTS_ON => self.lights_on(),
            KeyAction::OP_LIGHTS_TOGGLE if cur > 0 => self.lights_off(),
            KeyAction::OP_LIGHTS_TOGGLE => self.lights_on(),
            KeyAction::OP_EFFECT_NEXT => {
                // All keys move to the same next effect, so they stay in step.
                let first = self.leds.first().map(|l| l.layers[0].effect());
                let next = hostactions::next_effect(first.ok_or("The pad has no lights.")?);
                self.restyle_lights(|a| hostactions::with_effect(a, next))
            }
            KeyAction::OP_SPEED_UP => {
                self.restyle_lights(|a| hostactions::with_speed_step(a, true))
            }
            KeyAction::OP_SPEED_DOWN => {
                self.restyle_lights(|a| hostactions::with_speed_step(a, false))
            }
            other => Err(format!(
                "{} can only be done by the pad itself",
                KeyAction::control_name(other)
            )),
        }
    }

    fn lights_off(&mut self) -> Result<(), String> {
        let cur = self.prefs().brightness;
        if cur > 0 {
            self.lights_were = Some(cur);
        }
        self.set_brightness(0)
    }

    fn lights_on(&mut self) -> Result<(), String> {
        if self.prefs().brightness > 0 {
            return Ok(());
        }
        let back = self.lights_were.take().filter(|&b| b > 0).unwrap_or(100);
        self.set_brightness(back)
    }

    /// Change every light's layer-0 effect the same way (live, not saved).
    fn restyle_lights(&mut self, f: impl Fn(LedAction) -> LedAction) -> Result<(), String> {
        for i in 0..self.leds.len() {
            let a = self.leds[i].layers[0];
            let b = f(a);
            if b != a {
                self.put_led(i, b)?;
                self.dirty = true;
            }
        }
        Ok(())
    }

    /// Perform what a key or combo is set to do on this PC.
    fn perform(&mut self, a: &PcAction) {
        let done = match hostactions::perform(a) {
            Ok(Outcome::Done) => Ok(()),
            Ok(Outcome::Brightness(step)) => self.adjust_brightness(step),
            Ok(Outcome::Pad(op)) => self.pad_control(op),
            Err(e) => Err(e),
        };
        if let Err(e) = done {
            self.error = Some(e);
        }
    }

    /// Perform a press. Two or three keys together do their combo; if that key set has no
    /// combo, each key does its own action. `repeat` is a held key repeating: only actions that
    /// repeat on a real keyboard (typing, volume, brightness) are performed again.
    fn fire(&mut self, mask: u8, repeat: bool) {
        let prefs = self.prefs();
        if mask.count_ones() >= 2 {
            if repeat {
                return;
            }
            if let Some(Combo { action, .. }) = prefs.combo(mask).cloned() {
                return self.perform(&action);
            }
        }
        for i in 0..3usize {
            if mask & (1 << i) == 0 {
                continue;
            }
            // On Click Widget's layer the pad already did what only it can do (screen brightness,
            // mouse, ...): don't do it twice.
            let on_pad = self.keys.get(i).is_some_and(|k| {
                k.layers
                    .get(WIDGET_LAYER)
                    .is_some_and(|a| *a != KeyAction::none())
            });
            if on_pad {
                continue;
            }
            // The key's PC action, else what the pad itself would do (its saved mapping).
            let own = self.keys.get(i).map(|k| k.layers[0]);
            let action = prefs
                .pc_action(i)
                .cloned()
                .or_else(|| own.as_ref().and_then(hostactions::from_key_action));
            match action {
                Some(a) if repeat && !hostactions::repeats(&a) => {}
                Some(a) => self.perform(&a),
                None => match own {
                    // Say why the key did nothing, rather than failing silently.
                    Some(k) if !repeat && !hostactions::widget_can_do(&k) => {
                        self.error = Some(format!(
                            "K{n}'s own action ({}) can't run while Click Widget handles the keys. \
                             Give K{n} a shortcut, media or pad action.",
                            k.describe(),
                            n = i + 1
                        ));
                    }
                    _ => {}
                },
            }
        }
    }

    /// Widget-mode key handling; the rules live in [`Chords`] and [`LockGesture`]. True when
    /// the panel should be refreshed (brightness, lights, the lock or a problem changed).
    fn widget_keys(&mut self, down: u8) -> bool {
        let now = Instant::now();
        let quick_lock = self.config.settings.quick_lock;
        if quick_lock && self.lock.step(down, now) == Some(Gesture::Toggle) {
            if let Err(e) = self.set_locked(true) {
                self.error = Some(e);
            }
            return true;
        }
        let before = (self.prefs().brightness, self.dirty, self.error.clone());
        match self.chords.step(down, now, &self.combo_masks) {
            // Maybe the first half of the lock gesture: decide once the time for a second is up.
            Some(Press::Down(ALL_KEYS)) if quick_lock => self.pending_triple = Some(now),
            Some(Press::Down(mask)) => self.fire(mask, false),
            Some(Press::Repeat(mask)) => self.fire(mask, true),
            None => {}
        }
        if self
            .pending_triple
            .is_some_and(|t| now.saturating_duration_since(t) > AGAIN_WITHIN)
        {
            // A lone three-key press: its combo, if one is set (never the three keys' own actions).
            self.pending_triple = None;
            if let Some(Combo { action, .. }) = self.prefs().combo(ALL_KEYS).cloned() {
                self.perform(&action);
            }
        }
        before != (self.prefs().brightness, self.dirty, self.error.clone())
    }

    // -- quick lock --------------------------------------------------------------------------

    /// The lock state is gone with the pad (unplugged, or a new connection): start unlocked.
    fn forget_lock(&mut self) {
        self.locked = false;
        self.lock.reset();
        self.pending_triple = None;
        self.lock_led_snapshot = None;
    }

    /// Lock: the pad moves to a layer whose keys send nothing and whose lights are off. Only the
    /// gesture (or the panel) does anything until it is unlocked, which puts back exactly what
    /// was there: the normal mapping and lights, or Click Trading's keys and lights.
    fn set_locked(&mut self, on: bool) -> Result<(), String> {
        if on == self.locked {
            return Ok(());
        }
        if self.pad.is_none() {
            if !on {
                self.forget_lock();
            }
            return if on {
                Err("The pad is not connected.".into())
            } else {
                Ok(())
            };
        }
        if on {
            if self.layer_count() <= LOCK_LAYER {
                return Err("This pad has no spare layer for the lock.".into());
            }
            let follow = self.config.settings.lights_follow_layer;
            let pad = self.pad.as_mut().ok_or("The pad is not connected.")?;
            for slot in &mut self.keys {
                if slot.layers[LOCK_LAYER] != KeyAction::none() {
                    slot.layers[LOCK_LAYER] = KeyAction::none();
                    pad.write_key(slot).map_err(err)?;
                }
            }
            for slot in &mut self.leds {
                let off = dark(slot.layers[LOCK_LAYER]);
                if slot.layers[LOCK_LAYER] != off {
                    slot.layers[LOCK_LAYER] = off;
                    pad.write_led(slot).map_err(err)?;
                }
            }
            if !follow {
                // This pad shows layer-0 lights whatever the layer: darken them for now.
                self.lock_led_snapshot = Some(self.leds.clone());
                for slot in &mut self.leds {
                    let off = dark(slot.layers[0]);
                    if slot.layers[0] != off {
                        slot.layers[0] = off;
                        pad.write_led(slot).map_err(err)?;
                    }
                }
            }
            pad.set_layer(LOCK_LAYER as u8).map_err(err)?;
            self.locked = true;
            self.flash_until = None;
        } else {
            let layer = if self.claimed.is_some() && self.layer_count() > TRADING_LAYER {
                TRADING_LAYER as u8
            } else {
                self.base_layer()
            };
            let pad = self.pad.as_mut().ok_or("The pad is not connected.")?;
            if let Some(leds) = self.lock_led_snapshot.take() {
                for (orig, now) in leds.iter().zip(self.leds.iter()) {
                    if orig != now {
                        pad.write_led(orig).map_err(err)?;
                    }
                }
                self.leds = leds;
            }
            pad.set_layer(layer).map_err(err)?;
            self.locked = false;
            if self.claimed.is_some() {
                if let Some(f) = self.frame {
                    self.write_frame(f, false)?;
                }
            }
        }
        self.lock.reset();
        self.pending_triple = None;
        // Keys still held from the gesture must not fire afterwards.
        self.chords.reset(mask_of(&self.pressed));
        let _ = self.to_trading.send(ToTrading::Locked { locked: on });
        Ok(())
    }

    fn not_while_locked(&self) -> Result<(), String> {
        if self.locked {
            Err("The clicker is locked. Unlock it first: press all three keys together twice, or use Unlock here.".into())
        } else {
            Ok(())
        }
    }

    /// Clear a shown problem after a while, and pick up failures from launched programs.
    fn expire_error(&mut self) {
        if let Some(e) = hostactions::take_launch_error() {
            self.error = Some(e);
            self.publish();
        }
        match (&self.error, &self.error_shown) {
            (None, None) => {}
            (None, Some(_)) => self.error_shown = None,
            (Some(e), Some((shown, since))) if e == shown => {
                if since.elapsed() >= ERROR_FOR {
                    self.error = None;
                    self.error_shown = None;
                    self.publish();
                }
            }
            (Some(e), _) => self.error_shown = Some((e.clone(), Instant::now())),
        }
    }

    // -- periodic work ----------------------------------------------------------------------

    /// When typing becomes possible or impossible, keys move between Click Widget and the pad.
    fn follow_typing(&mut self) {
        if self.typing_checked.elapsed() < TYPING_CHECK {
            return;
        }
        self.typing_checked = Instant::now();
        let typing = hostactions::typing_available();
        if typing == self.typing {
            return;
        }
        self.typing = typing;
        // While Click Trading has the keys, its release brings the layer up to date.
        if self.pad.is_some() && self.claimed.is_none() {
            if let Err(e) = self.sync_mode() {
                self.error = Some(e);
            }
            self.publish();
        }
    }

    fn tick(&mut self) {
        self.expire_error();
        self.follow_typing();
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
                    if self.claimed.is_some() && !self.locked {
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
                let down = mask_of(&now);
                if self.locked || self.claimed.is_some() {
                    // Locked: only the gesture gets through. Trading: presses already went to
                    // Click Trading; the gesture is watched alongside.
                    let gesture = self.config.settings.quick_lock || self.locked;
                    if gesture && self.lock.step(down, Instant::now()) == Some(Gesture::Toggle) {
                        if let Err(e) = self.set_locked(!self.locked) {
                            self.error = Some(e);
                        }
                        self.publish();
                    }
                } else if self.widget_mode && self.widget_keys(down) {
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
                self.not_while_locked()?;
                let mut slot = self.slot_key(key)?;
                slot.layers[0] = action;
                self.pad()?.write_key(&slot).map_err(err)?;
                self.keys[key as usize] = slot;
                // A pad action replaces any PC action on this key.
                if self.prefs().pc_action(key as usize).is_some() {
                    self.prefs_mut().set_pc_action(key as usize, None);
                    self.save_config()?;
                }
                // Click Widget's layer follows: silent if this PC can do it, else the pad's own.
                self.sync_mode()?;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::SetLed { key, action } => {
                self.not_while_claimed()?;
                self.not_while_locked()?;
                let i = key as usize;
                self.prefs_mut().set_base_color(i, action.color);
                self.save_config()?;
                let mut shown = action;
                shown.color = action.color.scaled(self.prefs().brightness);
                self.put_led(i, shown)?;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::SetPcAction { key, action } => {
                self.not_while_claimed()?;
                if key as usize >= self.keys.len() {
                    return Err(format!("no key {key}"));
                }
                self.prefs_mut().set_pc_action(key as usize, action);
                self.save_config()?;
                self.sync_mode()?;
                Ok(Value::Null)
            }
            Cmd::SetCombo { keys, action } => {
                self.not_while_claimed()?;
                if keys.len() < 2 || keys.iter().any(|&k| k as usize >= self.keys.len().max(3)) {
                    return Err("A combo needs two or three different keys.".into());
                }
                self.prefs_mut().set_combo(keys, action);
                self.save_config()?;
                self.sync_mode()?;
                Ok(Value::Null)
            }
            Cmd::SetBrightness(pct) => {
                self.not_while_claimed()?;
                self.not_while_locked()?;
                self.prefs_mut().brightness = pct.min(100);
                self.save_config()?;
                self.apply_brightness()?;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::TryAction(a) => {
                self.perform(&a);
                match self.error.take() {
                    Some(e) => Err(e),
                    None => Ok(Value::Null),
                }
            }
            Cmd::Save => {
                self.not_while_claimed()?;
                self.not_while_locked()?;
                // Save with layer 0 active, so the pad never wakes up silent elsewhere.
                let back = self.base_layer();
                let pad = self.pad()?;
                if back != 0 {
                    pad.set_layer(0).map_err(err)?;
                }
                let saved = pad.save().map_err(err);
                if back != 0 {
                    pad.set_layer(back).map_err(err)?;
                }
                saved?;
                self.saved = Some((self.keys.clone(), self.leds.clone(), self.prefs()));
                self.dirty = false;
                Ok(json!("saved"))
            }
            Cmd::Revert => {
                self.not_while_claimed()?;
                self.not_while_locked()?;
                let (keys, leds, prefs) = self.saved.clone().ok_or("nothing to revert to")?;
                let pad = self.pad()?;
                for k in &keys {
                    pad.write_key(k).map_err(err)?;
                }
                for l in &leds {
                    pad.write_led(l).map_err(err)?;
                }
                self.keys = keys;
                self.leds = leds;
                *self.prefs_mut() = prefs;
                self.save_config()?;
                self.widget_mode = false;
                self.pad()?.set_layer(0).map_err(err)?;
                self.sync_mode()?;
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
                self.not_while_locked()?;
                let b: Backup = serde_json::from_str(&std::fs::read_to_string(&path).map_err(err)?)
                    .map_err(err)?;
                let pad = self.pad()?;
                if !b.matches(&pad.info, &pad.found.serial) {
                    return Err("That backup is from a different pad.".into());
                }
                b.restore(pad).map_err(err)?;
                pad.set_layer(0).map_err(err)?;
                self.reload()?;
                // The restored colours are the chosen colours, at full brightness.
                let colors: Vec<Rgb> = self.leds.iter().map(|l| l.layers[0].color).collect();
                let prefs = self.prefs_mut();
                prefs.brightness = 100;
                for (i, c) in colors.into_iter().enumerate() {
                    prefs.set_base_color(i, c);
                }
                self.save_config()?;
                self.widget_mode = false;
                self.sync_mode()?;
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::SaveProfile { name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err("Give the profile a name.".into());
                }
                let prefs = self.prefs();
                let p = Profile {
                    name,
                    keys: self.keys.iter().map(|k| k.layers[0]).collect(),
                    leds: (0..self.leds.len())
                        .map(|i| {
                            let mut a = self.leds[i].layers[0];
                            a.color = self.base_color(i);
                            a
                        })
                        .collect(),
                    pc_actions: prefs.pc_actions.clone(),
                    combos: prefs.combos.clone(),
                    brightness: Some(prefs.brightness),
                };
                self.config.upsert_profile(p);
                self.save_config()?;
                Ok(Value::Null)
            }
            Cmd::ApplyProfile { name } => {
                self.not_while_claimed()?;
                self.not_while_locked()?;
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
                {
                    let prefs = self.prefs_mut();
                    prefs.pc_actions = p.pc_actions.clone();
                    prefs.combos = p.combos.clone();
                    if let Some(b) = p.brightness {
                        prefs.brightness = b;
                    }
                    for (i, a) in p.leds.iter().enumerate() {
                        prefs.set_base_color(i, a.color);
                    }
                }
                self.save_config()?;
                self.sync_mode()?;
                let pct = self.prefs().brightness;
                for (i, a) in p.leds.iter().enumerate().take(self.leds.len()) {
                    let mut shown = *a;
                    shown.color = a.color.scaled(pct);
                    self.put_led(i, shown)?;
                }
                self.dirty = true;
                Ok(Value::Null)
            }
            Cmd::DeleteProfile { name } => {
                self.config.profiles.retain(|p| p.name != name);
                self.save_config()?;
                Ok(Value::Null)
            }
            Cmd::UpdateSettings(s) => {
                let mut s = s;
                s.trading_brightness = s.trading_brightness.clamp(5, 100);
                let lock_off = self.config.settings.quick_lock && !s.quick_lock;
                self.config.settings = s;
                self.save_config()?;
                if lock_off {
                    // Turning quick lock off must not leave the pad locked with no gesture.
                    self.set_locked(false)?;
                }
                // Quick lock decides whether Click Widget handles the keys.
                if self.claimed.is_none() {
                    self.sync_mode()?;
                }
                Ok(Value::Null)
            }
            Cmd::SetLocked(on) => {
                self.set_locked(on)?;
                Ok(Value::Null)
            }
            Cmd::Shutdown => {
                self.shutdown();
                Ok(Value::Null)
            }
            Cmd::TradingConnected(on) => {
                self.trading_connected = on;
                if on && self.locked {
                    // A Click Trading that connects now learns that the clicker is locked.
                    let _ = self.to_trading.send(ToTrading::Locked { locked: true });
                }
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
        let layers = self.layer_count();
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
            if !self.locked {
                pad.set_layer(TRADING_LAYER as u8).map_err(err)?;
            }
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
        // While locked (with lights that ignore the layer) the real lights are in the lock snapshot.
        self.led_snapshot = Some(
            self.lock_led_snapshot
                .clone()
                .unwrap_or_else(|| self.leds.clone()),
        );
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
        let back = self.base_layer();
        let locked = self.locked;
        if let Some(pad) = self.pad.as_mut() {
            if !locked {
                let _ = pad.set_layer(back);
            }
            if let Some(keys) = self.key_snapshot.take() {
                for k in &keys {
                    let _ = pad.write_key(k);
                }
                self.keys = keys;
            }
            if let Some(leds) = self.led_snapshot.take() {
                if locked && self.lock_led_snapshot.is_some() {
                    // Still dark while locked: these lights come back on unlock.
                    self.lock_led_snapshot = Some(leds);
                } else {
                    for (orig, now) in leds.iter().zip(self.leds.iter()) {
                        if orig != now {
                            let _ = pad.write_led(orig);
                        }
                    }
                    self.leds = leds;
                }
            }
        }
        // A key still held from trading must not fire as a widget action.
        self.chords.reset(mask_of(&self.pressed));
        // Settings may have changed while trading had the keys.
        if let Err(e) = self.sync_mode() {
            self.error = Some(e);
        }
        let _ = self.to_trading.send(ToTrading::Released {
            reason: reason.into(),
        });
    }

    /// Map a frame to LED-slot effects and write the slots that changed.
    fn write_frame(&mut self, frame: LightFrame, allow_flash: bool) -> Result<(), String> {
        if self.locked {
            // Dark while locked; the latest frame is written on unlock.
            return Ok(());
        }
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
        let prefs = self.prefs();
        let state = WidgetState {
            connected: self.pad.is_some(),
            device: self.pad.as_ref().map(|p| DeviceView {
                name: p.found.product.clone(),
                serial_tail: serial_id(&p.found.serial),
                model_code: p.info.model_code,
                firmware: p.info.firmware,
                layers: self.layer_count(),
            }),
            keys: self
                .keys
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    let pc = prefs.pc_action(i).cloned();
                    KeyView {
                        index: k.index,
                        action: k.layers[0],
                        describe: k.layers[0].describe(),
                        pc_describe: pc.as_ref().map(hostactions::describe),
                        pc_action: pc,
                        widget_can_do: hostactions::widget_can_do(&k.layers[0]),
                    }
                })
                .collect(),
            leds: self
                .leds
                .iter()
                .enumerate()
                .map(|(i, l)| {
                    let mut chosen = l.layers[0];
                    chosen.color = self.base_color(i);
                    LedView {
                        index: l.index,
                        action: chosen,
                        shown: l.layers[0].color,
                    }
                })
                .collect(),
            combos: prefs
                .combos
                .iter()
                .map(|c| ComboView {
                    keys: c.keys.clone(),
                    describe: hostactions::describe(&c.action),
                    action: c.action.clone(),
                })
                .collect(),
            brightness: prefs.brightness,
            widget_mode: self.widget_mode,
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
            error: self.error.clone().or_else(|| self.connect_error.clone()),
            plug_seq: self.plug_seq,
            locked: self.locked,
        };
        (self.emit)(&state);
    }
}
