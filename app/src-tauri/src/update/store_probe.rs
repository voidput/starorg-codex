//! The one Windows call of the Store build's update check (docs/updates.md): ask the
//! Microsoft Store whether an update for this app's package is waiting.
//!
//! - `StoreContext.GetAppAndOptionalStorePackageUpdatesAsync` only lists waiting package
//!   updates; nothing is downloaded or installed and no dialog is requested here.
//! - Microsoft's rule for packaged desktop (Win32) apps: give the `StoreContext` the app's
//!   window through `IInitializeWithWindow` before use, or its calls can fail with
//!   `ERROR_INVALID_WINDOW_HANDLE` or return wrong data ("Using the StoreContext class with
//!   the Desktop Bridge"; the method's own page names this error for the query too).
//! - That page names `ERROR_INVALID_WINDOW_HANDLE` (0x80070578) first for "not called on the
//!   UI thread". The query runs on a worker thread so the window never waits on the Store;
//!   untested against a real Store package, so the error code is kept in the answer and
//!   reaches Activity (docs/updates.md says what to do if a tester reports it).
//! - Without package identity (a `--features store` binary run unpackaged) Windows cannot
//!   name the app to the Store: `Package::Current` fails and the answer is "could not tell".
//! - Windows limits this query (one real check per 30 minutes, ten per 24 h; above that it
//!   returns the last known status). The app asks at most once a day, once more right after
//!   its version changed, plus "Check now".
//!
//! Everything else (switch, cadence, wording) is platform-neutral in `super`.

use super::host::StoreAnswer;
use std::sync::mpsc;
use std::time::Duration;
use windows::ApplicationModel::Package;
use windows::Services::Store::StoreContext;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::IInitializeWithWindow;
use windows::core::Interface;

/// The Store answers in a few seconds; a hung Store service must not hold the check forever.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Asks on a worker thread (WinRT joins the MTA there); any error or a timeout is
/// [`StoreAnswer::Unknown`], carrying Windows' error code (HRESULT) when there was one so the
/// Activity line can say why. `owner` is the main window's HWND.
pub fn update_waiting(owner: isize) -> StoreAnswer {
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("store-update-check".into())
        .spawn(move || {
            let _ = tx.send(ask(owner));
        });
    if spawned.is_err() {
        return StoreAnswer::UNKNOWN;
    }
    match rx.recv_timeout(TIMEOUT) {
        Ok(Ok(0)) => StoreAnswer::NoUpdate,
        Ok(Ok(_)) => StoreAnswer::Waiting,
        // Kept, not dropped: Microsoft names 0x80070578 for "not called on the UI thread" and
        // for a missing owner window, which only a real packaged run can show.
        Ok(Err(e)) => StoreAnswer::Unknown(Some(e.code().0)),
        Err(_) => StoreAnswer::UNKNOWN,
    }
}

/// The number of package updates the Store has for this app.
fn ask(owner: isize) -> windows::core::Result<u32> {
    let _ = Package::Current()?;
    let ctx = StoreContext::GetDefault()?;
    set_owner(&ctx.cast::<IInitializeWithWindow>()?, owner)?;
    ctx.GetAppAndOptionalStorePackageUpdatesAsync()?
        .join()?
        .Size()
}

/// `IInitializeWithWindow::Initialize` is a raw COM call, so `unsafe` in the bindings.
#[allow(unsafe_code)]
fn set_owner(init: &IInitializeWithWindow, owner: isize) -> windows::core::Result<()> {
    // SAFETY: `init` is a live interface obtained from the StoreContext just above, and
    // `owner` is the main window's handle from Tauri; the call only records it as the owner
    // of any Store dialog (none is requested here).
    unsafe { init.Initialize(HWND(owner as *mut core::ffi::c_void)) }
}
