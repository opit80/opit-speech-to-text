//! Main window lifecycle. Closing the window destroys it (and its WebView); the app keeps
//! running in the tray and builds a fresh window when asked, where the last one was.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};
use tracing::warn;

use crate::events::NAVIGATE;

pub const MAIN_WINDOW: &str = "main";
const DEFAULT_SIZE: (f64, f64) = (900.0, 640.0);
const MIN_SIZE: (f64, f64) = (640.0, 480.0);

/// Where the main window was: the size without scaling, the position in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Placement {
    width: f64,
    height: f64,
    x: i32,
    y: i32,
    #[serde(default)]
    maximized: bool,
}

/// One monitor in screen pixels.
#[derive(Debug, Clone, Copy)]
struct Area {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    scale: f64,
}

impl Placement {
    /// The placement that still fits today's monitors, or `None` when its title bar would be off
    /// every one of them (a monitor was unplugged, for example).
    fn fit(self, monitors: &[Area]) -> Option<Self> {
        if !(self.width.is_finite() && self.height.is_finite()) {
            return None;
        }
        let area = monitors.iter().find(|m| {
            // The middle of the title bar is what the user needs to grab the window.
            let (x, y) = (f64::from(self.x) + self.width * m.scale / 2.0, f64::from(self.y) + 16.0 * m.scale);
            x >= f64::from(m.x)
                && x < f64::from(m.x) + f64::from(m.width)
                && y >= f64::from(m.y)
                && y < f64::from(m.y) + f64::from(m.height)
        })?;
        Some(Self {
            width: self.width.min(f64::from(area.width) / area.scale).max(MIN_SIZE.0),
            height: self.height.min(f64::from(area.height) / area.scale).max(MIN_SIZE.1),
            ..self
        })
    }
}

/// The last placement, read once at start-up and written when the window closes.
pub struct Remembered {
    path: PathBuf,
    last: Mutex<Option<Placement>>,
}

impl Remembered {
    /// A missing or unreadable file only means the default size, centred.
    pub fn load(path: &Path) -> Self {
        let last = std::fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self { path: path.to_path_buf(), last: Mutex::new(last) }
    }

    fn get(&self) -> Option<Placement> {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, placement: Placement) {
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Some(placement);
    }
}

fn measure(window: &WebviewWindow, last: Option<Placement>) -> Option<Placement> {
    // A minimized window reports a position far off the screen.
    if window.is_minimized().ok()? {
        return None;
    }
    if window.is_maximized().ok()? {
        // Keep the size to go back to; without one there is only the default.
        let normal = last.or_else(|| {
            let at = window.outer_position().ok()?;
            Some(Placement { width: DEFAULT_SIZE.0, height: DEFAULT_SIZE.1, x: at.x, y: at.y, maximized: true })
        })?;
        return Some(Placement { maximized: true, ..normal });
    }
    let size = window.inner_size().ok()?.to_logical::<f64>(window.scale_factor().ok()?);
    let at = window.outer_position().ok()?;
    Some(Placement { width: size.width, height: size.height, x: at.x, y: at.y, maximized: false })
}

/// Notes where the open window is. Returns the file write, to be run off the main thread;
/// `None` when no window is open or nothing changed.
pub fn remember(app: &AppHandle) -> Option<impl FnOnce() + Send + 'static> {
    let window = app.get_webview_window(MAIN_WINDOW)?;
    let state = app.try_state::<Remembered>()?;
    let last = state.get();
    let placement = measure(&window, last)?;
    if last == Some(placement) {
        return None;
    }
    state.set(placement);
    let path = state.path.clone();
    Some(move || {
        let written = serde_json::to_vec(&placement)
            .map_err(std::io::Error::other)
            .and_then(|bytes| std::fs::write(&path, bytes));
        if let Err(err) = written {
            warn!(error = %err, "could not save the window size");
        }
    })
}

/// Focuses the main window or creates it. `route` (e.g. `"settings"`) is sent to an open
/// window as a `navigate` event, or becomes the URL hash of a new one.
pub fn show_main(app: &AppHandle, route: Option<&str>) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        if let Some(route) = route {
            let _ = app.emit_to(MAIN_WINDOW, NAVIGATE, route);
        }
        return;
    }
    // Building a WebView2 window inside an event handler can deadlock on Windows, so the
    // build runs on its own thread (it posts to the event loop and waits there).
    let app = app.clone();
    let route = route.map(str::to_string);
    std::thread::spawn(move || {
        if let Err(err) = build(&app, route.as_deref()) {
            warn!(error = %err, "could not open the main window");
        }
    });
}

pub fn build(app: &AppHandle, route: Option<&str>) -> tauri::Result<WebviewWindow> {
    let url = match route {
        Some(route) => format!("index.html#/{route}"),
        None => "index.html".to_string(),
    };
    let monitors: Vec<Area> = app
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| Area {
            x: m.position().x,
            y: m.position().y,
            width: m.size().width,
            height: m.size().height,
            scale: m.scale_factor(),
        })
        .collect();
    let placement = app.try_state::<Remembered>().and_then(|state| state.get()).and_then(|last| last.fit(&monitors));
    let window = WebviewWindowBuilder::new(app, MAIN_WINDOW, WebviewUrl::App(url.into()))
        .title("Opit Speech to Text")
        .inner_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1)
        .min_inner_size(MIN_SIZE.0, MIN_SIZE.1)
        .center()
        // Placed before it is shown, so it never jumps.
        .visible(placement.is_none())
        .build()?;
    if let Some(placement) = placement {
        // The position first: it decides which monitor's scaling the size uses.
        let _ = window.set_position(PhysicalPosition::new(placement.x, placement.y));
        let _ = window.set_size(LogicalSize::new(placement.width, placement.height));
        if placement.maximized {
            let _ = window.maximize();
        }
        window.show()?;
        let _ = window.set_focus();
    }
    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Area = Area { x: 0, y: 0, width: 1920, height: 1080, scale: 1.0 };
    const LEFT: Area = Area { x: -2560, y: 0, width: 2560, height: 1440, scale: 1.25 };

    fn at(x: i32, y: i32) -> Placement {
        Placement { width: 1000.0, height: 700.0, x, y, maximized: false }
    }

    #[test]
    fn a_placement_on_a_connected_monitor_is_kept() {
        assert_eq!(at(100, 50).fit(&[MAIN]), Some(at(100, 50)));
        assert_eq!(at(-2000, 200).fit(&[MAIN, LEFT]), Some(at(-2000, 200)));
        // Snapped windows start a few pixels off the edge.
        assert_eq!(at(-8, 0).fit(&[MAIN]), Some(at(-8, 0)));
    }

    #[test]
    fn a_placement_nobody_could_reach_is_dropped() {
        assert_eq!(at(-2000, 200).fit(&[MAIN]), None, "its monitor is gone");
        assert_eq!(at(100, 1200).fit(&[MAIN]), None);
        assert_eq!(at(100, -400).fit(&[MAIN]), None);
        assert_eq!(at(100, 50).fit(&[]), None);
        assert_eq!(Placement { width: f64::NAN, ..at(0, 0) }.fit(&[MAIN]), None);
    }

    #[test]
    fn the_size_is_limited_to_the_monitor_and_the_smallest_window() {
        let big = Placement { width: 1900.0, height: 3000.0, ..at(0, 0) }.fit(&[MAIN]).unwrap();
        assert_eq!((big.width, big.height), (1900.0, 1080.0));
        let small = Placement { width: 10.0, height: 10.0, ..at(0, 0) }.fit(&[MAIN]).unwrap();
        assert_eq!((small.width, small.height), MIN_SIZE);
    }

    #[test]
    fn a_missing_or_damaged_file_means_the_default() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window.json");
        assert_eq!(Remembered::load(&path).get(), None);
        std::fs::write(&path, "{").unwrap();
        assert_eq!(Remembered::load(&path).get(), None);
        std::fs::write(&path, serde_json::to_vec(&at(5, 6)).unwrap()).unwrap();
        assert_eq!(Remembered::load(&path).get(), Some(at(5, 6)));
    }
}
