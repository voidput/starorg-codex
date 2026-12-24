//! Hardware checks (task V10), by hand only: `#[ignore]`, never in CI, and they need
//! `STARORG_VIRPIL_HW=1`.
//!
//! Run with
//! `STARORG_VIRPIL_HW=1 cargo test -p starorg-plugin-virpil --features hid --test hardware -- --ignored`.
//!
//! They only enumerate. No spec in the repository gives the byte layout yet
//! (`Layout::MEASURED` is `None`), so there is no safe write to make: the identity read, each
//! address lit in turn, reset, release of one LED and reopen after a kill come in with the
//! measured layout, limited to the model ids named in `STARORG_VIRPIL_MODELS`.
#![cfg(feature = "hid")]

use starorg_devices::Transport;
use starorg_devices::hid::HidTransport;
use starorg_plugin_virpil::matches;
use starorg_plugin_virpil::proto::Layout;

fn enabled() -> bool {
    std::env::var("STARORG_VIRPIL_HW").as_deref() == Ok("1")
}

#[test]
#[ignore = "needs a Virpil device; run by hand"]
fn virpil_interfaces_are_listed_and_nothing_is_opened() {
    if !enabled() {
        eprintln!("STARORG_VIRPIL_HW is not 1: skipped");
        return;
    }
    let t = HidTransport::new().unwrap();
    let all = t.enumerate().unwrap();
    let ours: Vec<_> = all
        .iter()
        .filter(|i| matches().iter().any(|m| m.matches(i)))
        .collect();
    // Vendor, product, usage page and interface only: never a serial.
    for i in &ours {
        println!(
            "{:04x}:{:04x} page {:04x} interface {}",
            i.vendor, i.product, i.usage_page, i.interface
        );
    }
    // The joystick interface of the same devices is never matched.
    assert!(ours.iter().all(|i| i.usage_page == 0xff00));
    println!(
        "{} LED interface(s); measured layout present: {}",
        ours.len(),
        Layout::MEASURED.is_some()
    );
}
