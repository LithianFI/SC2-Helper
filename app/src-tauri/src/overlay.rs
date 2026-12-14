//! The optional build-order overlay: a small click-through window in a corner of the game's screen,
//! shown only while a game is being played (or previewed). On Linux it is a layer-shell surface, which
//! Wayland compositors draw above full-screen windows; elsewhere an always-on-top window, which
//! Windows draws over StarCraft II only in its Windowed (Fullscreen) mode.
//!
//! The overlay goes on a chosen screen, by default the largest: left to choose, KWin puts a layer
//! surface on the screen of the focused window, which is the main window whenever it is clicked.

#[cfg(target_os = "linux")]
mod linux;

use crate::library::Library;
use sc2_store::{Store, StoreResult};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{
    AppHandle, Emitter, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

pub const OVERLAY_LABEL: &str = "overlay";
/// Tells the overlay page to reload builds; carries the matchup to preview outside a game.
const OVERLAY_SHOWN_EVENT: &str = "overlay-shown";
const ENABLED_SETTING: &str = "overlay.enabled";
const CORNER_SETTING: &str = "overlay.corner";
/// A screen's key (see `ScreenInfo::key`); none means the largest screen.
const SCREEN_SETTING: &str = "overlay.screen";
/// Logical pixels. Fits the empty bar gamescope leaves beside a 16:9 game on a 21:9 screen (440 px).
const WIDTH: f64 = 400.0;
const HEIGHT: f64 = 240.0;
/// Logical pixels from the screen's edges.
const EDGE_MARGIN: i32 = 16;
const PREVIEW_DURATION: Duration = Duration::from_secs(6);
#[cfg(not(target_os = "linux"))]
const WINDOWED_ONLY_NOTE: &str =
    "Shows above StarCraft II only in its Windowed (Fullscreen) display mode.";

/// Top right by default: clear of the minimap and command card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

impl OverlayCorner {
    fn to_setting(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    /// Anything else, including no value yet, means the default.
    fn from_setting(text: Option<&str>) -> Self {
        match text {
            Some("top-left") => Self::TopLeft,
            Some("bottom-left") => Self::BottomLeft,
            Some("bottom-right") => Self::BottomRight,
            _ => Self::default(),
        }
    }

    fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopRight)
    }

    fn is_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::BottomLeft)
    }
}

/// A screen as the overlay sees it: physical pixels, as Tauri and GTK both report them.
#[derive(Debug, Clone, PartialEq)]
struct ScreenInfo {
    name: String,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
}

impl ScreenInfo {
    /// Name and position: names alone repeat when two screens are the same model.
    fn key(&self) -> String {
        format!("{}@{},{}", self.name, self.position.x, self.position.y)
    }

    fn label(&self, index: usize) -> String {
        let name = if self.name.is_empty() {
            format!("Screen {}", index + 1)
        } else {
            self.name.clone()
        };
        format!("{name} ({}×{})", self.size.width, self.size.height)
    }

    fn area(&self) -> u64 {
        u64::from(self.size.width) * u64::from(self.size.height)
    }
}

/// The index of the chosen screen; the largest when none is chosen or the chosen one is gone.
fn choose_screen(screens: &[ScreenInfo], chosen_key: Option<&str>) -> Option<usize> {
    chosen_key
        .and_then(|key| screens.iter().position(|screen| screen.key() == key))
        .or_else(|| {
            // The first of equally large screens, so the choice doesn't flip between them.
            screens
                .iter()
                .enumerate()
                .rev()
                .max_by_key(|(_, screen)| screen.area())
                .map(|(index, _)| index)
        })
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenOption {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySettings {
    pub is_enabled: bool,
    pub corner: OverlayCorner,
    /// The chosen screen's key; none means the largest.
    pub screen: Option<String>,
    pub screens: Vec<ScreenOption>,
    /// Why the overlay may not show above a full-screen game, when it may not.
    pub placement_note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverlayShown {
    preview_matchup: Option<String>,
}

struct Preview {
    until: Instant,
    matchup: Option<String>,
}

#[derive(Default)]
struct OverlayState {
    is_enabled: bool,
    corner: OverlayCorner,
    screen: Option<String>,
    is_in_game: bool,
    preview: Option<Preview>,
    /// Created the first time the overlay is turned on, then kept (hidden) for the session.
    window: Option<WebviewWindow>,
    is_shown: bool,
}

/// Shared by the overlay commands and the live poller.
pub struct Overlay {
    app: AppHandle,
    state: Mutex<OverlayState>,
    /// Held while the window is built, so two quick changes can't build it twice. Never taken on the
    /// main thread after setup: building waits for the main thread.
    window_creation: Mutex<()>,
    #[cfg(target_os = "linux")]
    layer_shell: Option<linux::LayerShell>,
    placement_note: Option<String>,
}

impl Overlay {
    /// Runs on the main thread, in the app's setup.
    pub fn start(app: &AppHandle, store: &Store) -> StoreResult<Arc<Self>> {
        let is_enabled = store
            .setting(ENABLED_SETTING)?
            .is_some_and(|value| value == "true");
        let corner = OverlayCorner::from_setting(store.setting(CORNER_SETTING)?.as_deref());
        let screen = store
            .setting(SCREEN_SETTING)?
            .filter(|key| !key.is_empty());
        #[cfg(target_os = "linux")]
        let (layer_shell, placement_note) = load_layer_shell();
        #[cfg(not(target_os = "linux"))]
        let placement_note = Some(WINDOWED_ONLY_NOTE.to_string());
        let overlay = Arc::new(Self {
            app: app.clone(),
            state: Mutex::new(OverlayState {
                is_enabled,
                corner,
                screen,
                ..OverlayState::default()
            }),
            window_creation: Mutex::new(()),
            #[cfg(target_os = "linux")]
            layer_shell,
            placement_note,
        });
        if is_enabled && let Err(error) = overlay.ensure_window() {
            eprintln!("could not create the overlay window: {error}");
        }
        Ok(overlay)
    }

    pub fn settings(&self) -> OverlaySettings {
        let screens = match self.app.available_monitors() {
            Ok(monitors) => monitors.iter().map(screen_info).collect(),
            Err(error) => {
                eprintln!("could not list the screens: {error}");
                Vec::new()
            }
        };
        let state = self.lock();
        OverlaySettings {
            is_enabled: state.is_enabled,
            corner: state.corner,
            screen: state.screen.clone(),
            screens: screens
                .iter()
                .enumerate()
                .map(|(index, screen)| ScreenOption {
                    key: screen.key(),
                    label: screen.label(index),
                })
                .collect(),
            placement_note: self.placement_note.clone(),
        }
    }

    /// Whether a game (not a replay) is loading or being played; called on every live poll.
    pub fn set_in_game(&self, is_in_game: bool) {
        {
            let mut state = self.lock();
            if state.is_in_game == is_in_game {
                return;
            }
            state.is_in_game = is_in_game;
        }
        self.apply();
    }

    fn change(
        self: &Arc<Self>,
        is_enabled: bool,
        corner: OverlayCorner,
        screen: Option<String>,
    ) -> tauri::Result<()> {
        let moved_window = {
            let mut state = self.lock();
            let has_moved = state.corner != corner || state.screen != screen;
            state.is_enabled = is_enabled;
            state.corner = corner;
            state.screen = screen.clone();
            state.window.clone().filter(|_| has_moved)
        };
        if is_enabled {
            self.ensure_window()?;
        }
        if let Some(window) = moved_window {
            self.place(window, Placement { corner, screen }, false)?;
        }
        self.apply();
        Ok(())
    }

    /// Shows the overlay for a few seconds, outside a game too, so its corner can be checked.
    fn preview(self: &Arc<Self>, matchup: Option<String>) {
        self.lock().preview = Some(Preview {
            until: Instant::now() + PREVIEW_DURATION,
            matchup,
        });
        self.apply();
        let overlay = Arc::clone(self);
        std::thread::spawn(move || {
            std::thread::sleep(PREVIEW_DURATION);
            overlay.apply();
        });
    }

    fn ensure_window(self: &Arc<Self>) -> tauri::Result<()> {
        let _creating = self
            .window_creation
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if self.lock().window.is_some() {
            return Ok(());
        }
        let window = build_window(&self.app)?;
        let placement = {
            let mut state = self.lock();
            state.window = Some(window.clone());
            Placement {
                corner: state.corner,
                screen: state.screen.clone(),
            }
        };
        self.place(window, placement, true)?;
        // A game may already be on.
        self.apply();
        Ok(())
    }

    /// Puts the window on its screen and in its corner; a new one first goes on the overlay layer
    /// where possible.
    fn place(
        self: &Arc<Self>,
        window: WebviewWindow,
        placement: Placement,
        is_new: bool,
    ) -> tauri::Result<()> {
        #[cfg(target_os = "linux")]
        if self.layer_shell.is_some() {
            let overlay = Arc::clone(self);
            // GTK calls belong on the main thread; showing goes through the same queue, so the
            // window is on the layer before it first appears.
            return self
                .app
                .run_on_main_thread(move || overlay.place_on_layer(&window, &placement, is_new));
        }
        let _ = is_new;
        move_to_corner(&window, &placement)
    }

    #[cfg(target_os = "linux")]
    fn place_on_layer(&self, window: &WebviewWindow, placement: &Placement, is_new: bool) {
        let (Some(layer_shell), Ok(gtk_window)) = (&self.layer_shell, window.gtk_window()) else {
            eprintln!("the overlay window has no GTK window");
            return;
        };
        if is_new {
            layer_shell.attach(&gtk_window, placement.corner, EDGE_MARGIN);
        } else {
            layer_shell.set_corner(&gtk_window, placement.corner);
        }
        let monitors = linux::monitors(&gtk_window);
        let screens: Vec<ScreenInfo> = monitors.iter().map(linux::screen_info).collect();
        let monitor = choose_screen(&screens, placement.screen.as_deref()).map(|i| &monitors[i]);
        layer_shell.set_monitor(&gtk_window, monitor);
    }

    /// Shows or hides the window to match the state.
    fn apply(&self) {
        let (window, should_show, preview_matchup) = {
            let mut state = self.lock();
            let is_previewing = state
                .preview
                .as_ref()
                .is_some_and(|preview| preview.until > Instant::now());
            let should_show = state.is_enabled && (state.is_in_game || is_previewing);
            let Some(window) = state.window.clone() else {
                return;
            };
            if should_show == state.is_shown {
                return;
            }
            state.is_shown = should_show;
            let preview_matchup = match (&state.preview, state.is_in_game) {
                (Some(preview), false) => preview.matchup.clone(),
                _ => None,
            };
            (window, should_show, preview_matchup)
        };
        if should_show
            && let Err(error) = self.app.emit_to(
                OVERLAY_LABEL,
                OVERLAY_SHOWN_EVENT,
                OverlayShown { preview_matchup },
            )
        {
            eprintln!("failed to notify the overlay: {error}");
        }
        let shown = self.app.run_on_main_thread(move || {
            if let Err(error) = set_shown(&window, should_show) {
                eprintln!("could not show or hide the overlay: {error}");
            }
        });
        if let Err(error) = shown {
            eprintln!("could not show or hide the overlay: {error}");
        }
    }

    fn lock(&self) -> MutexGuard<'_, OverlayState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

#[cfg(target_os = "linux")]
fn load_layer_shell() -> (Option<linux::LayerShell>, Option<String>) {
    match linux::LayerShell::load() {
        Ok(layer_shell) if layer_shell.is_supported() => (Some(layer_shell), None),
        Ok(_) => (
            None,
            Some(
                "This desktop can't put windows above full-screen games (no layer-shell support), \
                 so the overlay may be hidden behind the game."
                    .to_string(),
            ),
        ),
        Err(error) => (
            None,
            Some(format!(
                "Install gtk-layer-shell for the overlay to show above a full-screen game ({error})."
            )),
        ),
    }
}

fn build_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, OVERLAY_LABEL, WebviewUrl::App("index.html".into()))
        .title("SC2 Helper overlay")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .visible(false)
        .build()
}

fn set_shown(window: &WebviewWindow, should_show: bool) -> tauri::Result<()> {
    if !should_show {
        return window.hide();
    }
    window.show()?;
    // Clicks go through to the game. Only once shown: on Linux this needs the realised GTK window.
    window.set_ignore_cursor_events(true)
}

/// Where the window goes: which screen, and which corner of it.
struct Placement {
    corner: OverlayCorner,
    screen: Option<String>,
}

fn screen_info(monitor: &tauri::Monitor) -> ScreenInfo {
    ScreenInfo {
        name: monitor.name().cloned().unwrap_or_default(),
        position: *monitor.position(),
        size: *monitor.size(),
    }
}

/// Where layer shell isn't available: a corner of the chosen screen, moved to directly.
fn move_to_corner(window: &WebviewWindow, placement: &Placement) -> tauri::Result<()> {
    let monitors = window.available_monitors()?;
    let screens: Vec<ScreenInfo> = monitors.iter().map(screen_info).collect();
    let Some(monitor) =
        choose_screen(&screens, placement.screen.as_deref()).map(|index| &monitors[index])
    else {
        return Ok(());
    };
    let position = corner_position(
        *monitor.position(),
        *monitor.size(),
        window.outer_size()?,
        monitor.scale_factor(),
        placement.corner,
    );
    window.set_position(position)
}

fn corner_position(
    monitor_origin: PhysicalPosition<i32>,
    monitor_size: PhysicalSize<u32>,
    window_size: PhysicalSize<u32>,
    scale_factor: f64,
    corner: OverlayCorner,
) -> PhysicalPosition<i32> {
    let margin = (f64::from(EDGE_MARGIN) * scale_factor).round() as i32;
    let free_width = monitor_size.width.saturating_sub(window_size.width) as i32;
    let free_height = monitor_size.height.saturating_sub(window_size.height) as i32;
    let x = if corner.is_left() {
        margin
    } else {
        free_width - margin
    };
    let y = if corner.is_top() {
        margin
    } else {
        free_height - margin
    };
    PhysicalPosition::new(monitor_origin.x + x, monitor_origin.y + y)
}

fn save_settings(
    store: &Store,
    is_enabled: bool,
    corner: OverlayCorner,
    screen: Option<&str>,
) -> StoreResult<()> {
    let enabled = if is_enabled { "true" } else { "false" };
    store
        .set_setting(ENABLED_SETTING, enabled)
        .and_then(|()| store.set_setting(CORNER_SETTING, corner.to_setting()))
        // Empty means the largest screen.
        .and_then(|()| store.set_setting(SCREEN_SETTING, screen.unwrap_or("")))
}

/// Async: listing the screens waits for the main thread.
#[tauri::command]
pub async fn overlay_settings(overlay: State<'_, Arc<Overlay>>) -> Result<OverlaySettings, String> {
    Ok(overlay.settings())
}

/// Async: building a window in a synchronous command deadlocks on Windows.
#[tauri::command]
pub async fn set_overlay_settings(
    library: State<'_, Library>,
    overlay: State<'_, Arc<Overlay>>,
    is_enabled: bool,
    corner: OverlayCorner,
    screen: Option<String>,
) -> Result<OverlaySettings, String> {
    let screen = screen.filter(|key| !key.is_empty());
    {
        let store = library.store.lock().map_err(|error| error.to_string())?;
        save_settings(&store, is_enabled, corner, screen.as_deref())
            .map_err(|error| error.to_string())?;
    }
    overlay
        .change(is_enabled, corner, screen)
        .map_err(|error| error.to_string())?;
    Ok(overlay.settings())
}

#[tauri::command]
pub fn preview_overlay(overlay: State<'_, Arc<Overlay>>, matchup: Option<String>) {
    overlay.preview(matchup);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_setting_round_trips_and_defaults_to_top_right() {
        for corner in [
            OverlayCorner::TopLeft,
            OverlayCorner::TopRight,
            OverlayCorner::BottomLeft,
            OverlayCorner::BottomRight,
        ] {
            assert_eq!(
                OverlayCorner::from_setting(Some(corner.to_setting())),
                corner
            );
        }
        assert_eq!(OverlayCorner::from_setting(None), OverlayCorner::TopRight);
        assert_eq!(
            OverlayCorner::from_setting(Some("middle")),
            OverlayCorner::TopRight
        );
    }

    fn screen(name: &str, x: i32, width: u32, height: u32) -> ScreenInfo {
        ScreenInfo {
            name: name.to_string(),
            position: PhysicalPosition::new(x, 0),
            size: PhysicalSize::new(width, height),
        }
    }

    #[test]
    fn choose_screen_prefers_the_chosen_one_else_the_largest() {
        let screens = [
            screen("side", 0, 1920, 1080),
            screen("wide", 1920, 3440, 1440),
        ];
        assert_eq!(choose_screen(&screens, None), Some(1));
        assert_eq!(choose_screen(&screens, Some("side@0,0")), Some(0));
        assert_eq!(choose_screen(&screens, Some("gone@0,0")), Some(1));
        assert_eq!(choose_screen(&[], None), None);
    }

    #[test]
    fn choose_screen_takes_the_first_of_equal_screens() {
        let screens = [screen("a", 0, 2560, 1440), screen("a", 2560, 2560, 1440)];
        assert_eq!(choose_screen(&screens, None), Some(0));
        assert_eq!(choose_screen(&screens, Some("a@2560,0")), Some(1));
    }

    #[test]
    fn corner_position_keeps_the_margin_on_an_offset_scaled_monitor() {
        let origin = PhysicalPosition::new(2560, 0);
        let monitor = PhysicalSize::new(3440, 1440);
        let window = PhysicalSize::new(800, 480);
        let at = |corner| corner_position(origin, monitor, window, 2.0, corner);
        assert_eq!(
            at(OverlayCorner::TopLeft),
            PhysicalPosition::new(2560 + 32, 32)
        );
        assert_eq!(
            at(OverlayCorner::BottomRight),
            PhysicalPosition::new(2560 + 3440 - 800 - 32, 1440 - 480 - 32)
        );
    }
}
