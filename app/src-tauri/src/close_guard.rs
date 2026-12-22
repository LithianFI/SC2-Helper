//! Closing the main window with unsaved build edits: the window asks first.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::State;

/// Whether the Builds tab holds edits not saved yet; closing the main window asks first then.
#[derive(Default)]
pub struct UnsavedEdits(pub AtomicBool);

/// Sent to the main window when it was asked to close with unsaved edits; it closes itself
/// through [`close_main_window`] once the edits may go.
pub const CLOSE_REQUESTED_EVENT: &str = "close-requested";

#[tauri::command]
pub fn set_unsaved_edits(unsaved: State<'_, UnsavedEdits>, has_unsaved: bool) {
    unsaved.0.store(has_unsaved, Ordering::Relaxed);
}

/// Closes the calling window without asking again: the user already chose to drop the edits.
#[tauri::command]
pub fn close_main_window(
    window: tauri::Window,
    unsaved: State<'_, UnsavedEdits>,
) -> Result<(), String> {
    unsaved.0.store(false, Ordering::Relaxed);
    window.destroy().map_err(|error| error.to_string())
}
