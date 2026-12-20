# The clicker: SayoDevice 1x3P

Facts below were read from the real pad on Windows on 2026-12-19 with `clicker info` / `backup` /
`keystate` / `watch` / `layer` / `bench`, unless marked otherwise. Nothing was ever saved to flash.

## Identity

| Field | Value |
| --- | --- |
| USB product / maker | `SayoDevice 1x3P` / `SayoDevice` |
| VID / PID | `0x8089` / `0x000C` (PID shared by 12 SayoDevice models) |
| `model_code` | 7 (`1X3_RGB_V2` in the vendor firmware index) |
| Firmware | 2202 (= bcdDevice `0x089A`); vendor's latest for this model is 2214 |
| Keys / LEDs | 3 keys, 3 LEDs (one under each key), 5 layers each |
| Colour tables | 6 |
| Profiles | not supported (`cfg_select` = 0) |
| Screen | none |

## USB interfaces

| Collection | Usage page / usage | Reports | Use |
| --- | --- | --- | --- |
| MI_00 | `0x0001` / `0x0006` keyboard | in 9, out 2 | boot keyboard (owned by the OS) |
| MI_01 COL01 | `0xFF00` / `0x01` | 64 / 64 | legacy vendor protocol v1 (unused) |
| **MI_01 COL02** | **`0xFF11` / `0x02`** | **64 / 64** | **vendor API v2: this software** |
| MI_01 COL03 | keyboard (N-key) | in 30 | owned by the OS |
| MI_01 COL04 | mouse | in 5 | owned by the OS |
| MI_01 COL05 | consumer control | in 3 | media keys |

Windows opens keyboard and mouse collections exclusively, so applications cannot read the pad's
key reports directly. The vendor collection is shared and openable, and Windows presents it as a
device of its own.

### Linux and macOS

- **The vendor collection shares USB interface 1.** On Linux (hidraw) and macOS the system does not
  split MI_01 into separate devices: opening the vendor collection opens the whole interface, which
  also carries the N-key keyboard, mouse and consumer-control collections. Their reports arrive on
  the same handle and are recognised and skipped (`crates/clicker/src/device.rs`).
- **Linux needs a udev rule.** hidraw nodes belong to root by default. The Click Widget `.deb` and
  `.rpm` install `/usr/lib/udev/rules.d/70-click-widget.rules`, which matches only `8089:000c` and
  gives the pad's hidraw nodes mode 0660 and the `uaccess` tag, so the user signed in at the
  computer can open them. AppImage users install the same rule by hand (see the
  [user guide](user-guide.md#linux)). Replug the pad after installing it.
- **macOS asks for Input Monitoring.** Because the interface carries keyboard collections, macOS
  treats opening it like reading a keyboard and asks the user to allow Click Widget under
  **System Settings → Privacy & Security → Input Monitoring**.
- The macOS and Linux builds are previews: the driver is built and unit-tested there, but the
  measurements on this page come from Windows.

## Protocol (API v2)

Implemented in `crates/clicker/src/v2.rs` from the vendor's published spreadsheet
(<https://github.com/svr2kos2/sayo_rs/blob/master/sayodevice_protocol.xlsx>; first-party author,
no licence, so used as a reference only).

```text
report  [0] 0x21   [1] echo   [2..3] checksum u16 LE   [4..] entities, zero padded to 64 bytes
entity  [0..1] len | status<<10   [2] cmd   [3] index   [4..] data (padded to 4 bytes)
checksum = 16-bit sum of the whole report as little-endian words, checksum field taken as 0
empty data = read, non-empty data = write; config writes go to RAM, CMD 0x0D saves to flash
```

Commands this firmware implements (`api_list`): `01 02 03 0D 0E 10 11 12 16 17 18 19 1A 1E 1F`.

| Command | What | Used for |
| --- | --- | --- |
| `0x00` | device info; `key_fn` (active layer) is writable | layer switching (write the whole struct with `key_fn` changed; a 12-byte write is refused "length too short") |
| `0x01` | name / serial | display |
| `0x02` | system info | read only (writes can change VID/PID: blocked) |
| `0x0D` | save RAM to flash (magic `0x7296`) | Click Widget's **Save to pad** only |
| `0x10` | key slot: 16-byte header + 8 bytes per layer | key mapping |
| `0x11` | LED slot: 16-byte header + 8 bytes per layer | lights, including live trading lights |
| `0x12` | colour tables | backup / restore |
| `0x1E` | physical key bitmap (bit set = released; `07` at rest) | key input in trading mode |

**Not implemented on this firmware:** `0x26` global lighting effect and `0x27` host-driven live
lighting. Live lights are therefore RAM writes of LED slots (`0x11`), which never touch flash.

**Blocked by the codec** (cannot be encoded at all): writes to `0x02`/`0x03`, and any use of
`0x04`-`0x08`, `0x0E` (reboot / factory reset / bootloader), `0x1A` scripts, `0x1F` HID injection,
`0x55`, `0x96`, and requests for `0xFF`. See `v2::tests::dangerous_commands_cannot_be_encoded`.

## Factory configuration

As shipped. Back up your own pad with `clicker backup` before you change anything.

| Key (left to right) | Layer 0 | Layer 1 | Layers 2-4 |
| --- | --- | --- | --- |
| K0 | Ctrl+X | 1 | nothing |
| K1 | Ctrl+C | 2 | nothing |
| K2 | Ctrl+V | 3 | nothing |

LEDs, layer 0: static `#404040`, lit while the key is held. Layers 1-4: off.

## Measured behaviour

- **Layer switching works from the host and is RAM-only**: `clicker layer 4` then `clicker layer 0`,
  each verified by reading `key_fn` back.
- **LED-slot write + read-back: about 4 ms.** Three live LED updates fit well inside one frame.
- **Broadcasts arrive**: the pad sends uptime (type `0xC0`) and CPU load (type `0x04`) once a second
  after it has received any request. It sends no broadcast for host-initiated layer changes.
- **HID enumeration takes about 2 s on the Windows test machine**, so long-lived processes open the
  pad once.
- Replies are matched by a **per-session echo byte** (`0x80`-`0xFE`) and the handle is drained on
  open, so a reply meant for another program or an earlier session is never taken as ours.
- Write and read back is consistent within a process and across processes.

## Still to confirm by hand (needs someone at the pad)

1. **Key press broadcasts.** Run `clicker watch` and press each key: expect `key N down/up`.
   Either way, trading mode also polls `0x1E` at 125 Hz, which does not depend on broadcasts.
2. **LEDs follow the active layer.** Run `clicker lights --layer 4 00ff00 ffffff ff0000`, then
   `clicker layer 4`: the pad should show green / white / red; `clicker layer 0` returns to normal.
   If the colours do not appear, set `lights_follow_layer = false` in the widget settings and the
   widget will drive layer-0 LED slots instead (restoring them on release).

## Layers as the apps use them

| Layer (0-based) | Used for |
| --- | --- |
| 0 | Your mapping: what the pad does by itself, on any computer |
| 1 | Untouched (factory: digits 1/2/3) |
| 2 | Quick lock: keys silent, lights off |
| 3 | Click Widget's layer (quick lock, PC actions, combos): keys Click Widget performs are silent, keys only the pad can do keep their action; lights mirrored from layer 0 |
| 4 | Click Trading: keys silent, live trading lights |

Brightness is applied by scaling each key's colour (the firmware's global brightness command
`0x26` is not implemented on firmware 2202); the pad's own control actions (brightness up/down,
lights on/off, mode `0x3F`) can still be put on a key.

## How the apps use the pad

- **Normal mode** (Click Trading not connected): layer 0 holds the user's mapping, edited in Click
  Widget. **Save to pad** is the only flash write, and is explicit.
- **Trading mode** (Click Trading connected and has claimed the keys): the widget switches to
  **layer 4**, whose keys are mapped to *nothing*, so presses type nothing into any application.
  Presses are read from the vendor channel (`0x1E` polling plus key broadcasts) and forwarded to
  Click Trading over the local channel (the named pipe on Windows, a per-user Unix socket on macOS
  and Linux). Lights are written into layer-4 LED slots in RAM.
- **Release**, any of: Click Trading says so, its connection drops (closed or crashed), the
  widget starts, or the pad is replugged. The widget switches back to layer 0 straight away.
  Replug also clears every RAM change by itself.

## Note on testing from automation

Some antivirus products run a newly built executable twice: a hidden, sandboxed first run that
reaches the device but whose output and file writes are discarded, then the real one. This was
observed while building the apps, so device commands are written to be idempotent; a `bump`-style
counter test shows the effect if it recurs.
