---
title: "2.x Virpil LEDs: the first device plugin (P3)"
tags: [docs, plans, specs]
status: draft
updated: 2026-12-31
---

# 2.x Virpil LEDs: the first device plugin (P3)

The Virpil driver as a built-in device plugin: it finds Virpil devices, says which LEDs each
one has, and turns the wanted LED state into HID feature reports. Phase P3 of
[the 2.x framework](v2-plugin-framework.md) (sections 5 and 9). Draft; V1 to V11 are built
and send nothing until the owner measures the byte layout in (see "Built so far" under
Tasks); the research list in "Before building" still comes first.

## Scope and non-goals

In scope

- One built-in plugin, `tools.starorg.virpil`, in its own crate under `crates/`.
- Detection of Virpil devices, the identity read, and the step from identity to a model family.
- Our own device table: model, LED count, address to position label, measured or untested.
- Building LED frames from the registry's wanted state, and the reset that gives LEDs back.
- What the user sees when a device is first connected, on Linux and on Windows.
- The rest of research task R1 as a checklist with pass criteria.

Not in scope (owned elsewhere, linked and not restated)

- The device registry, the HID transport, the write cap, the binding engine, blink and priority
  timers, colour mapping to the nearest shown colour, and the Devices screen:
  [v2-devices-and-bindings.md](v2-devices-and-bindings.md).
- Manifest parsing, the broker, plugin states, the Plugins list:
  [v2-plugin-host.md](v2-plugin-host.md).
- Signals and what a binding can read: [v2-signals.md](v2-signals.md).
- The threat cases (hostile descriptors, a plugin reaching the flash report):
  [v2-threat-model.md](v2-threat-model.md).

Non-goals

- Button and axis input. Decided: LEDs only in the first cut (umbrella section 5). The input
  mirror on the same interface is not read in P3.
- Anything VPC Software does: axes, calibration, firmware, button logic, stored LED profiles.
  The driver never writes the device's stored profile.
- The flash report. Never sent, by anything.
- Byte layouts in this repository's docs. The protocol notes stay with the owner, outside the
  repo: `~/git/virpil/docs/hardware/vpc-protocol.md` (and `vpc-devices.md`, `safety.md` beside
  it). This spec names commands by what they do. Whether the code may carry the layouts is the
  provenance question under Open.

## Design

### What this spec assumes from its siblings

The driver is written against the seam of
[v2-devices-and-bindings.md](v2-devices-and-bindings.md) (its sections 4 and 5). If that spec
changes a shape, the driver follows it.

| Needed | Shape | Owner |
|---|---|---|
| A way to match and open a device | The registry enumerates HID devices, keeps the interfaces inside the driver's `matches()` and its `hid` grant, opens them itself and hands the driver a `DeviceIo` | devices spec |
| A port that carries feature reports only | `DeviceIo`: set and get a feature report, nothing else. Every call passes the refused list (the flash report, for everyone), the grant, the size check and the rate cap | devices spec |
| Wanted state | `OutputFrame`: one `OutputState` per declared output, always all of them: `Release` (left to the firmware), `Off`, or `Colour` already mapped to a colour the output can show | devices spec |
| Calls on the driver | `describe` after open; `render(frame)` when the frame differs from the last one sent; `release()` on stop, failure, unbind, app quit and game exit; all on the device's worker thread | devices spec |
| Write cap | Per device: 20 a second, burst 5. A `release` waits for a token and is never dropped (assumption, devices Open 10) | devices spec |
| Small plugin storage | A key-value store within the manifest's `storage` size (H16, [v2-plugin-host.md](v2-plugin-host.md) Open 15) | host spec |

```rust
// The seam, copied from the devices spec for reading; that spec owns it.
pub trait DeviceDriver: Send {
    fn matches(&self) -> &[HidMatch];
    fn describe(&mut self, io: &mut dyn DeviceIo) -> Result<Descriptor, DriverError>;
    fn render(&mut self, io: &mut dyn DeviceIo, frame: &OutputFrame) -> Result<(), DriverError>;
    fn release(&mut self, io: &mut dyn DeviceIo) -> Result<(), DriverError>;  // give every LED back
}
```

The traits live in `starorg-devices`, next to the HID transport, so the driver crate links
that crate. Its tests use a fake `DeviceIo` and open no device. Whether the transport goes
behind a cargo feature, so the driver's tests do not build the HID library, is devices
Open 13.

### Crate and build

- Crate `crates/starorg-plugin-virpil` (the umbrella's table says `plugins/virpil`; its own
  section 8 moves plugin crates under `crates/` because the walker in
  `crates/starorg-cli/tests/no_http.rs:26` reads only that folder).
- It takes the workspace lints (`Cargo.toml:56`, `unsafe_code = "forbid"`). It has no network
  code and no async runtime.
- Only `app/src-tauri` depends on it, behind an app cargo feature `virpil`, in the pattern of
  `lan` (`app/src-tauri/Cargo.toml:105`). Without the feature the plugin's state is
  `unavailable`.
- Same PR as the crate: its name in the CI `cli-deps` pattern (`.github/workflows/ci.yml:113`),
  in `FORBIDDEN` (`crates/starorg-cli/tests/no_http.rs:11`), and its `Cargo.lock` entry in
  `release-please-config.json`.

| File | Holds |
|---|---|
| `src/lib.rs` | the plugin: `plugin.toml` embedded, `DeviceDriver` |
| `src/proto.rs` | the only place that builds a report: command allowlist, builders, reply parsing |
| `src/table.rs` | loads and checks the device table |
| `src/session.rs` | one open device: identity, frame building, reset rules, last frame sent |
| `data/devices.toml` | the device table (our data) |
| `plugin.toml` | the manifest, compiled in with `include_str!` (the host spec's file name) |
| `tests/fixtures/` | report bytes made by us |

### Manifest

```toml
[plugin]
id = "tools.starorg.virpil"
name = "Virpil LEDs"
version = "0.1.0"
api = "1"
kind = ["device"]
experimental = true

[depends]
requires = ["tools.starorg.telemetry"]   # assumption, see Open 3
holds = false                           # the binding engine holds the stream, not the driver

[capabilities]
signals = []                            # a device plugin gets output values, not signals
hid = [{ vendor = 0x3344, usage_page = 0xFF00, feature_reports = [0x02] }]
actions = false                         # no inputs in P3
net = []
storage = "64KiB"                       # the "written to" marker and local LED labels
```

The umbrella's manifest example (section 4.1) lists `control.*`, `alert.*` and `game.*` for
this plugin; its section 7 says device plugins get no signals. This spec follows section 7
(Open 4).

### Detection

1. The registry lists HID devices. The driver matches on vendor `0x3344` **and** the vendor
   interface: USB interface 1 and usage page `0xFF00`. Where the OS reports both, both must
   hold; where it reports one, that one. A device is never matched by `hidraw` number or by
   path order.
2. The joystick interface of the same device is never opened.
3. A device whose USB ids were changed away from the vendor id is not found. **Verify** whether
   VPC Software lets a user do that; if so the user guide says so.
4. On open the driver sends one request: the identity read. Nothing else is sent until a
   binding or the Test button asks for a colour (see "First connect").
5. Report length. The first set-feature uses 37 bytes. If the OS refuses the length, the driver
   tries 38, then 39, and keeps what worked for that device until it is unplugged. Any other
   error is not retried with another length.
6. Device id for bindings: the devices spec's `DeviceId` (vendor, product, usage page, and
   the serial string when the device gives one). Two grips of the same model need distinct
   ids (R1 item 3c). With no serial, both get the same bindings in 2.0 (devices Open 2).
   Adding the side from the identity read as a tie-break would need a driver-supplied field
   in `DeviceId`, which that spec does not have (Open 11).

### Identity to model family

The identity read returns a few codes (base, grip, board, side). The driver looks them up in
the device table. The result is one of:

| Result | Meaning | What the driver does |
|---|---|---|
| Model, measured | Codes match an entry we measured on hardware | Drives it. LEDs shown with the entry's labels, or by address where no label exists |
| Family, untested | Codes match a family rule, nobody has measured this model | Listed as "untested". Driven only after the user's "Try this device" step (Open 5). LEDs shown by address |
| Unknown | No entry and no rule | Listed with its codes, not driven. The screen offers "copy device details" for a report |

A **family** decides which LED frame command a device takes. There are four in the notes:
panel or base, Prime grip, older grip, aux.

| Family | Status | P3 |
|---|---|---|
| Panel or base | Seen on hardware (Control Panel #3) | driven |
| Prime grip | Seen on hardware (two ALPHA Prime grips) | driven |
| Older grip | Vendor tool only | untested |
| Aux | Vendor tool only; the notes say it needs more than one frame per update | not driven until someone measures one |

### Command allowlist

`proto.rs` is the only module that can make a report. Everything else gets a `Report` value it
cannot build or change.

```rust
// proto.rs, shape only
pub struct Report { bytes: [u8; 39], len: u8 }      // private fields, no public constructor

pub enum Command {
    IdentityRead,                                    // one fixed request, no arguments
    LedFrame { family: Family, leds: LedBuffer },    // family picks the frame command
    ResetLeds,
}
pub fn encode(cmd: &Command, len: ReportLen) -> Report;
pub fn parse_identity(reply: &[u8]) -> Result<Identity, ProtoError>;
```

Rules

- Three commands, as the umbrella lists them: identity read, LED frame, reset. No other
  command value exists in the crate.
- The identity read is the device's memory read with one fixed address and length. The builder
  takes no arguments, so no other address can be read. That matters: the notes name an address
  next to the identity block that must never be read or written.
- Every report has id `0x02`. The crate has no constant for another report id.
- `LedBuffer` is 32 bytes and can only be filled per address with "firmware" or a 2-bit-per-
  channel colour. An address outside the model's table entry cannot be set.
- The flash report cannot be expressed. The broker refuses it as well, for built-ins too
  (umbrella section 5.2; the refused list in the devices spec, section 5); the two checks do
  not rely on each other.
- `parse_identity` checks the reply's length before every read and never indexes past the
  buffer (threat model R33).
- A unit test walks every `Command` value and every `Family` and checks the encoded id and
  command against the allowlist. A second test runs a full session against the fake port and
  fails on any report outside it.

Byte values: the owner's notes. They go into `proto.rs` only, with a comment on where each was
measured.

### Device table

Our own data, compiled in with `include_str!`. It holds what we measured and facts restated in
our words. The vendor's device database is not shipped and not read.

```toml
schema = 1

[[model]]
id = "control-panel-3"
name = "Control Panel #3"
family = "panel"
match = { base = 0, grip = 0 }        # placeholder codes; real ones from our own identity reads
status = "measured"                    # measured | untested
measured = { date = "2026-12-22", os = "linux" }
leds = [
  { address = 0, label = "Button A", group = "Top row" },   # labels here are examples
  { address = 1, label = "Button B", group = "Top row" },
  # ... ten in all
]

[[model]]
id = "alpha-prime-right"
name = "Constellation ALPHA Prime (right)"
family = "prime-grip"
match = { base = 0, grip = 0 }          # the side value does not tell left from right
status = "measured"
measured = { date = "2026-12-22", os = "linux" }
led_count = 9                          # addresses known, positions not mapped: no labels yet

[[family]]
id = "older-grip"
status = "untested"
match = { }                            # the family rule, restated; empty until Open 1 is settled
```

| Field | Rule |
|---|---|
| `status = "measured"` | Frames and reset were seen working on that model by us, with a date and OS |
| `status = "untested"` | Known from the vendor's tool only, or not at all |
| `leds` with labels | Each address was lit by itself and its position written down by eye |
| `led_count` without labels | The addresses work; where each sits is not known. The screen shows "LED 1" to "LED n" by address |
| no count (untested family) | The screen offers every address the frame can carry; a tester's mapping trims the list |

Entries we have today

| Model | Family | LEDs | Positions | Status |
|---|---|---|---|---|
| Control Panel #3 | panel | 10 | all ten mapped to buttons | measured (Linux) |
| Constellation ALPHA Prime, left | Prime grip | 9 | not mapped | measured (Linux) |
| Constellation ALPHA Prime, right | Prime grip | 9 | not mapped | measured (Linux) |
| R1 pedals | none | 0 | none | no LEDs; listed, never written to |

A test loads the table and fails on: a duplicate id, a duplicate address in one model, an
address outside the 32 the frame carries, a `measured` entry with no date, two entries matching
the same codes.

Every output is declared to the registry as an `indicator`, RGB, 2 bits per channel, with the
label and group as the layout hint. Brightness is not a separate output.

### Frame building

A frame is the whole state, so the session keeps two things per device: the last frame sent
(or "unknown") and whether any LED is overridden.

```text
render(frame):
  buffer = 32 x "firmware"
  for each output: buffer[address of output] = frame state       (Release stays "firmware")
  if buffer == last sent: return                                  (no keep-alive is needed)
  if buffer is all "firmware":      send reset;                   last = buffer; return
  if some LED went override -> firmware since last sent, or last is unknown and marker is set:
                                    send reset
  send LED frame(family, buffer);   last = buffer
```

- **Unbound LEDs stay the firmware's.** They are written as "firmware", so the user's own
  profile colours show on them.
- **Latest wins.** If the write cap holds a frame back, the driver drops it and sends the
  newest state when the cap allows. A frame is never queued behind an older one.
- **Per-LED release needs the reset** until R1 item 3 shows that a plain "firmware" value
  releases an LED. The cost: the other overridden LEDs show their profile colour for the moment
  between the reset and the frame. When the test passes, the reset-before-frame branch goes and
  only the "all firmware" case keeps the reset.
- **Errors.** A failed write marks the device `error` and sets last sent to "unknown". The
  registry retries on its own schedule; the driver does not loop.

### Reset

| When | What is sent |
|---|---|
| Plugin stopped or paused (its provider switched off) | reset |
| Game not running, when the binding engine's rule is "device's own colours" | reset (the wanted state is all "firmware") |
| Last binding on the device removed, or the device unbound | reset |
| App quitting | reset, from the host's shutdown path, with a short time limit per device |
| One LED released while others stay overridden | reset, then the new frame (until tested) |
| Device opened and the marker says we wrote to it and never reset | reset, before anything else |
| Device unplugged | nothing can be sent; the marker stays |

The marker is one entry per device id in plugin storage: set before the first frame, cleared
after a reset succeeds. It covers a crash or a power cut of the PC while LEDs were overridden.
Whether a device keeps an override across a replug is not known (R1 item 3); the marker makes
that not matter.

### Blink

Blink is a host timer in the binding engine. The driver only sees the wanted state change.
What the driver needs from it:

- A blink alternates between a colour and "off" (an override with no light), or between two
  colours. It never alternates with "firmware": that would need a reset on every cycle.
- All blinking LEDs on one device share one clock, so a tick is one frame however many LEDs
  blink.
- Two rates: slow, 1 blink a second (2 frames a second), and fast, 2 blinks a second (4 frames
  a second).
- The broker's cap is 20 feature reports a second per device, burst 5
  ([v2-devices-and-bindings.md](v2-devices-and-bindings.md) section 5). This driver stays
  under it: at most one frame per 100 ms, with changes that arrive closer together merged.
  A fast blink plus state changes fits.
- The identity read and the reset count as reports. The reset is never dropped: it waits for
  a token (assumption shared with the devices spec, its Open 10).

### First connect

1. The user switches Virpil LEDs on (experimental) in the Plugins list (the switch is Open
   10). If Live telemetry is off, the host offers its setup (umbrella section 3.5); under the
   `requires` assumption (Open 3) no device is opened until telemetry runs.
2. A one-time note: "Codex sets LED colours while the game runs and gives them back when it
   stops. It does not change the device's stored colours, axes, buttons or firmware. VPC
   Software keeps doing those."
3. The Devices screen lists each Virpil device: model name, a "measured" or "untested" mark,
   and its LEDs by label or by address. Nothing has been written yet; the LEDs still show the
   device's own colours.
4. **Test** (the devices spec's test-light) on an LED lights that one LED white for two
   seconds, then releases it. It is a
   user click, works with the game closed, and is the first write the device gets.
5. Binding an LED is the devices spec's screen. From the first binding the lights follow the
   game.
6. Untested model: the card says nobody has checked this model, and shows "Try this device".
   That lights the first address, asks "Did a light change?", and resets. Yes shows the LEDs by
   address. No leaves the device listed and not driven.
7. Unknown device: listed with "not supported yet" and a button that copies the identity codes
   and USB ids (no serial) for a report.
8. Linux without access: see below. Windows with a failed open: the card shows the OS error
   and a link to [Windows](../../windows.md).

The diagnostics report gets, per device: model id, status, LED count, report length in use,
count of frames and resets, last error class. No serial number.

### Linux

`hidraw` nodes are readable by root only. The app never installs a rule. When opening a matched
device fails with a permission error, the device card says so and shows this text with a Copy
button:

```text
# /etc/udev/rules.d/70-starorg-codex-virpil.rules
KERNEL=="hidraw*", ATTRS{idVendor}=="3344", TAG+="uaccess"
```

```sh
sudo udevadm control --reload
sudo udevadm trigger
```

- The file name must sort before `73-seat-late.rules` or `uaccess` does nothing; `70-` does.
- The rule gives the logged-in user access to every `hidraw` node of the vendor, for every
  program that user runs, not only this app. The card and the doc say that.
- The owner's machine has this line plus a second one for raw USB nodes. The app uses `hidraw`
  only; R1 item 2 confirms the one line is enough.
- A rule limited to interface 1 is wanted but not tested (Open 8).
- [Linux](../../linux.md) gains a section "Virpil LEDs (device access)" after "The app link (starorg-codex)",
  with the rule, the two commands, how to check (`ls -l /dev/hidraw*` shows an ACL `+`), and
  the Wine/Proton note once R1 item 2 is done. Its Troubleshooting table gains a row "Devices
  shows 'no permission' for a Virpil device".
- Steam Deck and atomic distros: `/etc/udev/rules.d` is writable there; the doc says so once
  checked.

### Windows

Nothing is measured on Windows yet. What the design does about each unknown:

| Unknown | Design until it is known |
|---|---|
| Report length | Try 37, 38, 39 as under Detection |
| Writing while VPC Configurator has the device open | Not blocked; a failed write shows as a device error. The doc gains the answer after R1 item 1 |
| Writing while the game has the joystick interface open | Expected to work (another interface). Checked in R1 item 1 |
| Matching interface 1 | Usage page from the OS, interface number where the path gives it |
| Driver install | None expected (HID class). **Verify** |
| Microsoft Store build | Plugin `unavailable` in the `store` flavour until HID access from the package is checked (Open 7) |

[Windows](../../windows.md) gains a section "Virpil LEDs on Windows" after "Live telemetry on
Windows", and a line under "Store notes".

## Measured since this spec was written

From the owner's hardware notes, Linux, 2026-12-22 (Control Panel #3 and two ALPHA Prime
grips on their bases). Codes and byte values stay in the owner's notes until Open 1 is
decided; this list only says what changes in the design above. Where a line here and a
section above disagree, this line is the measured one.

| # | Measured | What it changes |
|---|---|---|
| 1 | The identity read's side value is the same on the panel and on both grips. It does not tell left from right. The grip code does | A table entry matches on base and grip only. The `side` key in the table example goes away |
| 2 | The panel reports a non-zero grip code | A panel entry needs both codes too; "grip is 0" is not a test for "no grip" |
| 3 | Every device gives a distinct USB serial string, and the left and right bases have different product ids | `DeviceId` already separates two grips. Open 11 and the tie-break in Detection step 6 are not needed. Still to confirm: the serial is the same after a replug (R1 item 3c) |
| 4 | The identity read is: set the request, wait, then get. All reads used a 100 ms wait; a shorter one is untested | The session needs a delay between set and get. `DeviceIo` has no wait: the driver sleeps on the device's worker thread, or the devices spec gives a way. Ask that spec (devices Open, new) |
| 5 | A frame can be read back after the same wait | Optional "was it taken" check. Not used in 2.0: one more report per frame against the write cap |
| 6 | Every frame that worked used the first address and no length value | The driver builds whole frames from address 0 only. The vendor tool's paging for more than 32 LEDs is not built |
| 7 | The aux family was never driven | No aux command exists in the codec. The older grip family stays in as untested |
| 8 | Reset: the panel went back to its own colours by eye. The grips accepted the reset, but nobody wrote down what they showed | "Seen on hardware" for the Prime grip covers frames, not reset. R1 item 3 gains: reset by eye on both grips |
| 9 | A 37-byte report worked first try on all three devices | The length probe (38, 39) is untested on Linux; it stays for Windows |
| 10 | "Off" (an override with no light) and "left to the firmware" are two different values | Matches `OutputState::Off` and `Release` |

A codec for task V2 (`proto.rs`), 18 test vectors and a device table exist in the owner's
`~/git/virpil` repository, written against the draft `DeviceIo`. They are copied in after
Open 1 and after `starorg-devices` exists, not before. The table there has one field this
spec's schema lacks, `usb_product`: accepted, as a second check beside the identity codes.

## Before building: the rest of R1

Each item is done on the owner's hardware and written into the owner's notes. P3 code that
depends on an item waits for it.

| # | Check | Pass |
|---|---|---|
| 1a | Windows: identity read, one frame and reset on the panel and one grip | A length in 37, 38, 39 works; the length is written down per device |
| 1b | Windows: the same with VPC Configurator open | Works, or fails with an error the app can show; neither tool hangs |
| 1c | Windows: the same with the game running and the device bound in game | LEDs change; game input unaffected for ten minutes |
| 2a | Linux: frames while the game runs under Wine/Proton with the device in use | LEDs change; game input unaffected for ten minutes |
| 2b | Linux: the one-line `hidraw` rule with no USB line, on a fresh user | The app opens the device |
| 3a | Release one LED with a plain "firmware" value, others still overridden | Either result is fine; write down which. If it releases, the reset-before-frame branch is dropped |
| 3b | Replug and PC sleep while overridden | Write down what the LEDs show; reset on reopen restores the profile colours |
| 3c | Two grips of one model plugged in | The app tells them apart by a stable id across replug and across USB ports |
| 4 | Map the nine LEDs on each Prime grip | Each address lit by itself, position written down; the table gets labels |
| 4b | The two middle colour levels | Both look like steps between off and full on red, green and blue. If not, the driver declares 1 bit per channel |
| 5 | HID library: `hidapi` with the `hidraw` and Windows native backends | Licence allowed by `deny.toml`; `cargo deny` clean; no `libusb`; no `unsafe` in our crates; feature reports and usage page readable on both systems |
| 6 | Provenance note | The owner has decided Open 1; the note is in the repo before any byte layout is |

Rules for this work, from the owner's notes: commands on the allowlist only, no unknown command
numbers, nothing on the flash report, no write to a device the owner has not cleared.

## Tasks

Sizes: S under a day, M one to three days, L more. V0 is research; the rest ship behind the
`virpil` feature and the experimental switch.

| Id | Size | Depends on | What | How it is checked |
|---|---|---|---|---|
| V0 | M | hardware | R1 items 1 to 6 | The checklist above, filled in, in the owner's notes |
| V1 | S | host P2 (H11), devices crate (D6) | Crate skeleton, manifest, app feature `virpil`, three guard edits | `cli-deps`, `no_http`, release-please check, the host's manifest graph test |
| V2 | M | V0 (6), V1 | `proto.rs`: `Report`, three commands, identity parsing | Unit tests against fixtures; the allowlist walk |
| V3 | S | V1 | `devices.toml`, loader, checks | Table test; entries for the panel and both grips |
| V4 | S | V2, V3 | Identity to model, family or unknown | Table-driven test: measured, untested, unknown |
| V5 | M | V2, V4 | Session: frame building, latest wins, reset rules | Fake port: byte-exact sequences for each row of the Reset table |
| V6 | S | V5 | Length probe and error classes (permission, gone, refused) | Fake port that refuses 37, then 38 |
| V7 | S | V5, H16 (plugin storage, [v2-plugin-host.md](v2-plugin-host.md)) | The "written to" marker and reset on reopen | Fake port: kill a session mid-way, reopen, first report is the reset |
| V8 | M | V5, binding engine | Register with the host; `release()` on stop, pause, unbind, quit, game exit | Host test with the fake port; the app's mock lists a made-up device |
| V9 | S | V8, Devices screen | First-connect note, untested and unknown cards, Linux permission card, diagnostics lines | `npm test` on the card states; contract samples regenerated |
| V10 | S | V5 | Hardware tests, `#[ignore]` | Run by hand on the three devices, both systems |
| V11 | S | V9 | Docs (list below) | Review; links resolve |
| V12 | M | V9 | Tester mapping: label LEDs by Test, export a table snippet | Fake port; the export parses as a table entry. May slip past 2.0 (Open 9) |

### Built so far

V1 to V8 (crate side) and V10 are built in `crates/starorg-plugin-virpil`, with three small
additions to `crates/starorg-devices`; the app links it behind the feature `virpil` and V9 and
V11 are built (the last part below). Not built: V0 (hardware), V12.

**No byte the specs do not give is in the code.** The specs give: vendor `0x3344`, interface
1, usage page `0xFF00`, report `0x02`, 37 bytes with the id laid out as id, command, address
(2), length, 32-byte buffer, the 38 and 39 probe, `0x00` as "firmware", 2 bits per channel,
"off" distinct from "firmware", frames at address 0 with no length value, the identity read as
set, wait 100 ms, get. They do not give: the command byte of the identity read, of each
family's LED frame and of the reset; the identity read's address and length; where base, grip,
board and side sit in the reply; the bit order of the channels and what marks an override in
an LED byte; the flash report; the identity codes and product ids of our three devices; the
panel's ten labels. So:

- `proto::Layout` holds every one of those values, and `Layout::MEASURED` is `None`. With no
  layout the driver sends nothing at all: every Virpil device is described as "Virpil device
  (not supported yet)" with no outputs, `render` and `release` are no-ops. Tests run on
  `Layout::SYNTHETIC`, made-up bytes that exist only under `cfg(test)`; the hardware tests
  use `MEASURED`. A test pins `MEASURED` as `None`; it goes when the owner moves the measured
  values in (after Open 1), together with the provenance note.
- `data/devices.toml` has the panel (10 LEDs), both Prime grips (9 each, measured on Linux
  2026-12-22) and the pedals (no LEDs), with no `match` codes, no `usb_product` and no labels.
  An entry with no codes is never matched; the older-grip family rule is empty and matches
  nothing. Aux is not in the codec or the table.
- `starorg_devices::guard::NEVER` stays empty (the flash report's id and bytes are not in a
  spec). Instead `guard::ONLY` closes the Virpil interface the other way round: on vendor
  `0x3344`, usage page `0xFF00`, anything but report `0x02` with a body of 36 to 38 bytes
  (reads up to 38) is refused as `never_send`, before the grant, for every tier. That refuses
  the flash report whatever its id, unless it is report `0x02` of that length; the driver's
  allowlist (three commands from the layout) is the layer that covers that case.

Readings of the spec, the conservative one each time:

- Report lengths count the id, as the umbrella's 5.1 table does: bodies are 36, 37, 38 bytes.
  The bytes past the 36-byte body at 38 and 39 are zero. The probe moves on only on `Other`
  (how `hidapi` reports a length it refuses); any other error is not retried.
- The identity reply is read with the length in use less the id. Codes are one byte each
  (to be checked against the layout when it comes in). A reply too short is a protocol error.
- "On open the driver sends one request": an all-"firmware" frame after open sends nothing,
  and a `release` with nothing of ours showing sends nothing. A reset goes out only after we
  overrode something, or on open when the marker says so; then it goes before the identity
  read ("before anything else").
- The marker is one key per device in plugin storage, `written:<FNV-1a of the device id>` (no
  serial in the file), set before the first frame, cleared after a reset. If it cannot be
  saved, or the plugin has no storage, no frame is sent. A marker that cannot be read counts
  as set. Finding for the host: the host makes storage unreachable before it calls `stop`, so
  the reset sent on stop cannot clear the marker and the next open resets once more
  (harmless; the plugin-host owner may want storage to stay live during `stop`).
- At most one frame per 100 ms: a frame sooner returns `Limited`, and the registry's retry
  sends the newest state. Resets are not held by that gap.
- An untested model (status `untested`, or a family rule) is described, but not written to
  until `VirpilPlugin::set_tried(id, true)` (the "Try this device" answer, V9). A family rule
  offers all 32 addresses.
- Colours map to the nearest of four levels per channel; the descriptor declares 2 bits with
  nominal levels 0, 85, 170, 255 until R1 item 4b checks the middle two.
- Open 6 is built: a product the table marks as having no LEDs (by `usb_product`) gets no
  identity read. With no product ids in the table yet it never applies.
- The interface match is vendor `0x3344`, usage page `0xFF00`, and interface 1 or "not given"
  (`-1`); the joystick interface never matches.
- Manifest: as in the spec, with `description` added and `signals` and `net` left out (the
  parser refuses `signals` on a device plugin). `requires` telemetry, per Open 3's assumption.

Where the code differs from the sketches above

- The `DeviceDriver` seam has no `matches()`: the matches are in `DriverSpec`. The registry
  now calls a new `DeviceDriver::opened(&DeviceId)` (default no-op) before `describe`, so the
  driver can key the marker by device.
- The session and plugin tests are unit tests (`src/session_tests.rs`, `src/plugin_tests.rs`)
  rather than `tests/session.rs`, because the synthetic layout must not be reachable from
  outside the crate. `MockTransport::plug_as` and `reply` (new in `starorg-devices`) let the
  host test plug a synthetic `0x3344` unit and script its identity reply.
- Diagnostics per device (`VirpilPlugin::diagnostics`): model id, status, LED count, report
  length, frames, resets, last error class (`permission`, `gone`, `refused`, `busy`,
  `other`, `protocol`), keyed by the device id without its serial.

Checks: `proto.rs` (allowlist walk, never-send and shape property, frame bytes, fuzz table of
identity replies), `table.rs` (every table rule, resolve to measured, untested, family,
unknown), `session_tests.rs` (one byte-exact test per Reset table row, kill then reopen
resets first, refuse 37 then 38, latest wins, the 100 ms gap, error classes),
`plugin_tests.rs` (a real host, the binding engine and the mock transport: a reset on stop,
pause, unbind, game exit and quit, and on the next run after a crash), and
`tests/hardware.rs` (`#[ignore]`, `STARORG_VIRPIL_HW=1`, `--features hid`: enumerates only;
there is no safe write until the layout is measured).

What the owner measures before any light can turn on: the values listed above for
`Layout::MEASURED` (with a comment on where each was measured), the `match` codes and
`usb_product` of the panel, both grips and the pedals, the panel's labels, and R1 items 1 to
4b as the table above lists them. The app wiring (the `virpil` feature, the switch, the
Store flavour, the mock's made-up devices, the V9 cards) is built: see the last part below.

App wiring, cards and docs (V8 app side, V9, V11)

- App feature `virpil` (`app/src-tauri/Cargo.toml`, off by default): links the crate and turns
  on `starorg-devices/hid`. `plugins/virpil.rs` registers `VirpilPlugin` over the app's device
  registry with a `Switch` over `[experimental] devices` and `devices::availability()`
  (`StoreBuild` with `store`, whatever else is on). Without the feature a stand-in with the same
  manifest (`include_str!` of the crate's `plugin.toml`) answers `NotInThisBuild`. The host gets
  the registry (`Host::set_devices`), so a stopped or failed plugin's driver is removed by the
  host as well as by `stop`. The plugin still calls `Registry::add_driver` itself (owner and
  grants from its own manifest), not `Host::add_driver_for`: it has no handle on the host it is
  registered with.
- Plugin storage: the real backend's host now has `storage_dir = <data>/plugins`; without it the
  plugin cannot start (no marker, no frame).
- `VirpilPlugin::tried(id)` and `lights_work()` (false while `Layout::MEASURED` is `None`) feed
  the device card. `Layout::MEASURED` stays `None`: nothing is sent to a Virpil device by any
  build.
- Cards (V9) on the Devices screen: the one-time first-connect note (dismissed per PC in the
  window's storage) with the spec's text and the line "Virpil lights do nothing yet";
  **Measured**, **Untested model** (lights by address; **Try this device** shows only once
  lights work), **Not supported yet**, **Model not read yet** for a device the app may not open,
  **No lights**; **Copy device details** (model id without serial, state, the driver's table
  model, LED count, report length, frames, resets, last error class); the Linux rule card with
  the file name, the rule and the two commands, each with Copy, and what the rule grants. Every
  card carries the plain line that Virpil lights do nothing yet.
- Diagnostics lines: the Devices section of the report has, per Virpil device, its id without
  the serial, state, units, status, model, LED count, report length, frames, resets and last
  error class (`devices::virpil_support`).
- The mock lists made-up Virpil-like devices (vendor `0x3344`, products `0x8001` to `0x8003`,
  serials `MOCK-V*`), described by a mock driver that writes nothing.
- Docs (V11): [user guide](../../user-guide.md) "Devices (experimental)" and "Virpil LEDs",
  [privacy](../../privacy.md) "Device lights", [Linux](../../linux.md) "Virpil LEDs (device
  access)" and its troubleshooting row, [Windows](../../windows.md) "Virpil LEDs on Windows" and
  the Store notes line, [release](../../release.md) for the release notes. The provenance note
  and the decision note wait for Open 1.
- Still before any light can turn on: the owner's measurements of every `Layout::MEASURED`
  value with where each was measured, the table's `match` codes, `usb_product` values and the
  panel's labels, R1 items 1 to 4b, the provenance decision (Open 1); then CI jobs that build and
  test `--features virpil` on `ubuntu-latest` and `windows-latest`, and `cargo deny --workspace
  --all-features check` with `hidapi` in the graph.

## Tests and gates

All AGENTS.md gates apply. The ones this work touches:

- `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`: the new crate is a workspace member.
- The app crate's clippy and tests, with and without `--features store`.
- `cargo deny --workspace check` and `scripts/gen-notices.sh`: only if the driver adds a
  dependency. It should add none beyond `starorg-plugin-api`, `starorg-devices`, `toml` and
  `serde`.
- CI `cli-deps` and `no_http.rs`: the crate name is in both lists from V1.
- Contract samples: regenerated when the device cards gain fields (V9).
- `npm run check && npm test && npm run build` for the card states.

New tests

| Test | Where | What |
|---|---|---|
| Allowlist walk | `proto.rs` | Every command and family encodes to report `0x02` and an allowed command |
| No report outside the list | `tests/session.rs` | A full session on the fake port; any other id or command fails |
| Identity parsing | `proto.rs` | Fixture replies from the panel and both grips resolve to the right model |
| Frame fixtures | `tests/session.rs` | Wanted state in, exact report bytes out |
| Reset rules | `tests/session.rs` | One case per row of the Reset table |
| Latest wins | `tests/session.rs` | A fake cap that refuses; only the newest state is sent |
| Table checks | `table.rs` | The rules under "Device table" |
| Never-send property | `proto.rs` | No byte sequence the encoder can produce matches the refused-list pattern of `starorg-devices` (threat model T12) |
| Identity fuzz table | `proto.rs` | Short, long and empty replies give an error, never a panic |

The fake port is a `DeviceIo` that records every report, plays back scripted replies, and
can refuse a length, a write, or the open. It needs no HID library.

What is golden: the files in `tests/fixtures/`. They are report bytes made by us: frames built
from a wanted state we wrote, and identity replies captured from our own three devices. Before
a capture is committed, fields that single out one device (a usage counter, any serial) are
zeroed. No vendor file, no game data, no player data. They are committed only after Open 1.

Hardware tests are `#[ignore]` and never run in CI. They read `STARORG_VIRPIL_HW=1` and
`STARORG_VIRPIL_MODELS` (a list of model ids the owner allows writes to); a device not named is
only identified. They cover: identity, each address lit in turn, reset, release of one LED,
reopen after a kill. Each ends with a reset.

## Docs to update when built

- [User guide](../../user-guide.md): a "Virpil LEDs" part under Devices: what it does, that it
  is experimental, measured and untested models, Test, that VPC Software keeps the stored
  colours, how to stop it.
- [Privacy](../../privacy.md): the plugin has no network access; it reads the device's model
  codes and serial to tell devices apart; the serial stays in the profile's bindings and is not
  in the diagnostics report.
- [Linux](../../linux.md): the section and the troubleshooting row described above.
- [Windows](../../windows.md): the section, the Store line, and the R1 answers.
- Release notes: the experimental switch, the supported models, the udev step on Linux, and
  that nothing is written to the device's stored profile.
- `THIRD_PARTY_NOTICES.md` if the lock file changes.
- The provenance note (place decided with Open 1), and a decision note in `docs/decisions/`.
- `docs/Home.md` and `docs/README.md` for any new note.

## Open

1. **Provenance** (umbrella open 3). Assumed here: ship on our own measurements and restated
   protocol facts, with a provenance note. This decides whether byte layouts, test fixtures and
   restated LED counts for untested families may be in the repo. Recommendation: as assumed;
   ask Virpil in parallel, not as a blocker.
2. **Does 2.0.0 wait for Virpil** (umbrella open 14). Assumed: yes, P3 is 2.0.0, behind an
   experimental switch. If R1 on Windows slips, recommendation: ship 2.0.0 at P2 and Virpil in
   2.1 rather than ship Linux-only.
3. **Does the plugin require Live telemetry?** The umbrella lists Virpil among telemetry's
   dependents. The driver itself reads no signal; only bindings do. Assumed: `requires`.
   Recommendation: make it `optional`, so listing devices, Test and mapping work with
   telemetry off, and let the binding engine carry the dependency.
4. **Manifest signals.** Umbrella section 4.1 shows signal grants for this plugin; section 7
   says device plugins get none. Assumed: none. Recommendation: fix the example in 4.1.
5. **Untested families.** Assumed: listed, and driven by address only after "Try this device";
   aux not driven at all until measured. The other choice is list-only until we measure each
   family. Recommendation: as assumed for older grips and bases; list-only for aux.
6. **Identity read on devices with no LEDs.** The owner's rule for the pedals is read only. The
   identity read is a request, so it is a write on the wire. Recommendation: skip it for
   products our table marks as having no LEDs, and send it to everything else.
7. **Microsoft Store build.** Recommendation: `unavailable` in the `store` flavour until HID
   access from the package is checked, then switch it on without a code change.
8. **udev rule scope.** Recommendation: ship the vendor-wide `hidraw` line (the tested one) and
   say what it grants; move to an interface-1 rule only after it is tested on two distros.
9. **Tester mapping (V12) in 2.0 or later.** Recommendation: later; in 2.0 an untested model
   shows LEDs by address and the user guide asks for a report.
10. **Where the switch is stored.** No config key moves in 2.0; a new key is still a new key.
    Assumed, the same in [v2-devices-and-bindings.md](v2-devices-and-bindings.md) (Open 3)
    and [v2-plugin-host.md](v2-plugin-host.md) (Open 11): one new key,
    `[experimental] devices`, off by default, which in 2.0 is this plugin's switch.
    Recommendation: that key for 2.0.
11. **Telling two grips apart with no serial.** The devices spec's `DeviceId` has no field a
    driver can fill, so two same-model grips without serials share one set of bindings.
    Assumed: accepted for 2.0. Recommendation: wait for R1 item 3c; if the grips give no
    serial, ask the devices spec for an optional driver-supplied discriminator (the side).
