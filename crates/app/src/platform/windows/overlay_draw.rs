//! Layout and drawing of the status overlay. Shapes are anti-aliased in software, text is GDI,
//! and the result is a premultiplied BGRA bitmap for `UpdateLayeredWindow`.

use std::time::Instant;

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS, CreateCompatibleDC,
    CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DRAW_TEXT_FORMAT, DT_CENTER, DT_LEFT, DT_NOPREFIX,
    DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FW_NORMAL, FW_SEMIBOLD, GdiFlush,
    GetTextExtentPoint32W, HBITMAP, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows::core::w;

use crate::platform::overlay::{
    Palette, Rgb, WAVE_BARS, WIDTH, fit_line, fit_live, fit_status, fit_text, format_elapsed, scale, word_ranges,
};
use crate::platform::{OverlayView, Tone};

/// Logical (96-dpi) layout constants.
const MIN_WIDTH: i32 = 160;
const HEIGHT: i32 = 52;
const PAD: i32 = 16;
const ICON: i32 = 18;
const TEXT_LEFT: i32 = PAD + ICON + 12;
const LINE: i32 = 20;
const SMALL_LINE: i32 = 16;
const RADIUS: i32 = 12;
const BUTTON_HEIGHT: i32 = 28;
const BAR: i32 = 3;
const BAR_STEP: i32 = 6;
const BAR_MAX: i32 = 26;
const MIN_BARS: i32 = 10;
/// While live text is shown it takes the place of the status, in a wider and slightly taller panel.
const LIVE_WIDTH: i32 = 480;
const LIVE_HEIGHT: i32 = 60;
/// Longest detail below the clock.
const LIVE_DETAIL: i32 = 110;
/// The pasted text: lines below the status, and the room above and below both.
const PASTED_LINES: usize = 4;
const PASTED_PAD: i32 = 12;
/// Transparent room around the panel for its shadow.
pub(super) const SHADOW: i32 = 14;

pub(super) struct Fonts {
    pub dpi: u32,
    text: HFONT,
    strong: HFONT,
    small: HFONT,
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let make = |px: i32, weight: u32| {
            // SAFETY: plain FFI call with a static face name.
            unsafe {
                CreateFontW(
                    -scale(px, dpi),
                    0,
                    0,
                    0,
                    weight as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    // Not ClearType: its colour fringes do not survive a composited window.
                    ANTIALIASED_QUALITY,
                    0,
                    w!("Segoe UI"),
                )
            }
        };
        Self { dpi, text: make(14, FW_NORMAL.0), strong: make(14, FW_SEMIBOLD.0), small: make(12, FW_NORMAL.0) }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        // SAFETY: we created the fonts and they are not selected into any DC anymore.
        unsafe {
            for font in [self.text, self.strong, self.small] {
                let _ = DeleteObject(font.into());
            }
        }
    }
}

/// Everything one picture needs besides the fonts.
pub(super) struct Frame {
    pub view: OverlayView,
    pub waveform: Vec<f32>,
    pub palette: Palette,
    /// 0..1 turn of the progress ring; None draws it still.
    pub spin: Option<f32>,
    /// Words of the pasted text to underline.
    pub misspelled: Vec<String>,
}

/// A memory DC with a 32-bit top-down bitmap. Freed on drop.
pub(super) struct Picture {
    pub dc: HDC,
    /// Size including the shadow, physical pixels.
    pub width: i32,
    pub height: i32,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
}

impl Picture {
    fn new(width: i32, height: i32) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: valid header and out-pointer; on failure the DC is deleted again.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => {
                    let old = SelectObject(dc, bitmap.into());
                    Some(Self { dc, width, height, bitmap, old, bits: bits.cast() })
                }
                _ => {
                    let _ = DeleteDC(dc);
                    None
                }
            }
        }
    }

    /// BGRA rows, top to bottom.
    pub fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the bitmap owns width * height * 4 bytes until drop; pending GDI output is
        // flushed first and `&mut self` keeps this the only view of them.
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, self.width as usize * self.height as usize * 4)
        }
    }

    /// Blends `color` where the signed distance is negative; `alpha` is per pixel.
    fn shape(&mut self, area: Box2, color: Rgb, alpha: impl Fn(f32, f32) -> f32, distance: impl Fn(f32, f32) -> f32) {
        let (width, height) = (self.width, self.height);
        let left = (area.0 - 1.0).floor().max(0.0) as i32;
        let top = (area.1 - 1.0).floor().max(0.0) as i32;
        let right = ((area.2 + 1.0).ceil() as i32).min(width);
        let bottom = ((area.3 + 1.0).ceil() as i32).min(height);
        let pixels = self.pixels();
        for y in top..bottom {
            for x in left..right {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let cover = (0.5 - distance(px, py)).clamp(0.0, 1.0) * alpha(px, py);
                if cover > 0.0 {
                    mix(&mut pixels[((y * width + x) * 4) as usize..][..3], color, cover);
                }
            }
        }
    }

    fn rounded(&mut self, area: Box2, radius: f32, color: Rgb, alpha: f32) {
        self.shape(area, color, |_, _| alpha, |x, y| rounded_distance(area, radius, x, y));
    }

    fn circle(&mut self, (x, y): (f32, f32), radius: f32, color: Rgb, alpha: f32) {
        self.rounded((x - radius, y - radius, x + radius, y + radius), radius, color, alpha);
    }

    /// A line with round ends.
    fn line(&mut self, a: (f32, f32), b: (f32, f32), thickness: f32, color: Rgb) {
        let half = thickness / 2.0;
        let area = (a.0.min(b.0) - half, a.1.min(b.1) - half, a.0.max(b.0) + half, a.1.max(b.1) + half);
        self.shape(
            area,
            color,
            |_, _| 1.0,
            |x, y| {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let along = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(f32::EPSILON)).clamp(0.0, 1.0);
                (x - a.0 - along * dx).hypot(y - a.1 - along * dy) - half
            },
        );
    }

    /// The wavy line under a misspelled word.
    fn wave(&mut self, left: f32, right: f32, y: f32, k: f32, color: Rgb) {
        let (height, turn) = (1.1 * k, std::f32::consts::TAU / (4.5 * k));
        self.shape(
            (left, y - 2.0 * k, right, y + 2.0 * k),
            color,
            |x, _| if (left..=right).contains(&x) { 1.0 } else { 0.0 },
            |x, py| {
                let (sin, cos) = ((x - left) * turn).sin_cos();
                (py - y - height * sin).abs() / (height * turn * cos).hypot(1.0) - 0.55 * k
            },
        );
    }

    fn text(&mut self, value: &str, area: RECT, font: HFONT, color: Rgb, align: DRAW_TEXT_FORMAT) {
        let mut wide: Vec<u16> = value.encode_utf16().collect();
        let mut area = area;
        // SAFETY: the DC and font are alive; the previous font is restored.
        unsafe {
            let old = SelectObject(self.dc, font.into());
            SetBkMode(self.dc, TRANSPARENT);
            SetTextColor(self.dc, COLORREF(u32::from_le_bytes([color.0, color.1, color.2, 0])));
            DrawTextW(self.dc, &mut wide, &mut area, align | DT_NOPREFIX | DT_SINGLELINE | DT_VCENTER);
            SelectObject(self.dc, old);
        }
    }

    /// Cuts the panel out of the opaque drawing, then adds its outline and shadow.
    fn finish(&mut self, panel: Box2, radius: f32, border: Rgb, line: f32, shadow: Option<f32>) {
        let width = self.width as usize;
        for (index, pixel) in self.pixels().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = ((index % width) as f32 + 0.5, (index / width) as f32 + 0.5);
            let distance = rounded_distance(panel, radius, x, y);
            let cover = (0.5 - distance).clamp(0.0, 1.0);
            mix(&mut pixel[..3], border, (0.5 - ((distance + line / 2.0).abs() - line / 2.0)).clamp(0.0, 1.0));
            let shade = shadow.map_or(0.0, |reach| {
                let away = rounded_distance(panel, radius, x, y - reach * 0.2).max(0.0) / (reach * 0.8);
                0.3 * (1.0 - away).max(0.0).powi(2)
            });
            for channel in &mut pixel[..3] {
                *channel = (f32::from(*channel) * cover).round() as u8;
            }
            pixel[3] = ((cover + shade * (1.0 - cover)) * 255.0).round() as u8;
        }
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        // SAFETY: created together in `new`; the bitmap is deselected before it is deleted.
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Left, top, right, bottom.
type Box2 = (f32, f32, f32, f32);

fn rounded_distance(area: Box2, radius: f32, x: f32, y: f32) -> f32 {
    let dx = (x - (area.0 + area.2) / 2.0).abs() - (area.2 - area.0) / 2.0 + radius;
    let dy = (y - (area.1 + area.3) / 2.0).abs() - (area.3 - area.1) / 2.0 + radius;
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
}

/// Blends into a BGR pixel.
fn mix(pixel: &mut [u8], color: Rgb, alpha: f32) {
    for (channel, value) in pixel.iter_mut().zip([color.2, color.1, color.0]) {
        *channel = (f32::from(*channel) + (f32::from(value) - f32::from(*channel)) * alpha).round() as u8;
    }
}

fn blend(a: Rgb, b: Rgb, amount: f32) -> Rgb {
    let f = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * amount).round() as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

/// Text fitted to its place, and the panel size that follows from it (physical px, no shadow).
#[derive(Debug, PartialEq)]
pub(super) struct Layout {
    pub width: i32,
    pub height: i32,
    /// Status lines; a recording has one.
    pub lines: Vec<String>,
    pub detail: String,
    pub live: Vec<String>,
    pub pasted: Vec<String>,
    /// Number of waveform bars that fit beside the status.
    bars: i32,
    timer_width: i32,
    button_width: i32,
    /// The button has its own row below the text.
    stacked: bool,
}

fn measure(dc: HDC, font: HFONT, value: &str) -> i32 {
    let wide: Vec<u16> = value.encode_utf16().collect();
    let mut size = SIZE::default();
    // SAFETY: valid DC and font, the previous font is restored.
    unsafe {
        let old = SelectObject(dc, font.into());
        let _ = GetTextExtentPoint32W(dc, &wide, &mut size);
        SelectObject(dc, old);
    }
    size.cx
}

impl Layout {
    pub fn new(dc: HDC, view: &OverlayView, fonts: &Fonts) -> Self {
        let s = |v: i32| scale(v, fonts.dpi);
        let max = s(WIDTH);
        let lines = |text: String| text.lines().map(str::to_owned).collect::<Vec<_>>();
        if view.level.is_some() {
            // Room for minutes with two digits, so the panel does not jump at 10:00.
            let timer_width =
                view.recording.as_ref().map_or(0, |_| measure(dc, fonts.text, "00:00").max(s(36)) + s(14));
            // A pause needs its own words; the text returns when the recording goes on.
            let paused = view.recording.as_ref().is_some_and(|r| r.paused);
            if let Some(live) = view.live_text.as_deref().filter(|text| !paused && !text.trim().is_empty()) {
                let detail = fit_line(&view.detail, s(LIVE_DETAIL), |v| measure(dc, fonts.small, v));
                let side = timer_width.max(measure(dc, fonts.small, &detail) + s(14));
                let room = s(LIVE_WIDTH - TEXT_LEFT - 16 - (MIN_BARS * BAR_STEP - (BAR_STEP - BAR)) - PAD) - side;
                return Self {
                    // One size from the first word on, however long the text gets.
                    width: s(LIVE_WIDTH),
                    height: s(LIVE_HEIGHT),
                    lines: Vec::new(),
                    detail,
                    live: lines(fit_live(live, room, |v| measure(dc, fonts.text, v))),
                    pasted: Vec::new(),
                    bars: MIN_BARS,
                    timer_width: side,
                    button_width: 0,
                    stacked: false,
                };
            }
            let around = s(TEXT_LEFT + 16 + PAD) + timer_width;
            let room = (max - around - s(MIN_BARS * BAR_STEP)).max(0);
            let status = fit_line(&view.text, room, |v| measure(dc, fonts.strong, v));
            let detail = fit_line(&view.detail, room, |v| measure(dc, fonts.small, v));
            let text = measure(dc, fonts.strong, &status).max(measure(dc, fonts.small, &detail));
            let natural = around + text + s(WAVE_BARS as i32 * BAR_STEP - (BAR_STEP - BAR));
            let width = natural.min(max);
            Self {
                width,
                height: s(HEIGHT),
                lines: vec![status],
                detail,
                live: Vec::new(),
                pasted: Vec::new(),
                bars: ((width - around - text + s(BAR_STEP - BAR)) / s(BAR_STEP).max(1)).clamp(0, WAVE_BARS as i32),
                timer_width,
                button_width: 0,
                stacked: false,
            }
        } else {
            let room = max - s(TEXT_LEFT + PAD);
            let button_width =
                view.button.as_ref().map_or(0, |b| measure(dc, fonts.strong, &b.label) + s(24)).min(room);
            let text = view.status_line();
            let pasted = match &view.pasted {
                Some(pasted) if view.button.is_none() => {
                    fit_text(&pasted.text, room, PASTED_LINES, |v| measure(dc, fonts.text, v))
                }
                _ => Vec::new(),
            };
            if !pasted.is_empty() {
                let status = lines(fit_status(&text, room, |v| measure(dc, fonts.small, v)));
                let widest = pasted.iter().map(|l| measure(dc, fonts.text, l));
                let widest = widest.chain(status.iter().map(|l| measure(dc, fonts.small, l))).max().unwrap_or(0);
                return Self {
                    width: (s(TEXT_LEFT + PAD) + widest).clamp(s(MIN_WIDTH), max),
                    height: s(2 * PASTED_PAD) + status.len() as i32 * s(SMALL_LINE) + pasted.len() as i32 * s(LINE),
                    lines: status,
                    detail: String::new(),
                    live: Vec::new(),
                    pasted,
                    bars: 0,
                    timer_width: 0,
                    button_width: 0,
                    stacked: false,
                };
            }
            let whole = measure(dc, fonts.text, &text);
            let beside = if button_width > 0 { button_width + s(16) } else { 0 };
            let stacked = button_width > 0 && whole > room - beside;
            let lines = lines(fit_status(&text, room, |v| measure(dc, fonts.text, v)));
            let widest = lines.iter().map(|l| measure(dc, fonts.text, l)).max().unwrap_or(0);
            let natural = s(TEXT_LEFT + PAD) + if stacked { widest.max(button_width) } else { widest + beside };
            // In steps, so a counter in the text does not make the panel tremble.
            let step = s(16).max(1);
            let text_height = s(HEIGHT).max(s(2 * 14) + lines.len() as i32 * s(LINE));
            Self {
                width: ((natural + step - 1) / step * step).clamp(s(MIN_WIDTH), max),
                height: text_height + if stacked { s(BUTTON_HEIGHT + 6) } else { 0 },
                lines,
                detail: String::new(),
                live: Vec::new(),
                pasted: Vec::new(),
                bars: 0,
                timer_width: 0,
                button_width,
                stacked,
            }
        }
    }
}

/// Draws `frame`; None only when Windows is out of GDI resources.
pub(super) fn draw(frame: &Frame, fonts: &Fonts) -> Option<Picture> {
    let probe = Picture::new(1, 1)?;
    let layout = Layout::new(probe.dc, &frame.view, fonts);
    drop(probe);
    let view = &frame.view;
    let palette = frame.palette;
    let s = |v: i32| scale(v, fonts.dpi);
    let k = fonts.dpi as f32 / 96.0;
    let margin = s(SHADOW);
    let (w, h) = (layout.width, layout.height);
    let mut p = Picture::new(w + 2 * margin, h + 2 * margin)?;
    for pixel in p.pixels().as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&[palette.bg.2, palette.bg.1, palette.bg.0, 0]);
    }
    let muted = if palette.high_contrast { palette.fg } else { blend(palette.fg, palette.bg, 0.32) };
    let accent = palette.accent(view.tone);
    let rect = |left: i32, top: i32, right: i32, bottom: i32| RECT {
        left: margin + left,
        top: margin + top,
        right: margin + right,
        bottom: margin + bottom,
    };
    let live = !layout.live.is_empty();
    let row = if live {
        h
    } else if layout.pasted.is_empty() {
        s(HEIGHT)
    } else {
        // Beside the status and the first line of the text.
        s(2 * PASTED_PAD + SMALL_LINE + LINE)
    };
    let center = ((margin + s(PAD)) as f32 + s(ICON) as f32 / 2.0, margin as f32 + row as f32 / 2.0);

    if let Some(level) = view.level {
        let recording = palette.accent(Tone::Error);
        let paused = view.recording.as_ref().is_some_and(|r| r.paused);
        if paused {
            for side in [-1.0, 1.0] {
                let x = center.0 + side * 3.5 * k;
                p.line((x, center.1 - 4.5 * k), (x, center.1 + 4.5 * k), 3.0 * k, muted);
            }
        } else {
            p.circle(center, (5.0 + 5.0 * level.clamp(0.0, 1.0)) * k, recording, 0.28);
            p.circle(center, 5.0 * k, recording, 1.0);
        }
        let left = s(TEXT_LEFT);
        let status = layout.lines.first().map_or("", String::as_str);
        if live {
            let first = (h - layout.live.len() as i32 * s(LINE)) / 2;
            for (index, line) in layout.live.iter().enumerate() {
                let top = first + index as i32 * s(LINE);
                p.text(line, rect(left, top, w, top + s(LINE)), fonts.text, palette.fg, DT_LEFT);
            }
        } else if layout.detail.is_empty() {
            p.text(status, rect(left, 0, w, row), fonts.strong, palette.fg, DT_LEFT);
        } else {
            let top = (row - s(LINE + SMALL_LINE)) / 2;
            p.text(status, rect(left, top, w, top + s(LINE)), fonts.strong, palette.fg, DT_LEFT);
            let detail = rect(left, top + s(LINE), w, top + s(LINE + SMALL_LINE));
            p.text(&layout.detail, detail, fonts.small, muted, DT_LEFT);
        }
        let end = w - s(PAD) - layout.timer_width;
        let skip = frame.waveform.len().saturating_sub(layout.bars as usize);
        let missing = layout.bars as usize - (frame.waveform.len() - skip);
        let samples = std::iter::repeat_n(0.0, missing).chain(frame.waveform[skip..].iter().copied());
        for (index, sample) in samples.enumerate() {
            let sample = if sample.is_finite() { sample.clamp(0.0, 1.0) } else { 0.0 };
            let left = (margin + end - s(BAR) - (layout.bars - 1 - index as i32) * s(BAR_STEP)) as f32;
            let half = (BAR as f32 + sample * (BAR_MAX - BAR) as f32) * k / 2.0;
            let quiet = paused || sample < 0.06;
            let area = (left, center.1 - half, left + s(BAR) as f32, center.1 + half);
            p.rounded(area, s(BAR) as f32 / 2.0, if quiet { muted } else { recording }, if quiet { 0.7 } else { 1.0 });
        }
        if let Some(timing) = &view.recording {
            let elapsed = format_elapsed(timing.elapsed_at(Instant::now()));
            // Next to live text the detail moves below the clock.
            let below = if live && !layout.detail.is_empty() { s(SMALL_LINE) } else { 0 };
            let top = (row - s(LINE) - below) / 2;
            p.text(&elapsed, rect(end, top, w - s(PAD), top + s(LINE)), fonts.text, palette.fg, DT_RIGHT);
            if below > 0 {
                let area = rect(end, top + s(LINE), w - s(PAD), top + s(LINE) + below);
                p.text(&layout.detail, area, fonts.small, muted, DT_RIGHT);
            }
        }
    } else if !layout.pasted.is_empty() {
        draw_icon(&mut p, view.tone, center, k, accent, palette.bg, frame.spin);
        let mut top = s(PASTED_PAD);
        for line in &layout.lines {
            p.text(line, rect(s(TEXT_LEFT), top, w, top + s(SMALL_LINE)), fonts.small, muted, DT_LEFT);
            top += s(SMALL_LINE);
        }
        for line in &layout.pasted {
            p.text(line, rect(s(TEXT_LEFT), top, w, top + s(LINE)), fonts.text, palette.fg, DT_LEFT);
            for word in word_ranges(line, &frame.misspelled) {
                let x = |end: usize| (margin + s(TEXT_LEFT) + measure(p.dc, fonts.text, &line[..end])) as f32;
                let (left, right) = (x(word.start), x(word.end));
                p.wave(left, right, (margin + top + s(LINE)) as f32 - 1.5 * k, k, palette.accent(Tone::Error));
            }
            top += s(LINE);
        }
    } else {
        draw_icon(&mut p, view.tone, center, k, accent, palette.bg, frame.spin);
        let text_height = h - if layout.stacked { s(BUTTON_HEIGHT + 6) } else { 0 };
        let first = (text_height - layout.lines.len() as i32 * s(LINE)) / 2;
        for (index, line) in layout.lines.iter().enumerate() {
            let top = first + index as i32 * s(LINE);
            p.text(line, rect(s(TEXT_LEFT), top, w - s(PAD), top + s(LINE)), fonts.text, palette.fg, DT_LEFT);
        }
        if let Some(button) = &view.button {
            let bottom = if layout.stacked { h - s(12) } else { (h + s(BUTTON_HEIGHT)) / 2 };
            // Inline, the right gap equals the gap above and below.
            let right = w - s(12);
            let area = rect(right - layout.button_width, bottom - s(BUTTON_HEIGHT), right, bottom);
            let shape = (area.left as f32, area.top as f32, area.right as f32, area.bottom as f32);
            let fill = palette.accent(Tone::Neutral);
            p.rounded(shape, 6.0 * k, fill, 1.0);
            p.text(&button.label, area, fonts.strong, palette.bg, DT_CENTER);
        }
    }
    let panel = (margin as f32, margin as f32, (margin + w) as f32, (margin + h) as f32);
    let border = if palette.high_contrast { palette.fg } else { blend(palette.bg, palette.fg, 0.14) };
    let shadow = (!palette.high_contrast).then_some(margin as f32);
    p.finish(panel, RADIUS as f32 * k, border, k.round().max(1.0), shadow);
    Some(p)
}

fn draw_icon(p: &mut Picture, tone: Tone, (x, y): (f32, f32), k: f32, color: Rgb, bg: Rgb, spin: Option<f32>) {
    match tone {
        Tone::Neutral => p.circle((x, y), 4.0 * k, color, 1.0),
        Tone::Busy => {
            let radius = 7.0 * k;
            let turn = spin.unwrap_or(0.0);
            let area = (x - 9.0 * k, y - 9.0 * k, x + 9.0 * k, y + 9.0 * k);
            p.shape(
                area,
                color,
                // Fades out behind the leading end.
                |px, py| {
                    let angle = (py - y).atan2(px - x) / std::f32::consts::TAU;
                    0.15 + 0.85 * (angle - turn).rem_euclid(1.0).powf(1.5)
                },
                |px, py| ((px - x).hypot(py - y) - radius).abs() - 1.1 * k,
            );
        }
        Tone::Success => {
            p.circle((x, y), 9.0 * k, color, 1.0);
            let at = |dx: f32, dy: f32| (x + dx * k, y + dy * k);
            p.line(at(-3.8, 0.2), at(-1.1, 2.9), 1.8 * k, bg);
            p.line(at(-1.1, 2.9), at(4.0, -2.8), 1.8 * k, bg);
        }
        Tone::Warning | Tone::Error => {
            p.circle((x, y), 9.0 * k, color, 1.0);
            p.line((x, y - 4.2 * k), (x, y + 0.8 * k), 2.0 * k, bg);
            p.circle((x, y + 4.2 * k), 1.2 * k, bg, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use opit_core::provider::retry::RetryWait;

    use super::*;
    use crate::i18n::Lang;
    use crate::platform::{OverlayAction, OverlayButton, PastedText, RecordingTiming};

    fn message(tone: Tone, text: &str, button: Option<&str>) -> OverlayView {
        OverlayView {
            live_text: None,
            pasted: None,
            tone,
            text: text.into(),
            detail: String::new(),
            level: None,
            recording: None,
            button: button.map(|label| OverlayButton { action: OverlayAction::Retry, label: label.into() }),
            hide_after: None,
        }
    }

    fn recording(text: &str, detail: &str, seconds: u64, paused: bool, live: Option<&str>) -> OverlayView {
        OverlayView {
            live_text: live.map(str::to_owned),
            detail: detail.into(),
            level: Some(0.6),
            recording: Some(RecordingTiming {
                session: 1,
                elapsed: Duration::from_secs(seconds),
                updated_at: Instant::now(),
                paused,
            }),
            ..message(Tone::Busy, text, None)
        }
    }

    fn words(value: &str) -> Vec<&str> {
        value.split_whitespace().collect()
    }

    #[test]
    fn every_stage_is_shown_whole_at_every_dpi_and_language() {
        let probe = Picture::new(1, 1).unwrap();
        for dpi in [96, 120, 144, 192, 288] {
            let fonts = Fonts::new(dpi);
            for lang in [Lang::En, Lang::Tr] {
                for stage in [
                    lang.transcribing().to_string(),
                    lang.cleaning_skippable().to_string(),
                    lang.pasted(0.9),
                    lang.retry_wait(RetryWait { kind: "rate_limited", seconds: 120, attempt: 4, total: 4 }),
                ] {
                    let label = lang.with_waiting(&stage, 3);
                    for button in [None, Some(lang.open_settings())] {
                        let layout = Layout::new(probe.dc, &message(Tone::Busy, &label, button), &fonts);
                        assert_eq!(words(&layout.lines.join(" ")), words(&label), "{dpi}: {label}");
                        assert!(layout.width <= scale(WIDTH, dpi));
                    }
                }
                for status in [lang.listening(), lang.listening_default_mic(), lang.recording_paused()] {
                    let layout = Layout::new(probe.dc, &recording(status, "Clean", 0, false, None), &fonts);
                    assert_eq!((layout.lines[0].as_str(), layout.detail.as_str()), (status, "Clean"), "{dpi}");
                    assert!(layout.width <= scale(WIDTH, dpi) && layout.bars >= MIN_BARS, "{dpi}: {}", layout.bars);
                }
            }
        }
    }

    #[test]
    fn the_panel_follows_its_content() {
        let probe = Picture::new(1, 1).unwrap();
        let fonts = Fonts::new(96);
        let layout = |view: &OverlayView| Layout::new(probe.dc, view, &fonts);
        let short = layout(&message(Tone::Success, "Pasted", None));
        assert_eq!((short.width, short.height), (MIN_WIDTH, HEIGHT));
        let inline = layout(&message(Tone::Warning, "Nothing was heard", Some("Retry")));
        assert_eq!((inline.stacked, inline.height), (false, HEIGHT));
        let long = "The API key was rejected by the provider, check it on the services page and try again";
        let stacked = layout(&message(Tone::Error, long, Some("Open settings")));
        assert!(stacked.stacked && stacked.lines.len() == 2 && stacked.height > inline.height);
        // Neither the clock nor new words resize a running recording.
        let size = |view: &OverlayView| (layout(view).width, layout(view).height);
        assert_eq!(
            size(&recording("Listening", "Clean", 0, false, None)),
            size(&recording("Listening", "Clean", 600, false, None))
        );
        let live = |text: &str, paused| recording("Listening", "Clean", 9, paused, Some(text));
        let long = layout(&live(&"many words ".repeat(30), false));
        assert_eq!(size(&live("one", false)), (long.width, long.height));
        assert_eq!((long.live.len(), long.height), (2, LIVE_HEIGHT));
        // Live text replaces the status, not the style; before the first word and in a pause the status is back.
        assert_eq!((long.lines.len(), long.detail.as_str()), (0, "Clean"));
        for waiting in [live(" ", false), live("one", true)] {
            assert_eq!(layout(&waiting), layout(&recording("Listening", "Clean", 9, false, None)));
        }
    }

    fn pasted(text: &str) -> OverlayView {
        let pasted = PastedText { text: text.into(), language: "tr".into(), terms: Vec::new() };
        OverlayView { pasted: Some(pasted), ..message(Tone::Success, &Lang::Tr.pasted(0.9), None) }
    }

    #[test]
    fn pasted_text_grows_the_panel_up_to_four_lines() {
        let probe = Picture::new(1, 1).unwrap();
        for dpi in [96, 144, 192] {
            let fonts = Fonts::new(dpi);
            let layout = |text: &str| Layout::new(probe.dc, &pasted(text), &fonts);
            let short = layout("Tamam");
            assert_eq!((short.lines.len(), short.pasted.as_slice()), (1, &["Tamam".to_owned()][..]), "{dpi}");
            let long = layout(&"uzun bir metin ".repeat(60));
            assert_eq!(long.pasted.len(), PASTED_LINES, "{dpi}");
            assert!(long.pasted[3].ends_with('…') && long.width <= scale(WIDTH, dpi) && long.height > short.height);
            // Nothing to show below the status: the plain panel.
            assert_eq!(
                layout(" "),
                Layout::new(probe.dc, &message(Tone::Success, &Lang::Tr.pasted(0.9), None), &fonts)
            );
        }
    }

    #[test]
    fn the_picture_is_premultiplied_and_transparent_at_its_corners() {
        for (light, contrast) in [(false, None), (true, None), (false, Some(((0, 0, 0), (255, 255, 255))))] {
            let palette = Palette::select(light, contrast);
            let frame = Frame {
                view: recording("Listening", "Clean", 5, false, None),
                waveform: vec![f32::NAN, 2.0, -1.0, 0.5],
                palette,
                spin: None,
                misspelled: Vec::new(),
            };
            let mut picture = draw(&frame, &Fonts::new(96)).unwrap();
            let center = ((picture.height / 2 * picture.width + SHADOW + 4) * 4) as usize;
            let pixels = picture.pixels();
            assert_eq!(pixels[3], 0);
            assert_eq!(pixels[center..center + 4], [palette.bg.2, palette.bg.1, palette.bg.0, 255]);
            assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[..3].iter().all(|c| *c <= p[3])));
        }
    }

    /// Writes every state to `OPIT_OVERLAY_GALLERY` (a .bmp path) for visual review.
    #[test]
    #[ignore = "writes a picture for visual review"]
    fn overlay_gallery() {
        let Some(path) = std::env::var_os("OPIT_OVERLAY_GALLERY") else { return };
        let lang = Lang::Tr;
        let wave: Vec<f32> = (0..WAVE_BARS).map(|i| ((i as f32 * 0.9).sin() * (i as f32 * 0.37).cos()).abs()).collect();
        let views = [
            (recording(lang.listening(), "Düzenli", 0, false, None), vec![]),
            (recording(lang.listening(), "Düzenli", 7, false, None), wave.clone()),
            (recording(lang.listening_default_mic(), "2 bekliyor · Resmî", 754, false, None), wave.clone()),
            (recording(lang.recording_paused(), "Düzenli", 12, true, None), wave.clone()),
            (
                recording(
                    lang.listening(),
                    "Düzenli",
                    9,
                    false,
                    Some(
                        "Toplantıdan önce GitHub değişikliklerini kontrol edelim, sonra taslağı cuma gününe kadar gönderelim",
                    ),
                ),
                wave.clone(),
            ),
            (recording(lang.listening(), "Düzenli", 4, false, Some("Bak, böyle.")), vec![0.4, 0.0, 0.0]),
            (
                recording(lang.listening(), "2 bekliyor · Resmî", 754, false, Some("Kısa bir cümle daha yazıyorum")),
                vec![0.3; 25],
            ),
            (message(Tone::Busy, lang.transcribing(), None), vec![]),
            (message(Tone::Busy, lang.cleaning_skippable(), None), vec![]),
            (pasted("Bu cümlede otomati kişaretleme var."), vec![]),
            (pasted("Toplantıdan önce GitHub değişikliklerini kontrol edelim."), vec![]),
            (
                pasted(
                    &"Taslağı cuma öğleden sonraya kadar gönderebilir misin? Derleme hem Windows'ta hem Linux'ta geçti. "
                        .repeat(4),
                ),
                vec![],
            ),
            (message(Tone::Neutral, "Resmî", None), vec![]),
            (message(Tone::Warning, "Ses algılanmadı", Some(lang.retry())), vec![]),
            (
                message(
                    Tone::Error,
                    "API anahtarı sağlayıcı tarafından reddedildi, ayarlardan kontrol edin",
                    Some(lang.open_settings()),
                ),
                vec![],
            ),
        ];
        let dpi = 144;
        let fonts = Fonts::new(dpi);
        let mut sheet = Picture::new(scale(1080, dpi), scale(1480, dpi)).unwrap();
        let (width, half) = (sheet.width, sheet.width / 2);
        for (index, pixel) in sheet.pixels().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let value = if index as i32 % width < half { 32 } else { 232 };
            pixel.copy_from_slice(&[value, value, value, 255]);
        }
        for (light, left) in [(false, 20), (true, half + 20)] {
            let mut top = 10;
            for (view, waveform) in &views {
                let palette = Palette::select(light, None);
                let misspelled = vec!["otomati".to_owned(), "kişaretleme".to_owned()];
                let frame =
                    Frame { view: view.clone(), waveform: waveform.clone(), palette, spin: Some(0.1), misspelled };
                let mut picture = draw(&frame, &fonts).unwrap();
                let (w, h) = (picture.width, picture.height);
                let source = picture.pixels().to_vec();
                let target = sheet.pixels();
                for y in 0..h {
                    for x in 0..w {
                        let from = ((y * w + x) * 4) as usize;
                        let to = (((y + top) * width + x + left) * 4) as usize;
                        for c in 0..3 {
                            let under = u32::from(target[to + c]) * (255 - u32::from(source[from + 3])) / 255;
                            target[to + c] = source[from + c].saturating_add(under as u8);
                        }
                    }
                }
                top += h;
            }
        }
        let (w, h) = (sheet.width, sheet.height);
        let pixels = sheet.pixels();
        let mut file = b"BM".to_vec();
        file.extend((54 + pixels.len() as u32).to_le_bytes());
        file.extend([0; 4]);
        file.extend(54u32.to_le_bytes());
        file.extend(40u32.to_le_bytes());
        file.extend(w.to_le_bytes());
        file.extend((-h).to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(32u16.to_le_bytes());
        file.extend([0; 24]);
        file.extend_from_slice(pixels);
        std::fs::write(path, file).unwrap();
    }
}
