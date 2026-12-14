//! gtk-layer-shell, loaded at run time: it puts the overlay window on the compositor's overlay layer,
//! which Wayland compositors draw above full-screen windows. Loaded rather than linked so the app
//! still starts where the library isn't installed (the overlay then falls back to a normal window).
//! The `gtk-layer-shell` crate can't be used: it is built on older GTK bindings than Tauri's.

use super::OverlayCorner;
use gtk::glib::object::ObjectType;
use libloading::Library;
use std::ffi::{CStr, c_char, c_int, c_void};

const LIBRARY_NAME: &str = "libgtk-layer-shell.so.0";
const NAMESPACE: &CStr = c"sc2-helper-overlay";

// Values of the library's C enums.
const LAYER_OVERLAY: c_int = 3;
const EDGE_LEFT: c_int = 0;
const EDGE_RIGHT: c_int = 1;
const EDGE_TOP: c_int = 2;
const EDGE_BOTTOM: c_int = 3;
const KEYBOARD_MODE_NONE: c_int = 0;

type WindowFn = unsafe extern "C" fn(*mut c_void);
type WindowIntFn = unsafe extern "C" fn(*mut c_void, c_int);
type WindowIntIntFn = unsafe extern "C" fn(*mut c_void, c_int, c_int);
type WindowTextFn = unsafe extern "C" fn(*mut c_void, *const c_char);
type IsSupportedFn = unsafe extern "C" fn() -> c_int;

pub struct LayerShell {
    // Keeps the function pointers below valid.
    _library: Library,
    is_supported: IsSupportedFn,
    init_for_window: WindowFn,
    set_namespace: WindowTextFn,
    set_layer: WindowIntFn,
    set_keyboard_mode: WindowIntFn,
    set_anchor: WindowIntIntFn,
    set_margin: WindowIntIntFn,
}

impl LayerShell {
    pub fn load() -> Result<Self, String> {
        // SAFETY: loading runs the library's initialisers; gtk-layer-shell's only register GObject types.
        let library = unsafe { Library::new(LIBRARY_NAME) }.map_err(|error| error.to_string())?;
        // SAFETY: each type matches the function's C signature in gtk-layer-shell.h (0.6 or newer).
        unsafe {
            Ok(Self {
                is_supported: *library.get(b"gtk_layer_is_supported\0").map_err(describe)?,
                init_for_window: *library
                    .get(b"gtk_layer_init_for_window\0")
                    .map_err(describe)?,
                set_namespace: *library
                    .get(b"gtk_layer_set_namespace\0")
                    .map_err(describe)?,
                set_layer: *library.get(b"gtk_layer_set_layer\0").map_err(describe)?,
                set_keyboard_mode: *library
                    .get(b"gtk_layer_set_keyboard_mode\0")
                    .map_err(describe)?,
                set_anchor: *library.get(b"gtk_layer_set_anchor\0").map_err(describe)?,
                set_margin: *library.get(b"gtk_layer_set_margin\0").map_err(describe)?,
                _library: library,
            })
        }
    }

    /// False on X11 and on Wayland compositors without the protocol. Main thread only.
    pub fn is_supported(&self) -> bool {
        // SAFETY: no arguments; GTK is initialised before the app's setup runs.
        unsafe { (self.is_supported)() != 0 }
    }

    /// Makes `window` a layer surface that never takes the keyboard. Main thread only, and before
    /// the window is first shown.
    pub fn attach(&self, window: &gtk::ApplicationWindow, corner: OverlayCorner, margin: i32) {
        let handle = window.as_ptr().cast::<c_void>();
        // SAFETY: `handle` is a live GtkWindow (an ApplicationWindow is one), used on the main thread.
        unsafe {
            (self.init_for_window)(handle);
            (self.set_namespace)(handle, NAMESPACE.as_ptr());
            (self.set_layer)(handle, LAYER_OVERLAY);
            (self.set_keyboard_mode)(handle, KEYBOARD_MODE_NONE);
            for edge in [EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, EDGE_BOTTOM] {
                (self.set_margin)(handle, edge, margin);
            }
        }
        self.set_corner(window, corner);
    }

    /// Main thread only; takes effect at once on a shown window.
    pub fn set_corner(&self, window: &gtk::ApplicationWindow, corner: OverlayCorner) {
        let handle = window.as_ptr().cast::<c_void>();
        let anchors = [
            (EDGE_LEFT, corner.is_left()),
            (EDGE_RIGHT, !corner.is_left()),
            (EDGE_TOP, corner.is_top()),
            (EDGE_BOTTOM, !corner.is_top()),
        ];
        for (edge, is_anchored) in anchors {
            // SAFETY: as in `attach`, after `init_for_window`.
            unsafe { (self.set_anchor)(handle, edge, c_int::from(is_anchored)) };
        }
    }
}

fn describe(error: libloading::Error) -> String {
    format!("{LIBRARY_NAME} is too old: {error}")
}
