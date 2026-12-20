//! `clicker` — probe, back up and restore a SayoDevice pad.
//!
//! Read-only commands: `list`, `info`, `backup`, `watch`.
//! RAM-only commands (undone by unplugging the pad): `led`, `layer`, `map`, `restore`.
//! Only `--save` writes flash, and only where stated.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use clicker::backup::Backup;
use clicker::device::{find, hidapi::HidApi, Clicker};
use clicker::keycodes::parse_chord;
use clicker::model::{KeyAction, Rgb};
use clicker::v2::BroadcastItem;

#[derive(Parser)]
#[command(
    name = "clicker",
    about = "Probe, back up and restore a SayoDevice pad"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List connected pads (does not open them).
    List,
    /// Read and print everything the pad reports. Read-only.
    Info {
        /// Also print raw hex for every slot.
        #[arg(long)]
        raw: bool,
    },
    /// Save the pad's full configuration to a JSON file. Read-only.
    Backup {
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// Write a backup back into the pad's RAM (dry run unless --apply).
    Restore {
        file: PathBuf,
        /// Actually write (otherwise only show what would change).
        #[arg(long)]
        apply: bool,
        /// After writing and verifying, persist to flash.
        #[arg(long, requires = "apply")]
        save: bool,
        /// Restore onto a pad whose serial differs from the backup's.
        #[arg(long)]
        force: bool,
    },
    /// Set live LED colours (RAM only), e.g. `led ff0000 00ff00 0000ff`.
    Led {
        colors: Vec<String>,
        /// Read the live colours back afterwards.
        #[arg(long)]
        read: bool,
    },
    /// Print key presses and other broadcasts the pad sends.
    Watch {
        #[arg(long, default_value_t = 20)]
        secs: u64,
    },
    /// Switch the active key layer (RAM only).
    Layer { layer: u8 },
    /// Write static colours into one layer's LED slots (RAM only), e.g. `lights --layer 4 ff0000 00ff00 0000ff`.
    Lights {
        colors: Vec<String>,
        #[arg(long, default_value_t = 0)]
        layer: usize,
    },
    /// Single-process consistency test on layer-4 LEDs: write, read back, wait, read again,
    /// then restore the original bytes.
    Selftest,
    /// Read the physical key-state bitmap (CMD 0x1E), optionally polling for a while.
    Keystate {
        #[arg(long, default_value_t = 0)]
        secs: u64,
    },
    /// Time LED-slot writes by writing each slot's current bytes back unchanged (no visible change).
    Bench {
        #[arg(long, default_value_t = 20)]
        rounds: u32,
    },
    /// Map one key on one layer, e.g. `map 0 "Ctrl+C"` or `map 2 F15 --layer 1` (RAM unless --save).
    Map {
        key: u8,
        chord: String,
        #[arg(long, default_value_t = 0)]
        layer: usize,
        #[arg(long)]
        save: bool,
    },
}

fn open() -> Result<(HidApi, Clicker)> {
    let api = HidApi::new().context("initialising HID")?;
    let c = Clicker::open(&api).context("opening the pad")?;
    Ok((api, c))
}

fn now() -> String {
    chrono::Local::now().to_rfc3339()
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::List => {
            let api = HidApi::new()?;
            let pads = find(&api);
            if pads.is_empty() {
                println!("No SayoDevice pad with the API v2 channel found.");
            }
            for p in pads {
                println!(
                    "{}  serial {}  {}",
                    p.product,
                    p.serial,
                    p.path.to_string_lossy()
                );
            }
        }

        Cmd::Info { raw } => {
            let (_api, mut c) = open()?;
            let i = c.info.clone();
            println!("product      {}", c.found.product);
            println!("serial       {}", c.found.serial);
            println!(
                "name         {}",
                c.name(0).unwrap_or_else(|e| format!("({e})"))
            );
            println!(
                "model_code   {}{}",
                i.model_code,
                if i.model_code == clicker::MODEL_CODE_1X3 {
                    "  (1X3_RGB_V2)"
                } else {
                    ""
                }
            );
            println!("firmware     {} (0x{:04X})", i.firmware, i.firmware);
            println!("active layer {}", i.key_fn);
            println!(
                "commands     {}",
                i.api_list
                    .iter()
                    .map(|c| format!("{c:02X}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
            println!(
                "live lights  {}",
                if c.live_lights_supported() {
                    "yes (0x27)"
                } else {
                    "no"
                }
            );
            match c.system_info() {
                Ok(s) => println!(
                    "system       VID {:04X} PID {:04X}  uptime {}s  profiles {}",
                    s.vid,
                    s.pid,
                    s.uptime_s,
                    s.profiles()
                        .map(|(cur, n)| format!("{cur} of {n}"))
                        .unwrap_or_else(|| "not supported".into())
                ),
                Err(e) => println!("system       ({e})"),
            }

            let keys = c.keys()?;
            println!(
                "\nkeys ({}; {} layers each)",
                keys.len(),
                keys.first().map_or(0, |k| k.layers.len())
            );
            for k in &keys {
                let present = if k.is_present() {
                    ""
                } else {
                    "  [not present]"
                };
                println!(
                    "  K{}  at ({},{}) {}x{}{}",
                    k.index, k.header.x, k.header.y, k.header.width, k.header.height, present
                );
                for (n, l) in k.layers.iter().enumerate() {
                    println!("      layer {n}: {}", l.describe());
                }
                if raw {
                    println!("      raw {}", hex(&k.to_bytes()));
                }
            }

            let leds = c.leds()?;
            println!("\nLEDs ({})", leds.len());
            for l in &leds {
                println!(
                    "  L{}  class {}  at ({},{})",
                    l.index, l.header.class, l.header.x, l.header.y
                );
                for (n, a) in l.layers.iter().enumerate() {
                    println!("      layer {n}: {}", a.describe());
                }
                if raw {
                    println!("      raw {}", hex(&l.to_bytes()));
                }
            }

            match c.color_tables() {
                Ok(t) => println!("\ncolour tables {}", t.len()),
                Err(e) => println!("\ncolour tables ({e})"),
            }
            match c.led_effect() {
                Ok(e) => println!("global effect {}", hex(&e)),
                Err(e) => println!("global effect ({e})"),
            }
            if c.live_lights_supported() {
                match c.read_live_lights(0) {
                    Ok(v) => println!(
                        "live colours  {}",
                        v.iter()
                            .map(|(rgb, a)| format!("{}/{a:02x}", rgb.hex()))
                            .collect::<Vec<_>>()
                            .join(" ")
                    ),
                    Err(e) => println!("live colours  ({e})"),
                }
            }
        }

        Cmd::Backup { out } => {
            let (_api, mut c) = open()?;
            let b = Backup::capture(&mut c, now())?;
            let path = out.unwrap_or_else(|| {
                PathBuf::from(format!(
                    "{}-{}.clicker-backup.json",
                    c.found
                        .serial
                        .chars()
                        .rev()
                        .take(6)
                        .collect::<String>()
                        .chars()
                        .rev()
                        .collect::<String>(),
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                ))
            });
            std::fs::write(&path, serde_json::to_string_pretty(&b)?)?;
            println!(
                "Backed up {} keys, {} LEDs, {} colour tables{} to {}",
                b.keys.len(),
                b.leds.len(),
                b.color_tables.len(),
                if b.led_effect.is_some() {
                    ", global effect"
                } else {
                    ""
                },
                path.display()
            );
        }

        Cmd::Restore {
            file,
            apply,
            save,
            force,
        } => {
            let b: Backup = serde_json::from_str(&std::fs::read_to_string(&file)?)
                .with_context(|| format!("reading {}", file.display()))?;
            if b.format != clicker::backup::FORMAT {
                bail!("{} is not a clicker backup", file.display());
            }
            let (_api, mut c) = open()?;
            if !b.matches(&c.info, &c.found.serial) && !force {
                bail!(
                    "backup is from model {} serial {}, connected pad is model {} serial {} (use --force)",
                    b.info.model_code,
                    b.serial,
                    c.info.model_code,
                    c.found.serial
                );
            }
            let now = Backup::capture(&mut c, String::new())?;
            let mut changes = 0;
            for (want, have) in b.keys.iter().zip(&now.keys) {
                if want.to_bytes() != have.to_bytes() {
                    changes += 1;
                    println!("key K{}:", want.index);
                    for (n, (w, h)) in want.layers.iter().zip(&have.layers).enumerate() {
                        if w != h {
                            println!("    layer {n}: {}  ->  {}", h.describe(), w.describe());
                        }
                    }
                }
            }
            for (want, have) in b.leds.iter().zip(&now.leds) {
                if want.to_bytes() != have.to_bytes() {
                    changes += 1;
                    println!("LED L{} differs", want.index);
                }
            }
            if b.color_tables != now.color_tables {
                changes += 1;
                println!("colour tables differ");
            }
            if b.led_effect != now.led_effect {
                changes += 1;
                println!("global effect differs");
            }
            if changes == 0 {
                println!("Pad already matches the backup.");
            }
            if !apply {
                println!("Dry run: nothing written. Add --apply to write into RAM.");
                return Ok(());
            }
            let n = b.restore(&mut c)?;
            println!("Wrote and verified {n} items in RAM.");
            if save {
                c.save()?;
                println!("Saved to flash.");
            } else {
                println!("Not saved: unplugging the pad reverts to its flash configuration.");
            }
        }

        Cmd::Led { colors, read } => {
            let rgb: Vec<Rgb> = colors
                .iter()
                .map(|s| Rgb::parse_hex(s).with_context(|| format!("bad colour {s}")))
                .collect::<Result<_>>()?;
            if rgb.is_empty() {
                bail!("give at least one colour, e.g. ff0000");
            }
            let (_api, mut c) = open()?;
            c.live_lights(0, &rgb)?;
            println!("Set {} live colour(s).", rgb.len());
            if read {
                std::thread::sleep(Duration::from_millis(50));
                for (i, (c, a)) in c.read_live_lights(0)?.iter().enumerate() {
                    println!("  LED {i}: {} alpha {a:02x}", c.hex());
                }
            }
        }

        Cmd::Watch { secs } => {
            let (_api, mut c) = open()?;
            // The firmware starts broadcasting after it has received a request; `open` sent one.
            println!("Watching for {secs}s. Press the pad's keys.");
            let end = Instant::now() + Duration::from_secs(secs);
            let mut seen = 0;
            while Instant::now() < end {
                for item in c.poll_broadcasts(Duration::from_millis(200))? {
                    seen += 1;
                    match item {
                        BroadcastItem::KeyPress(k) => println!("  key {k} down"),
                        BroadcastItem::KeyRelease(k) => println!("  key {k} up"),
                        BroadcastItem::LayerChanged(l) => println!("  layer -> {l}"),
                        BroadcastItem::ProfileChanged(p) => println!("  profile -> {p}"),
                        BroadcastItem::Other { kind, data } => {
                            println!("  type 0x{kind:02X} {}", hex(&data))
                        }
                    }
                }
            }
            println!("{seen} broadcast item(s).");
        }

        Cmd::Layer { layer } => {
            let (_api, mut c) = open()?;
            c.set_layer(layer)?;
            println!("Active layer is now {} (RAM only).", c.info.key_fn);
        }

        Cmd::Lights { colors, layer } => {
            let rgb: Vec<Rgb> = colors
                .iter()
                .map(|s| Rgb::parse_hex(s).with_context(|| format!("bad colour {s}")))
                .collect::<Result<_>>()?;
            let (_api, mut c) = open()?;
            let mut leds = c.leds()?;
            for (slot, color) in leds.iter_mut().zip(rgb.iter().cycle()) {
                let Some(a) = slot.layers.get_mut(layer) else {
                    bail!("LED {} has {} layers", slot.index, slot.layers.len());
                };
                a.set(clicker::model::LedEffect::Static, 0);
                a.mode &= !0x30; // colour source: the static colour
                a.event = 0;
                a.color = *color;
                let desc = a.describe();
                c.write_led(slot)?;
                println!("L{} layer {layer}: {desc} (verified)", slot.index);
            }
        }

        Cmd::Selftest => {
            let (_api, mut c) = open()?;
            let l4 = |c: &mut Clicker| -> Result<String> {
                Ok(c.leds()?
                    .iter()
                    .map(|l| l.layers[4].color.hex())
                    .collect::<Vec<_>>()
                    .join(" "))
            };
            let original = c.leds()?;
            println!("start            {}", l4(&mut c)?);
            for (round, color) in [
                Rgb::new(0, 255, 0),
                Rgb::new(0, 0, 255),
                Rgb::new(255, 0, 255),
            ]
            .into_iter()
            .enumerate()
            {
                let mut leds = c.leds()?;
                for l in &mut leds {
                    l.layers[4].color = color;
                    c.write_led(l)?;
                }
                println!("round {round} written  {}", l4(&mut c)?);
                std::thread::sleep(Duration::from_millis(700));
                println!("round {round} +700ms   {}", l4(&mut c)?);
            }
            for l in &original {
                c.write_led(l)?;
            }
            println!("restored         {}", l4(&mut c)?);
        }

        Cmd::Keystate { secs } => {
            let (_api, mut c) = open()?;
            let first = c.key_state()?;
            println!("bitmap {} (bit set = released)", hex(&first));
            if secs > 0 {
                println!("Polling for {secs}s. Press the pad's keys.");
                let end = Instant::now() + Duration::from_secs(secs);
                let mut last = first;
                let mut polls = 0u32;
                let t0 = Instant::now();
                while Instant::now() < end {
                    let s = c.key_state()?;
                    polls += 1;
                    if s != last {
                        println!("  {:>7.3}s  {}", t0.elapsed().as_secs_f64(), hex(&s));
                        last = s;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                println!(
                    "{polls} polls, {:.2} ms per poll incl. 5 ms sleep",
                    t0.elapsed().as_secs_f64() * 1000.0 / polls as f64
                );
            }
        }

        Cmd::Bench { rounds } => {
            let (_api, mut c) = open()?;
            let leds = c.leds()?;
            let t0 = Instant::now();
            for _ in 0..rounds {
                for l in &leds {
                    c.write_led(l)?;
                }
            }
            let per = t0.elapsed().as_secs_f64() * 1000.0 / (rounds as f64 * leds.len() as f64);
            println!(
                "{} verified LED-slot writes, {per:.2} ms each (write + read-back)",
                rounds as usize * leds.len()
            );
        }

        Cmd::Map {
            key,
            chord,
            layer,
            save,
        } => {
            let (m, keys) =
                parse_chord(&chord).with_context(|| format!("cannot parse {chord:?}"))?;
            let (_api, mut c) = open()?;
            let mut slots = c.keys()?;
            let slot = slots
                .iter_mut()
                .find(|s| s.index == key)
                .with_context(|| format!("no key {key}"))?;
            let Some(l) = slot.layers.get_mut(layer) else {
                bail!("key {key} has {} layers", slot.layers.len());
            };
            let before = l.describe();
            *l = KeyAction::keyboard(m, &keys);
            let after = l.describe();
            c.write_key(slot)?;
            println!("K{key} layer {layer}: {before} -> {after} (verified)");
            if save {
                c.save()?;
                println!("Saved to flash.");
            }
        }
    }
    Ok(())
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}
