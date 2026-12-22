//! Status overlay: a small layered, topmost, non-activating popup on its own UI thread, drawn by
//! `overlay_draw`. Other threads hand it state through a mutex and a coalesced `WM_APP + 1`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use opit_core::config::OverlayPosition;
use windows::Win32::Foundation::{
    COLORREF, ERROR_CLASS_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, COLOR_WINDOW, COLOR_WINDOWTEXT, GetMonitorInfoW, GetSysColor,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow, SYS_COLOR_INDEX,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetMessageW,
    GetWindowLongPtrW, HWND_TOPMOST, IDC_ARROW, IDC_HAND, KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, PostMessageW,
    PostQuitMessage, RegisterClassW, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SW_HIDE, SW_SHOWNOACTIVATE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursor, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, SystemParametersInfoW, TranslateMessage, ULW_ALPHA,
    UpdateLayeredWindow, WINDOW_EX_STYLE, WM_APP, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_SETCURSOR, WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGED, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, PCWSTR, w};

use super::call_guarded;
use super::overlay_draw::{self as drawing, Fonts, Frame, Picture, SHADOW};
use super::spelling;
use crate::platform::overlay::{Fade, Palette, Rgb, SAMPLE_MS, SLIDE, Waveform, overlay_rect_sized, slide_offset};
pub use crate::platform::overlay::{RectI, overlay_height, overlay_rect, scale};
use crate::platform::{Overlay, OverlaySink, OverlayView, PastedText, Tone};

/// Posted by other threads when `Pending` has something new.
const WM_APP_UPDATE: u32 = WM_APP + 1;
const HIDE_TIMER: usize = 1;
const RECORDING_TIMER: usize = 2;
const SPIN_TIMER: usize = 3;
const FADE_TIMER: usize = 4;
/// Frame time while the panel appears or disappears.
const FADE_MS: u32 = 10;
/// Frame time and length of one turn of the progress ring.
const SPIN_MS: u32 = 40;
const SPIN_TURN_MS: u128 = 1100;
const CLASS_NAME: PCWSTR = w!("OpitOverlayWindow");

fn system_palette() -> Palette {
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    // SAFETY: initialized structure and matching size, queried only on the overlay thread.
    let high_contrast = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            contrast.cbSize,
            Some((&mut contrast as *mut HIGHCONTRASTW).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && contrast.dwFlags.0 & HCF_HIGHCONTRASTON.0 != 0
    };
    let light = windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_u32("AppsUseLightTheme"))
        .unwrap_or(1)
        != 0;
    Palette::select(light, high_contrast.then(|| (system_color(COLOR_WINDOW), system_color(COLOR_WINDOWTEXT))))
}

fn system_color(index: SYS_COLOR_INDEX) -> Rgb {
    // SAFETY: reading a system palette entry.
    let [r, g, b, _] = unsafe { GetSysColor(index) }.to_le_bytes();
    (r, g, b)
}

/// "Show animations in Windows"; without it the progress ring stands still and the panel appears at once.
fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    // SAFETY: the out-pointer is a BOOL, as this action expects.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    enabled.as_bool()
}

impl From<RECT> for RectI {
    fn from(r: RECT) -> Self {
        Self { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

/// State handed from other threads to the window thread. Latest write wins.
#[derive(Default)]
struct Pending {
    /// Some(Some(view)) = show, Some(None) = hide.
    view: Option<Option<OverlayView>>,
    position: Option<OverlayPosition>,
    /// Misspelled words of a pasted text, found after it was shown.
    misspelled: Option<(PastedText, Vec<String>)>,
    /// A WM_APP_UPDATE is already queued; do not post another (keeps level updates coalesced).
    posted: bool,
}

#[derive(Default)]
struct Shared {
    pending: Mutex<Pending>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Pending> {
        self.pending.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn update(&self, hwnd: HWND, f: impl FnOnce(&mut Pending)) {
        let mut pending = self.lock();
        f(&mut pending);
        if !pending.posted {
            // SAFETY: plain FFI call; posting to a destroyed window just fails.
            pending.posted = unsafe { PostMessageW(Some(hwnd), WM_APP_UPDATE, WPARAM(0), LPARAM(0)) }.is_ok();
        }
    }
}

/// Win32 overlay window. Cheap to call from any thread; all drawing happens on its own thread.
///
/// The sink is called on the overlay's UI thread when the button is clicked; it must not
/// block (use a non-blocking channel send).
pub struct WinOverlay {
    /// Raw HWND (HWND itself is not Send).
    hwnd: isize,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl WinOverlay {
    /// Starts the overlay thread and waits until its window exists. The overlay starts hidden.
    pub fn new(position: OverlayPosition, sink: OverlaySink) -> Result<WinOverlay, String> {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::sync_channel(1);
        let thread_shared = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("opit-overlay".into())
            .spawn(move || window_thread(position, sink, thread_shared, tx))
            .map_err(|e| format!("could not start the overlay thread: {e}"))?;
        match rx.recv() {
            Ok(Ok(hwnd)) => Ok(WinOverlay { hwnd, shared, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("the overlay thread exited unexpectedly".into())
            }
        }
    }

    fn hwnd(&self) -> HWND {
        HWND(self.hwnd as *mut _)
    }

    fn update(&self, f: impl FnOnce(&mut Pending)) {
        self.shared.update(self.hwnd(), f);
    }
}

impl Overlay for WinOverlay {
    fn show(&self, view: OverlayView) {
        self.update(|p| p.view = Some(Some(view)));
    }

    fn hide(&self) {
        self.update(|p| p.view = Some(None));
    }

    fn set_position(&self, position: OverlayPosition) {
        self.update(|p| p.position = Some(position));
    }
}

impl Drop for WinOverlay {
    fn drop(&mut self) {
        // WM_CLOSE -> DestroyWindow (DefWindowProc) -> WM_DESTROY -> PostQuitMessage.
        // SAFETY: plain FFI call.
        let posted = unsafe { PostMessageW(Some(self.hwnd()), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok();
        if let Some(thread) = self.thread.take()
            && (posted || thread.is_finished())
        {
            let _ = thread.join();
        }
    }
}

// ---------- window thread ----------

struct WinState {
    shared: Arc<Shared>,
    sink: OverlaySink,
    /// The view on screen; None = hidden or disappearing.
    view: Option<OverlayView>,
    /// Words of the view's pasted text to underline.
    misspelled: Vec<String>,
    /// The last drawing, kept while the window is visible: a fade only moves and blends it.
    picture: Option<Rc<Picture>>,
    fade: Fade,
    position: OverlayPosition,
    /// Work area and scale of the monitor the overlay was opened on.
    work: RectI,
    dpi: u32,
    fonts: Option<Rc<Fonts>>,
    clickable: bool,
    waveform: Waveform,
    palette: Palette,
    animate: bool,
    spin_since: Instant,
}

thread_local! {
    static WIN: RefCell<Option<WinState>> = const { RefCell::new(None) };
}

/// Runs `f` on the window state. Returns None if there is no state or it is already borrowed
/// (re-entrant window messages), so a nested call can never panic.
fn with_state<R>(f: impl FnOnce(&mut WinState) -> R) -> Option<R> {
    WIN.with(|cell| cell.try_borrow_mut().ok().and_then(|mut guard| guard.as_mut().map(f)))
}

fn window_thread(
    position: OverlayPosition,
    sink: OverlaySink,
    shared: Arc<Shared>,
    ready: SyncSender<Result<isize, String>>,
) {
    // SAFETY: FFI calls with valid arguments; the class name and title are static strings.
    let hwnd = unsafe {
        // Physical-pixel coordinates regardless of the process manifest.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance: HINSTANCE = match GetModuleHandleW(PCWSTR::null()) {
            Ok(m) => m.into(),
            Err(e) => {
                let _ = ready.send(Err(format!("GetModuleHandleW failed: {}", e.message())));
                return;
            }
        };
        let class = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            let _ = ready.send(Err(format!("RegisterClassW failed: {}", windows::core::Error::from_thread())));
            return;
        }
        let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        match CreateWindowExW(ex, CLASS_NAME, w!("Opit"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None) {
            Ok(h) => h,
            Err(e) => {
                let _ = ready.send(Err(format!("CreateWindowExW failed: {}", e.message())));
                return;
            }
        }
    };
    WIN.set(Some(WinState {
        shared,
        sink,
        view: None,
        misspelled: Vec::new(),
        picture: None,
        fade: Fade::hidden(Instant::now()),
        position,
        work: RectI::default(),
        dpi: 96,
        fonts: None,
        clickable: false,
        waveform: Waveform::default(),
        palette: system_palette(),
        animate: animations_enabled(),
        spin_since: Instant::now(),
    }));
    let _ = ready.send(Ok(hwnd.0 as isize));

    // SAFETY: standard message loop; `msg` outlives every call.
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    WIN.set(None); // drops fonts
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_APP_UPDATE => {
            apply_pending(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == HIDE_TIMER => {
            leave(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == FADE_TIMER => {
            fade_step(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == RECORDING_TIMER => {
            with_state(|s| {
                if let Some(view) = &s.view {
                    s.waveform.tick(view.recording.as_ref(), view.level);
                }
            });
            render(hwnd);
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == SPIN_TIMER => {
            render(hwnd);
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
            refresh_palette(hwnd);
            LRESULT(0)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR if with_state(|s| s.clickable) == Some(true) => {
            // SAFETY: plain FFI calls with a system cursor id.
            unsafe { SetCursor(LoadCursorW(None, IDC_HAND).ok()) };
            LRESULT(1)
        }
        WM_LBUTTONUP => {
            // The shadow around the panel belongs to the window but is not a click target.
            let (x, y) = (i32::from(lparam.0 as i16), i32::from((lparam.0 >> 16) as i16));
            let mut client = RECT::default();
            // SAFETY: our own window and a valid out-pointer.
            let _ = unsafe { GetClientRect(hwnd, &mut client) };
            let clicked = with_state(|s| {
                let margin = scale(SHADOW, s.dpi);
                let inside =
                    (margin..client.right - margin).contains(&x) && (margin..client.bottom - margin).contains(&y);
                if !inside {
                    return None;
                }
                let action = s.view.as_ref()?.button.as_ref()?.action;
                Some((action, Arc::clone(&s.sink)))
            })
            .flatten();
            if let Some((action, sink)) = clicked {
                leave(hwnd);
                call_guarded(|| sink(action));
            }
            LRESULT(0)
        }
        // Recompute physical dimensions and font metrics on the target monitor.
        WM_DPICHANGED => {
            if with_state(|s| s.view.is_some()) == Some(true) {
                locate();
                render(hwnd);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: plain FFI call on the window's own thread.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling with the unchanged arguments.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// Drains `Pending` and applies it. No state borrow is held across calls that can re-enter
/// the window procedure (SetWindowPos, ShowWindow, SetWindowLongPtrW, UpdateLayeredWindow).
fn apply_pending(hwnd: HWND) {
    let Some(shared) = with_state(|s| Arc::clone(&s.shared)) else {
        return;
    };
    let (view, position, misspelled) = {
        let mut p = shared.lock();
        p.posted = false;
        (p.view.take(), p.position.take(), p.misspelled.take())
    };
    let moved = position.and_then(|pos| {
        with_state(|s| {
            let changed = s.position != pos;
            s.position = pos;
            changed
        })
    }) == Some(true);
    match view {
        Some(Some(view)) => show_view(hwnd, view, moved),
        Some(None) => leave(hwnd),
        None if moved && with_state(|s| s.view.is_some()) == Some(true) => {
            locate();
            render(hwnd);
        }
        None => {}
    }
    if let Some((text, words)) = misspelled
        && with_state(|s| {
            let current = s.view.as_ref().is_some_and(|view| view.pasted.as_ref() == Some(&text));
            if current {
                s.misspelled = words;
            }
            current
        }) == Some(true)
    {
        render(hwnd);
    }
}

/// Looks up the pasted text off the window thread, so the panel appears without waiting for it.
fn check_spelling(hwnd: HWND, pasted: PastedText) {
    let Some(shared) = with_state(|s| Arc::clone(&s.shared)) else { return };
    let hwnd = hwnd.0 as isize;
    let _ = thread::Builder::new().name("opit-spelling".into()).spawn(move || {
        let words = spelling::unknown_words(&pasted.text, &pasted.language, &pasted.terms);
        if !words.is_empty() {
            shared.update(HWND(hwnd as *mut _), |p| p.misspelled = Some((pasted, words)));
        }
    });
}

fn show_view(hwnd: HWND, view: OverlayView, force_place: bool) {
    let has_button = view.button.is_some();
    let hide_after = view.hide_after;
    let recording_session = view.recording.as_ref().map(|r| r.session);
    let spins = |v: &OverlayView| v.tone == Tone::Busy && v.level.is_none();
    let spinning = spins(&view);
    let pasted = view.pasted.clone();
    let Some((previous, animate)) = with_state(|s| {
        s.waveform.set_recording(view.recording.as_ref());
        s.misspelled.clear();
        (s.view.replace(view), s.animate)
    }) else {
        return;
    };
    // SAFETY: timer calls on our own window.
    unsafe {
        let previous_session = previous.as_ref().and_then(|v| v.recording.as_ref()).map(|r| r.session);
        if recording_session.is_none() {
            let _ = KillTimer(Some(hwnd), RECORDING_TIMER);
        } else if previous_session != recording_session {
            SetTimer(Some(hwnd), RECORDING_TIMER, SAMPLE_MS, None);
        }
        if !spinning || !animate {
            let _ = KillTimer(Some(hwnd), SPIN_TIMER);
        } else if !previous.as_ref().is_some_and(spins) {
            with_state(|s| s.spin_since = Instant::now());
            SetTimer(Some(hwnd), SPIN_TIMER, SPIN_MS, None);
        }
        match hide_after {
            Some(d) => {
                let ms = u32::try_from(d.as_millis()).unwrap_or(u32::MAX).max(1);
                SetTimer(Some(hwnd), HIDE_TIMER, ms, None);
            }
            None => {
                let _ = KillTimer(Some(hwnd), HIDE_TIMER);
            }
        }
    }
    set_clickable(hwnd, has_button);
    if previous.is_none() || force_place {
        locate();
    }
    if previous.is_none() {
        with_state(|s| s.fade.head(true, animate, Instant::now()));
        if animate {
            // SAFETY: timer call on our own window.
            unsafe { SetTimer(Some(hwnd), FADE_TIMER, FADE_MS, None) };
        }
    }
    render(hwnd);
    if previous.is_none() {
        // SAFETY: plain FFI calls on our own window; its first picture is already set.
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    if let Some(pasted) = pasted {
        check_spelling(hwnd, pasted);
    }
}

/// Ends the current view. The last picture fades out; it no longer takes clicks.
fn leave(hwnd: HWND) {
    let animate = with_state(|s| {
        s.view = None;
        s.waveform.clear();
        let animate = s.animate && s.picture.is_some();
        s.fade.head(false, animate, Instant::now());
        animate
    }) == Some(true);
    // SAFETY: timer calls on our own window.
    unsafe {
        let _ = KillTimer(Some(hwnd), HIDE_TIMER);
        let _ = KillTimer(Some(hwnd), RECORDING_TIMER);
        let _ = KillTimer(Some(hwnd), SPIN_TIMER);
    }
    set_clickable(hwnd, false);
    // SAFETY: timer call on our own window.
    if animate && unsafe { SetTimer(Some(hwnd), FADE_TIMER, FADE_MS, None) } != 0 {
        return;
    }
    hide_now(hwnd);
}

/// One frame of appearing or disappearing.
fn fade_step(hwnd: HWND) {
    let now = Instant::now();
    let Some((done, leaving)) = with_state(|s| (s.fade.done(now), s.view.is_none())) else { return };
    if done && leaving {
        hide_now(hwnd);
        return;
    }
    if done {
        // SAFETY: timer call on our own window.
        let _ = unsafe { KillTimer(Some(hwnd), FADE_TIMER) };
    }
    present(hwnd);
}

fn hide_now(hwnd: HWND) {
    // SAFETY: plain FFI calls on our own window.
    unsafe {
        let _ = KillTimer(Some(hwnd), FADE_TIMER);
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
    with_state(|s| s.picture = None);
}

fn refresh_palette(hwnd: HWND) {
    let (palette, animate) = (system_palette(), animations_enabled());
    with_state(|s| {
        s.palette = palette;
        s.animate = animate;
    });
    render(hwnd);
}

/// Toggles WS_EX_TRANSPARENT: click-through unless the view has a button.
fn set_clickable(hwnd: HWND, clickable: bool) {
    if with_state(|s| std::mem::replace(&mut s.clickable, clickable)) == Some(clickable) {
        return;
    }
    // SAFETY: reading/writing our own window's extended style.
    unsafe {
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let ex = if clickable { WINDOW_EX_STYLE(ex.0 & !WS_EX_TRANSPARENT.0) } else { ex | WS_EX_TRANSPARENT };
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex.0 as isize);
    }
}

/// Remembers the work area and scale of the foreground window's monitor.
fn locate() {
    // SAFETY: FFI calls with valid out-pointers.
    unsafe {
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let (mut dpi_x, mut dpi_y) = (96, 96);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            dpi_x = 96;
        }
        with_state(|s| {
            s.work = info.rcWork.into();
            s.dpi = dpi_x;
        });
    }
}

/// Draws the current view and puts it on screen. Does nothing while hidden or disappearing.
fn render(hwnd: HWND) {
    let snapshot = with_state(|s| {
        let view = s.view.clone()?;
        let fonts = match &s.fonts {
            Some(fonts) if fonts.dpi == s.dpi => Rc::clone(fonts),
            _ => Rc::clone(s.fonts.insert(Rc::new(Fonts::new(s.dpi)))),
        };
        let turn = (s.spin_since.elapsed().as_millis() % SPIN_TURN_MS) as f32 / SPIN_TURN_MS as f32;
        let frame = Frame {
            view,
            waveform: s.waveform.iter().copied().collect(),
            palette: s.palette,
            spin: s.animate.then_some(turn),
            misspelled: s.misspelled.clone(),
        };
        Some((frame, fonts))
    })
    .flatten();
    let Some((frame, fonts)) = snapshot else { return };
    let Some(picture) = drawing::draw(&frame, &fonts) else { return };
    with_state(|s| s.picture = Some(Rc::new(picture)));
    present(hwnd);
}

/// Hands picture, size, position and opacity to the window in one step, so it neither flickers nor
/// shows a half-resized panel.
fn present(hwnd: HWND) {
    let snapshot =
        with_state(|s| Some((Rc::clone(s.picture.as_ref()?), s.work, s.position, s.dpi, s.fade.value(Instant::now()))))
            .flatten();
    let Some((picture, work, position, dpi, shown)) = snapshot else { return };
    let margin = scale(SHADOW, dpi);
    let (w, h) = (picture.width - 2 * margin, picture.height - 2 * margin);
    let panel = overlay_rect_sized(work, position, dpi, w, h);
    let (dx, dy) = slide_offset(position, scale(SLIDE, dpi), shown);
    let origin = POINT { x: panel.left - margin + dx, y: panel.top - margin + dy };
    let size = SIZE { cx: picture.width, cy: picture.height };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: (shown.clamp(0.0, 1.0) * 255.0).round() as u8,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    // SAFETY: the picture's DC and all pointed-to values outlive the call; no state borrow is held.
    unsafe {
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            Some(&origin),
            Some(&size),
            Some(picture.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::platform::{OverlayAction, OverlayButton};

    /// Creates the overlay, animates a Listening level for 1.5 s, shows an Error with a button
    /// for 1.5 s, hides and drops it.
    #[test]
    #[ignore = "opens a real window on the desktop"]
    fn overlay_smoke() {
        let clicks = Arc::new(Mutex::new(Vec::new()));
        let clicks2 = Arc::clone(&clicks);
        let overlay =
            WinOverlay::new(OverlayPosition::RightCenter, Arc::new(move |a| clicks2.lock().unwrap().push(a))).unwrap();
        for i in 0..30 {
            let level = ((i as f32) * 0.45).sin().abs();
            overlay.show(OverlayView {
                live_text: None,
                pasted: None,
                tone: Tone::Neutral,
                text: "Listening…".into(),
                detail: String::new(),
                level: Some(level),
                recording: None,
                button: None,
                hide_after: None,
            });
            thread::sleep(Duration::from_millis(50));
        }
        overlay.show(OverlayView {
            live_text: None,
            pasted: None,
            tone: Tone::Error,
            text: "The API key was rejected by the provider".into(),
            detail: String::new(),
            level: None,
            recording: None,
            button: Some(OverlayButton { action: OverlayAction::OpenSettings, label: "Open settings".into() }),
            hide_after: Some(Duration::from_secs(5)),
        });
        thread::sleep(Duration::from_millis(1500));
        overlay.set_position(OverlayPosition::BottomCenter);
        thread::sleep(Duration::from_millis(300));
        overlay.hide();
        thread::sleep(Duration::from_millis(100));
        drop(overlay);
        println!("clicks: {:?}", clicks.lock().unwrap());
    }

    /// hide_after hides on the window thread by itself.
    #[test]
    #[ignore = "opens a real window on the desktop"]
    fn overlay_auto_hide() {
        let overlay = WinOverlay::new(OverlayPosition::TopCenter, Arc::new(|_| {})).unwrap();
        overlay.show(OverlayView {
            live_text: None,
            pasted: None,
            tone: Tone::Success,
            text: "Pasted".into(),
            detail: String::new(),
            level: None,
            recording: None,
            button: None,
            hide_after: Some(Duration::from_millis(300)),
        });
        thread::sleep(Duration::from_millis(150));
        assert!(visible(&overlay));
        thread::sleep(Duration::from_millis(700));
        assert!(!visible(&overlay));
    }

    /// The window outlives a hide by its fade, and a show during that fade brings it back for good.
    #[test]
    #[ignore = "opens a real window on the desktop"]
    fn overlay_fades_and_returns() {
        if !animations_enabled() {
            return;
        }
        let overlay = WinOverlay::new(OverlayPosition::RightCenter, Arc::new(|_| {})).unwrap();
        let view = || OverlayView {
            live_text: None,
            pasted: None,
            tone: Tone::Success,
            text: "Pasted".into(),
            detail: String::new(),
            level: None,
            recording: None,
            button: None,
            hide_after: None,
        };
        overlay.show(view());
        thread::sleep(Duration::from_millis(400));
        overlay.hide();
        thread::sleep(Duration::from_millis(50));
        assert!(visible(&overlay));
        overlay.show(view());
        thread::sleep(Duration::from_millis(500));
        assert!(visible(&overlay));
        overlay.hide();
        thread::sleep(Duration::from_millis(400));
        assert!(!visible(&overlay));
    }

    fn visible(o: &WinOverlay) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        // SAFETY: plain FFI call.
        unsafe { IsWindowVisible(o.hwnd()) }.as_bool()
    }

    fn click_through(o: &WinOverlay) -> bool {
        // SAFETY: plain FFI call.
        let ex = unsafe { GetWindowLongPtrW(o.hwnd(), GWL_EXSTYLE) } as u32;
        ex & WS_EX_TRANSPARENT.0 != 0
    }

    /// A button makes the overlay clickable; a click (posted, so the real mouse is untouched)
    /// fires the action and hides; a view without a button is click-through again.
    #[test]
    #[ignore = "opens a real window on the desktop"]
    fn overlay_button_click() {
        // x = y = 60: inside the panel at every scale up to 400 %.
        let inside = LPARAM(60 << 16 | 60);
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let overlay = WinOverlay::new(
            OverlayPosition::BottomCenter,
            Arc::new(move |a| {
                let _ = tx.lock().unwrap().send(a);
            }),
        )
        .unwrap();
        let view = |button: Option<OverlayButton>| OverlayView {
            live_text: None,
            pasted: None,
            tone: Tone::Warning,
            text: "Nothing was heard".into(),
            detail: String::new(),
            level: None,
            recording: None,
            button,
            hide_after: None,
        };
        thread::sleep(Duration::from_millis(50));
        assert!(click_through(&overlay));
        overlay.show(view(Some(OverlayButton { action: OverlayAction::Retry, label: "Retry".into() })));
        thread::sleep(Duration::from_millis(150));
        assert!(visible(&overlay) && !click_through(&overlay));
        // The corner is only shadow.
        // SAFETY: plain FFI call.
        unsafe { PostMessageW(Some(overlay.hwnd()), WM_LBUTTONUP, WPARAM(0), LPARAM(0)) }.unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err() && visible(&overlay));
        // SAFETY: plain FFI call.
        unsafe { PostMessageW(Some(overlay.hwnd()), WM_LBUTTONUP, WPARAM(0), inside) }.unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(1)), Ok(OverlayAction::Retry));
        thread::sleep(Duration::from_millis(400));
        assert!(!visible(&overlay));
        overlay.show(view(None));
        thread::sleep(Duration::from_millis(150));
        assert!(visible(&overlay) && click_through(&overlay));
        // A click without a button does nothing.
        // SAFETY: plain FFI call.
        unsafe { PostMessageW(Some(overlay.hwnd()), WM_LBUTTONUP, WPARAM(0), inside) }.unwrap();
        thread::sleep(Duration::from_millis(100));
        assert!(visible(&overlay));
        assert!(rx.try_recv().is_err());
    }
}
