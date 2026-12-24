---
title: "HID library for device lights: `hidapi` with its pure-Rust native backends"
tags: [docs, decisions]
updated: 2026-12-23
---

# HID library for device lights: `hidapi` with its pure-Rust native backends

Status: proposed (2026-12-23), waiting for the owner and for CI. Task D1 of
[2.x devices and bindings](../plans/specs/v2-devices-and-bindings.md), section 9.

## Context

Device lights (P3) talk to a USB HID control interface with feature reports only: get and
set by report id, at most 64 bytes, a few writes a second. The devices crate needs a library
for enumeration and that I/O on Linux and Windows, with no `unsafe` in our crates and no
libusb. Section 9 of the devices spec lists the checks; if nothing passes, P3 stops (Open 5).

The spec names one candidate, the `hidapi` crate. It was checked on 2026-12-23 at version
2.6.7 (crates.io, released 2026-08-27), from the published crate source and a scratch build
outside the repo. Nothing was sent to a device; the scratch probe only enumerated.

## Findings

| Check (spec section 9) | Result |
|---|---|
| Licence | The crate is MIT. Its dependencies with the features below: `basic-udev` (MIT OR Apache-2.0), `nix` (MIT), `libc`, `cfg-if`, `bitflags`, `windows-sys`, `windows-link` (MIT OR Apache-2.0), build-time `cc`, `pkg-config`, `shlex`, `find-msvc-tools` (MIT OR Apache-2.0), `cfg_aliases` (MIT). All are in `deny.toml`'s allow list. The crate also ships the C hidapi sources (`etc/hidapi`, under a choice of GPL-3.0, BSD-style or the original HIDAPI licence); with the features below none of that C code is compiled for our targets (see the next row), so nothing of it ends up in a binary. `cargo-about` lists the crate as MIT. |
| No libusb; `hidraw` on Linux, native HID on Windows, by feature | `default-features = false, features = ["linux-native-basic-udev", "windows-native"]`. On Linux the build script compiles no C for that backend and probes no system library: the backend reads `/sys` and opens `/dev/hidraw*` in Rust (`basic-udev` + `nix`). On Windows `windows-native` is Rust over `windows-sys`; the C `hid.c` is compiled only without that feature. The scratch Linux binary links only `libc` and `libgcc_s` (`ldd`), and has no `libusb_*` or `hid_init` symbol (`nm`). The other Linux backends were rejected: `linux-static-hidraw` compiles C and needs `libudev-dev`; `linux-native` needs `libudev` through the `udev` crate; the `*-libusb` ones use libusb. |
| Feature report get and set by report id, caller's length | `HidDevice::send_feature_report(&[report_id, body..])` and `get_feature_report(&mut buf)` with `buf[0]` the report id; the length is the buffer's. The Windows length rule for the Virpil reports is still open (v2-virpil-leds.md). |
| Enumeration: vendor, product, serial, usage page or interface number, both OSes | `DeviceInfo` has `vendor_id`, `product_id`, `serial_number`, `usage_page`, `usage` and `interface_number`. On Linux the native backend parses the report descriptor from sysfs for the usage page: the scratch probe listed real usage pages (`0x0001`, `0xff00`, ...) and interface numbers on this machine. On Windows the usage page comes from `HidP_GetCaps` and the interface number from the hardware id (`MI_xx`); read from the source, not run. |
| Safe Rust API, no `unsafe` in our crates, no new lint `allow` | The public API is safe. A scratch crate with `unsafe_code = "forbid"` builds. The crate has `unsafe` inside, which is the point of a library. |
| Builds on CI runners, and under `--features store` | Linux: builds locally with no system package. Windows: `cargo check --target x86_64-pc-windows-gnu` passes locally; the MSVC target (what CI and releases use) was not built here. The Store flavour is an app feature and does not change this crate. |
| Opening the control interface does not grab the joystick interface | By design: `hidraw` opens one interface node and detaches no kernel driver (no libusb); Windows opens the collection path with `FILE_SHARE_READ | FILE_SHARE_WRITE`. Not checked on hardware. |
| Maintenance | Releases 2.6.0 (2024-02) to 2.6.7 (2026-08), six authors, about 12 million downloads. `basic-udev` is small and has one main author (0.1.3, 2026-10); it only reads sysfs. |

## Decision

- Use `hidapi` 2.6 for the HID transport of `starorg-devices`, with
  `default-features = false` and the features `linux-native-basic-udev` and `windows-native`.
- Until the owner confirms and CI has run the checks below, the dependency sits behind the
  `starorg-devices` cargo feature `hid`, **off by default**. Nothing in the default workspace
  build, the CLI, the MCP server or the app compiles it, so CI runs as before. The transport
  code behind the feature is written against the same `DeviceIo` trait the mock uses.
- `hidapi`, like `starorg-devices`, is forbidden in the CLI and MCP trees (`cli-deps` in
  `ci.yml`, `FORBIDDEN` in `crates/starorg-cli/tests/no_http.rs`).
- No system package is added to `ci.yml` or [linux](../linux.md): the chosen backend needs
  none.

## What CI and the owner must still confirm

`cargo deny` is not installed on the machine this was checked on, so none of its checks ran.
Before the feature is turned on by default (or the app enables it):

1. `cargo deny --workspace --all-features check` (or with `--features starorg-devices/hid`)
   passes. The default `cargo deny --workspace check` does not see an optional dependency
   that no default feature enables, so the plain CI step proves nothing about `hidapi`.
2. `cargo clippy -p starorg-devices --all-targets --features hid --locked -- -D warnings` and
   `cargo test -p starorg-devices --features hid --locked` pass on `ubuntu-latest` and
   `windows-latest` (MSVC).
3. `scripts/gen-notices.sh` names `hidapi` and its dependencies once the app enables the
   feature, and the generated notice is committed.
4. On hardware (the `#[ignore]` test in `starorg-devices`): Linux lists the control
   interface with its usage page, a feature report get and set work with a udev rule and
   fail with `no_access` without one, and the joystick keeps working in the game while the
   control interface is open; the same on Windows next to the vendor's software.
5. The Store build (D2, section 10 of the spec) is a separate check and is not covered here.

## Alternatives considered

- **Our own `hidraw` and Win32 calls.** Needs `ioctl` and Win32 calls, so `unsafe` in our
  crates. Ruled out by the workspace rule (spec Open 5).
- **`hidapi` with its default features.** Compiles the C `hid.c` and needs `libudev-dev` on
  Linux, and pulls the illumos libusb backend into the feature set. More build surface for
  nothing we use.
- **`hidapi` with `linux-native`.** Same Rust backend, but through the `udev` crate, which
  links the system `libudev` and needs its development package on CI and on users' build
  machines. `linux-native-basic-udev` reads the same sysfs data without it.
- **A libusb-based crate.** Detaches the kernel driver from the interface and needs wider
  permissions; the spec rules libusb out.

## Consequences

- The default build is unchanged until the owner turns the feature on. Device lights can
  be built and tested end to end on the mock transport meanwhile.
- `Cargo.lock` gains `hidapi` and its dependencies (resolved for every target, used only
  with the feature).
- If CI or a hardware check fails, the feature stays off and P3 stops at the mock, as Open 5
  says; nothing outside `starorg-devices` changes.
