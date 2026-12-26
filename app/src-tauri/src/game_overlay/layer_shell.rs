//! gtk-layer-shell (GTK 3), opened at run time.
//!
//! The library makes a GTK window a `zwlr_layer_surface_v1`: a surface on a fixed layer of the
//! screen instead of a window. It is optional on the player's system, so it is never linked:
//! [`api`] opens `libgtk-layer-shell.so.0` on first use and answers `Err` when it is not there or
//! too old. This is the only file of the overlay with `unsafe` code; everything it offers is safe.
//!
//! All of it is for the GTK main thread. `gtk::ApplicationWindow` is not `Send`, so a caller
//! cannot hold one anywhere else, and [`Api::supported`] checks the thread itself.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_int, c_uint};
use std::sync::OnceLock;

use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;

type Window = *mut gtk::ffi::GtkWindow;
type Bool = gtk::glib::ffi::gboolean;

/// `GtkLayerShellLayer`, the layer over fullscreen windows.
const LAYER_OVERLAY: c_int = 3;
/// `GtkLayerShellKeyboardMode`: never the keyboard.
const KEYBOARD_NONE: c_int = 0;
/// ... and the keyboard once the player clicks it, as any window. From version 4 of the protocol.
const KEYBOARD_ON_DEMAND: c_int = 2;
const ON_DEMAND_SINCE: c_uint = 4;
/// `GtkLayerShellEdge`.
const EDGE_LEFT: c_int = 0;
const EDGE_TOP: c_int = 2;
/// Neither reserve room at the screen's edge nor move out of the way of a panel that does.
const ZONE_IGNORE: c_int = -1;

/// The SONAME every distribution ships. The AppImage carries its own copy, found the same way.
const LIBRARY: &str = "libgtk-layer-shell.so.0";
/// What the compositor calls the surface (a KWin or wlroots rule can name it).
const NAMESPACE: &CStr = c"starorg-codex-overlay";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadError {
    /// The library is not installed.
    Missing,
    /// It is there but lacks a function used here (older than 0.6).
    TooOld,
}

/// The functions used, looked up once.
pub struct Api {
    is_supported: unsafe extern "C" fn() -> Bool,
    protocol_version: unsafe extern "C" fn() -> c_uint,
    init_for_window: unsafe extern "C" fn(Window),
    is_layer_window: unsafe extern "C" fn(Window) -> Bool,
    set_namespace: unsafe extern "C" fn(Window, *const c_char),
    set_layer: unsafe extern "C" fn(Window, c_int),
    set_monitor: unsafe extern "C" fn(Window, *mut gtk::gdk::ffi::GdkMonitor),
    set_anchor: unsafe extern "C" fn(Window, c_int, Bool),
    set_margin: unsafe extern "C" fn(Window, c_int, c_int),
    set_exclusive_zone: unsafe extern "C" fn(Window, c_int),
    set_keyboard_mode: unsafe extern "C" fn(Window, c_int),
}

/// The library, once it could be opened. A failed try is not kept, so installing the package
/// helps without a restart of the app.
pub fn api() -> Result<&'static Api, LoadError> {
    static API: OnceLock<Api> = OnceLock::new();
    if let Some(a) = API.get() {
        return Ok(a);
    }
    let loaded = open(LIBRARY)?;
    Ok(API.get_or_init(|| loaded))
}

fn open(name: &str) -> Result<Api, LoadError> {
    // SAFETY: opening runs the library's initialisers. gtk-layer-shell has none of its own, and
    // the GTK it links is the one this process already runs.
    let lib = unsafe { libloading::Library::new(name) }.map_err(|_| LoadError::Missing)?;
    macro_rules! sym {
        ($name:literal) => {
            // SAFETY: the field's type is the C prototype of this function in gtk-layer-shell.h,
            // which has not changed since the function appeared (0.6 at the latest).
            *unsafe { lib.get($name) }.map_err(|_| LoadError::TooOld)?
        };
    }
    let api = Api {
        is_supported: sym!(c"gtk_layer_is_supported"),
        protocol_version: sym!(c"gtk_layer_get_protocol_version"),
        init_for_window: sym!(c"gtk_layer_init_for_window"),
        is_layer_window: sym!(c"gtk_layer_is_layer_window"),
        set_namespace: sym!(c"gtk_layer_set_namespace"),
        set_layer: sym!(c"gtk_layer_set_layer"),
        set_monitor: sym!(c"gtk_layer_set_monitor"),
        set_anchor: sym!(c"gtk_layer_set_anchor"),
        set_margin: sym!(c"gtk_layer_set_margin"),
        set_exclusive_zone: sym!(c"gtk_layer_set_exclusive_zone"),
        set_keyboard_mode: sym!(c"gtk_layer_set_keyboard_mode"),
    };
    // Stays open for the life of the process: its Wayland listeners and window data point into
    // it, and so do the function pointers above.
    std::mem::forget(lib);
    Ok(api)
}

impl Api {
    /// Whether the compositor offers layer surfaces. False off the GTK main thread and on X11.
    pub fn supported(&self) -> bool {
        gtk::is_initialized_main_thread()
            && gtk::gdk::Display::default().is_some_and(|d| d.backend().is_wayland())
            // SAFETY: GTK is initialised and this is its thread (checked above).
            && unsafe { (self.is_supported)() } != 0
    }

    /// Whether the compositor can give the keyboard to a layer surface that was clicked.
    pub fn can_keys(&self) -> bool {
        // SAFETY: GTK is initialised and this is its thread (`supported`).
        self.supported() && unsafe { (self.protocol_version)() } >= ON_DEMAND_SINCE
    }

    /// Whether a click gives `window` the keyboard. Never on a compositor that cannot.
    pub fn keys(&self, window: &gtk::ApplicationWindow, on: bool) {
        let mode = if on && self.can_keys() {
            KEYBOARD_ON_DEMAND
        } else {
            KEYBOARD_NONE
        };
        // SAFETY: a live window on the GTK thread; on one that is no layer surface it only warns.
        unsafe { (self.set_keyboard_mode)(ptr(window), mode) }
    }

    /// Make `window` a layer surface over everything, without keyboard, pinned to the top left
    /// corner of its monitor. False, with nothing changed, when the window is already realised:
    /// the library can only take over a window that has no surface yet.
    pub fn init(&self, window: &gtk::ApplicationWindow) -> bool {
        if window.is_realized() || !self.supported() {
            return false;
        }
        let w = ptr(window);
        // SAFETY: `w` is a live GtkWindow (borrowed for the call), not realised, on the GTK
        // thread; the namespace is a C string the library copies.
        unsafe {
            (self.init_for_window)(w);
            (self.set_namespace)(w, NAMESPACE.as_ptr());
            (self.set_layer)(w, LAYER_OVERLAY);
            (self.set_keyboard_mode)(w, KEYBOARD_NONE);
            (self.set_exclusive_zone)(w, ZONE_IGNORE);
            (self.set_anchor)(w, EDGE_LEFT, 1);
            (self.set_anchor)(w, EDGE_TOP, 1);
            (self.is_layer_window)(w) != 0
        }
    }

    /// Put a window [`Api::init`] took over on `monitor`, `left` and `top` px from its corner.
    pub fn place(
        &self,
        window: &gtk::ApplicationWindow,
        monitor: &gtk::gdk::Monitor,
        left: i32,
        top: i32,
    ) {
        let w = ptr(window);
        // SAFETY: both objects are live for the call and on the GTK thread; the library takes its
        // own reference to the monitor. On a window that is no layer surface it only warns.
        unsafe {
            (self.set_monitor)(w, monitor.to_glib_none().0);
            (self.set_margin)(w, EDGE_LEFT, left);
            (self.set_margin)(w, EDGE_TOP, top);
        }
    }
}

fn ptr(window: &gtk::ApplicationWindow) -> Window {
    window.upcast_ref::<gtk::Window>().to_glib_none().0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_that_is_not_there_is_an_answer_not_a_crash() {
        assert_eq!(
            open("libstarorg-no-such-library.so.0").err(),
            Some(LoadError::Missing)
        );
    }

    /// The packages bring it along, and never insist on it.
    #[test]
    fn every_linux_package_offers_the_library() {
        let read = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        let conf = read(include_str!("../../tauri.conf.json"));
        for (kind, names) in [
            ("deb", &["libgtk-layer-shell0"][..]),
            ("rpm", &["gtk-layer-shell", "libgtk-layer-shell0"]),
        ] {
            let pkg = &conf["bundle"]["linux"][kind];
            let has = |key: &str, name| {
                let list = pkg[key].as_array();
                list.is_some_and(|l| l.iter().any(|x| x == name))
            };
            for name in names {
                assert!(has("recommends", *name), "{kind}: {name}");
                assert!(!has("depends", *name), "{kind}: {name}");
            }
        }
        // Only the release build reads this file: other machines may not have the library.
        let appimage = read(include_str!("../../tauri.appimage.conf.json"));
        let files = &appimage["bundle"]["linux"]["appimage"]["files"];
        assert!(files[format!("/usr/lib/{LIBRARY}")].is_string());
        assert!(
            include_str!("../../../../.github/workflows/release.yml")
                .contains("--config src-tauri/tauri.appimage.conf.json")
        );
    }

    #[test]
    fn a_library_without_the_functions_is_too_old() {
        // libc is open in every process and has none of them.
        assert_eq!(open("libc.so.6").err(), Some(LoadError::TooOld));
    }
}
