//! Layout and animation policy shared by the native recording overlays.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::{RecordingTiming, Tone};
use opit_core::config::OverlayPosition;

pub(crate) const SAMPLE_MS: u32 = 100;
pub(crate) const WAVE_BARS: usize = 25; // 2.5 seconds at 10 samples per second.
#[cfg_attr(windows, allow(dead_code))] // The Windows panel is opaque.
pub(crate) const ALPHA: u8 = 235;

/// Logical (96-dpi) layout constants. Windows sizes its panel to the content, up to `WIDTH`.
pub(crate) const WIDTH: i32 = 420;
pub(crate) const HEIGHT: i32 = 88;
pub(crate) const HEIGHT_WITH_BUTTON: i32 = 104;
pub(crate) const MARGIN: i32 = 24;
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const PAD: i32 = 16;
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const CORNER: i32 = 16;
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const DOT: i32 = 10;
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const ROW: i32 = 22;

pub(crate) type Rgb = (u8, u8, u8);
// The same colours as the app window (ui/src/app.css).
pub(crate) const BG: Rgb = (43, 43, 43);
pub(crate) const FG: Rgb = (243, 243, 243);
#[cfg_attr(windows, allow(dead_code))]
pub(crate) const TRACK: Rgb = (110, 110, 110);

/// Native backends supply light-mode preference and optional system high-contrast colours.
#[derive(Clone, Copy)]
pub(crate) struct Palette {
    pub bg: Rgb,
    pub fg: Rgb,
    pub high_contrast: bool,
    pub light: bool,
}

impl Palette {
    pub fn select(light: bool, contrast: Option<(Rgb, Rgb)>) -> Self {
        if let Some((bg, fg)) = contrast {
            return Self { bg, fg, high_contrast: true, light: false };
        }
        Self {
            bg: if light { (255, 255, 255) } else { BG },
            fg: if light { (27, 27, 27) } else { FG },
            high_contrast: false,
            light,
        }
    }

    pub fn accent(self, tone: Tone) -> Rgb {
        if self.high_contrast {
            return self.fg;
        }
        if !self.light {
            return tone_color(tone);
        }
        match tone {
            Tone::Neutral | Tone::Busy => (0, 99, 177),
            Tone::Success => (15, 123, 15),
            Tone::Warning => (157, 93, 0),
            Tone::Error => (196, 43, 28),
        }
    }
}

pub(crate) fn tone_color(tone: Tone) -> Rgb {
    match tone {
        Tone::Neutral | Tone::Busy => (76, 194, 255),
        Tone::Success => (108, 203, 95),
        Tone::Warning => (252, 225, 0),
        Tone::Error => (255, 153, 164),
    }
}

/// The clock advances only during active capture, including between view updates.
pub(crate) fn recording_elapsed(timing: &RecordingTiming, now: Instant) -> Duration {
    timing.elapsed + if timing.paused { Duration::ZERO } else { now.saturating_duration_since(timing.updated_at) }
}

const FADE_IN: Duration = Duration::from_millis(220);
const FADE_OUT: Duration = Duration::from_millis(160);
/// How far (96-dpi px) the panel travels from its screen edge while it appears.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const SLIDE: i32 = 20;

/// How present the panel is, 0 (gone) to 1 (fully shown), while it appears or disappears. A new
/// direction continues from the current value, so quick key presses never make the panel jump.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Fade {
    from: f32,
    to: f32,
    since: Instant,
    length: Duration,
}

#[cfg_attr(not(windows), allow(dead_code))]
impl Fade {
    pub fn hidden(now: Instant) -> Self {
        Self { from: 0.0, to: 0.0, since: now, length: Duration::ZERO }
    }

    /// Heads for shown or hidden; without `animate` it is there at once. Repeating the current
    /// direction changes nothing.
    pub fn head(&mut self, shown: bool, animate: bool, now: Instant) {
        let to = if shown { 1.0 } else { 0.0 };
        if self.to == to && animate {
            return;
        }
        let from = self.value(now);
        let full = if shown { FADE_IN } else { FADE_OUT };
        let length = if animate { full.mul_f32((to - from).abs()) } else { Duration::ZERO };
        *self = Self { from, to, since: now, length };
    }

    pub fn value(&self, now: Instant) -> f32 {
        if self.done(now) {
            return self.to;
        }
        let left = 1.0 - now.saturating_duration_since(self.since).as_secs_f32() / self.length.as_secs_f32();
        self.from + (self.to - self.from) * (1.0 - left.powi(3))
    }

    pub fn done(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= self.length
    }
}

/// Offset of a partly shown panel: towards the screen edge it belongs to.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn slide_offset(position: OverlayPosition, distance: i32, shown: f32) -> (i32, i32) {
    let away = (distance as f32 * (1.0 - shown)).round() as i32;
    match position {
        OverlayPosition::RightCenter => (away, 0),
        OverlayPosition::LeftCenter => (-away, 0),
        OverlayPosition::TopCenter => (0, -away),
        OverlayPosition::BottomCenter => (0, away),
    }
}

#[derive(Default)]
pub(crate) struct Waveform {
    session: Option<u64>,
    samples: VecDeque<f32>,
}

impl Waveform {
    pub fn set_recording(&mut self, recording: Option<&RecordingTiming>) {
        let session = recording.map(|r| r.session);
        if self.session != session {
            self.samples.clear();
        }
        self.session = session;
    }

    /// Called by the native 100 ms timer; paused recordings retain their history.
    pub fn tick(&mut self, recording: Option<&RecordingTiming>, level: Option<f32>) {
        if recording.is_some_and(|r| !r.paused) {
            if self.samples.len() == WAVE_BARS {
                self.samples.pop_front();
            }
            self.samples.push_back(level.unwrap_or(0.0));
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &f32> {
        self.samples.iter()
    }

    pub fn clear(&mut self) {
        self.session = None;
        self.samples.clear();
    }
}

pub(crate) fn format_elapsed(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

#[cfg_attr(windows, allow(dead_code))]
pub(crate) fn bar_height(level: f32, max: i32) -> i32 {
    if max <= 0 {
        return 0;
    }
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { 0.0 };
    ((max as f32 * level).round() as i32).clamp(1, max)
}

/// Fits one line using actual font metrics; a longer value ends in "…".
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn fit_line(value: &str, width: i32, measure: impl Fn(&str) -> i32) -> String {
    if measure(value) <= width {
        return value.to_owned();
    }
    let mut head = value;
    while let Some((index, _)) = head.char_indices().next_back() {
        head = &head[..index];
        let candidate = format!("{}…", head.trim_end());
        if measure(&candidate) <= width {
            return candidate;
        }
    }
    String::new()
}

/// Fits at most two lines using actual font metrics, never cutting a word or UTF-16 unit.
pub(crate) fn fit_status(value: &str, width: i32, measure: impl Fn(&str) -> i32) -> String {
    if width <= 0 {
        return String::new();
    }
    let mut lines = vec![String::new()];
    for word in value.split_whitespace() {
        let first_line = lines.len() == 1;
        let last = lines.last_mut().unwrap();
        let candidate = if last.is_empty() { word.to_string() } else { format!("{last} {word}") };
        if measure(&candidate) <= width {
            *last = candidate;
        } else if first_line && !last.is_empty() && measure(word) <= width {
            lines.push(word.to_string());
        } else {
            let last = lines.last_mut().unwrap();
            while !last.is_empty() && measure(&format!("{last}…")) > width {
                *last = last.rsplit_once(' ').map_or("", |(prefix, _)| prefix).to_string();
            }
            if measure("…") <= width {
                last.push('…');
            }
            break;
        }
    }
    lines.join("\n")
}

/// Fits the beginning of a longer text into at most `max_lines`; what does not fit ends in "…".
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn fit_text(value: &str, width: i32, max_lines: usize, measure: impl Fn(&str) -> i32) -> Vec<String> {
    // More than any panel holds, so a huge text is not measured to its end.
    let value: String = value.chars().take(1_000).collect();
    let mut lines: Vec<String> = Vec::new();
    for word in value.split_whitespace() {
        let candidate = lines.last().map(|last| format!("{last} {word}"));
        match candidate {
            Some(candidate) if measure(&candidate) <= width => *lines.last_mut().unwrap() = candidate,
            Some(candidate) if lines.len() >= max_lines => {
                *lines.last_mut().unwrap() = fit_line(&candidate, width, &measure);
                break;
            }
            _ => lines.push(fit_line(word, width, &measure)),
        }
    }
    lines
}

/// Byte ranges of the whole-word occurrences of `words` in a line, in no particular order.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn word_ranges(line: &str, words: &[String]) -> Vec<std::ops::Range<usize>> {
    let joins = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '…');
    let mut ranges = Vec::new();
    for word in words.iter().filter(|word| !word.is_empty()) {
        for (start, _) in line.match_indices(word.as_str()) {
            let end = start + word.len();
            if !joins(line[..start].chars().next_back()) && !joins(line[end..].chars().next()) {
                ranges.push(start..end);
            }
        }
    }
    ranges
}

/// Keep the most recent words visible using actual font metrics. Whole words are dropped first; only
/// a last word that does not fit on its own is cut.
pub(crate) fn fit_live(value: &str, width: i32, measure: impl Fn(&str) -> i32) -> String {
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut tail = normalized.as_str();
    let mut shortened = tail.starts_with('…');
    while !tail.is_empty() {
        let candidate = if shortened && !tail.starts_with('…') { format!("…{tail}") } else { tail.into() };
        let fitted = fit_status(&candidate, width, &measure);
        if fitted.replace('\n', " ") == candidate {
            return fitted;
        }
        tail = match tail.split_once(' ') {
            Some((_, rest)) => rest,
            None => &tail[tail.chars().next().unwrap().len_utf8()..],
        };
        shortened = true;
    }
    String::new()
}

/// Integer rectangle in physical pixels (left/top inclusive, right/bottom exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// Scales a 96-dpi length to `dpi`, rounding to nearest.
pub fn scale(value: i32, dpi: u32) -> i32 {
    ((i64::from(value) * i64::from(dpi) + 48) / 96) as i32
}

/// Overlay height in physical pixels for a view.
pub fn overlay_height(has_button: bool, dpi: u32) -> i32 {
    scale(if has_button { HEIGHT_WITH_BUTTON } else { HEIGHT }, dpi)
}

/// Where the overlay goes inside the monitor work area `work` (physical px). The overlay is
/// `WIDTH` logical px wide, `height_px` tall, `MARGIN` logical px from the chosen edge, and
/// is shrunk/clamped so it never leaves the work area.
pub fn overlay_rect(work: RectI, position: OverlayPosition, dpi: u32, height_px: i32) -> RectI {
    overlay_rect_sized(work, position, dpi, scale(WIDTH, dpi), height_px)
}

/// `overlay_rect` for a panel of any width (physical px).
pub(crate) fn overlay_rect_sized(
    work: RectI,
    position: OverlayPosition,
    dpi: u32,
    width_px: i32,
    height_px: i32,
) -> RectI {
    let w = width_px.min(work.width()).max(0);
    let h = height_px.min(work.height()).max(0);
    let margin = scale(MARGIN, dpi);
    let center_x = work.left + (work.width() - w) / 2;
    let center_y = work.top + (work.height() - h) / 2;
    let (x, y) = match position {
        OverlayPosition::RightCenter => (work.right - margin - w, center_y),
        OverlayPosition::LeftCenter => (work.left + margin, center_y),
        OverlayPosition::TopCenter => (center_x, work.top + margin),
        OverlayPosition::BottomCenter => (center_x, work.bottom - margin - h),
    };
    let x = x.clamp(work.left, work.right - w);
    let y = y.clamp(work.top, work.bottom - h);
    RectI { left: x, top: y, right: x + w, bottom: y + h }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WORK: RectI = RectI { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn fade_reaches_its_end_and_turns_around_without_a_jump() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut fade = Fade::hidden(start);
        assert!(fade.done(start) && fade.value(start) == 0.0);

        fade.head(true, true, start);
        let half = fade.value(at(60));
        assert!(half > 0.0 && half < 1.0 && fade.value(at(120)) > half && !fade.done(at(60)));
        // Asking again for the same direction does not restart it.
        fade.head(true, true, at(60));
        assert_eq!(fade.value(at(60)), half);

        fade.head(false, true, at(60));
        assert!((fade.value(at(60)) - half).abs() < 0.001);
        assert!(fade.value(at(100)) < half);
        assert!(fade.done(at(60 + 160)) && fade.value(at(60 + 160)) == 0.0);
    }

    #[test]
    fn fade_without_animation_is_immediate() {
        let now = Instant::now();
        let mut fade = Fade::hidden(now);
        fade.head(true, false, now);
        assert!(fade.done(now) && fade.value(now) == 1.0);
        fade.head(false, false, now);
        assert!(fade.done(now) && fade.value(now) == 0.0);
    }

    #[test]
    fn panel_slides_from_the_edge_it_belongs_to() {
        assert_eq!(slide_offset(OverlayPosition::RightCenter, 20, 0.0), (20, 0));
        assert_eq!(slide_offset(OverlayPosition::LeftCenter, 20, 0.5), (-10, 0));
        assert_eq!(slide_offset(OverlayPosition::TopCenter, 20, 0.0), (0, -20));
        assert_eq!(slide_offset(OverlayPosition::BottomCenter, 20, 1.0), (0, 0));
        // Never beyond the edge of the screen.
        const { assert!(SLIDE < MARGIN) };
    }

    #[test]
    fn waveform_scrolls_pauses_and_resets_only_at_session_boundaries() {
        let mut timing =
            RecordingTiming { session: 1, elapsed: Duration::ZERO, updated_at: Instant::now(), paused: false };
        let mut wave = Waveform::default();
        wave.set_recording(Some(&timing));
        for i in 0..30 {
            wave.tick(Some(&timing), Some(i as f32 / 30.0));
        }
        assert_eq!(wave.iter().copied().collect::<Vec<_>>(), (5..30).map(|i| i as f32 / 30.0).collect::<Vec<_>>());
        timing.paused = true;
        wave.set_recording(Some(&timing));
        wave.tick(Some(&timing), Some(1.0));
        assert_eq!(wave.iter().len(), WAVE_BARS);
        assert_eq!(wave.iter().next(), Some(&(5.0 / 30.0)));
        timing.paused = false;
        wave.tick(Some(&timing), None);
        assert_eq!(wave.iter().last(), Some(&0.0));
        timing.session = 2;
        wave.set_recording(Some(&timing));
        assert_eq!(wave.iter().len(), 0);
        wave.tick(Some(&timing), Some(0.5));
        wave.set_recording(None);
        assert_eq!(wave.iter().len(), 0);
        wave.tick(None, Some(1.0));
        assert_eq!(wave.iter().len(), 0);
        wave.set_recording(Some(&timing));
        wave.tick(Some(&timing), Some(0.5));
        wave.clear();
        assert_eq!(wave.iter().len(), 0);
    }

    #[test]
    fn palettes_match_the_app_and_high_contrast_overrides_every_tone() {
        let dark = Palette::select(false, None);
        let light = Palette::select(true, None);
        let contrast = Palette::select(true, Some(((1, 2, 3), (253, 254, 255))));
        assert_eq!((dark.bg, dark.fg), (BG, FG));
        assert_eq!((light.bg, light.fg), ((255, 255, 255), (27, 27, 27)));
        assert!(contrast.high_contrast);
        assert_eq!(contrast.bg, (1, 2, 3));
        for (tone, expected_dark, expected_light) in [
            (Tone::Neutral, (76, 194, 255), (0, 99, 177)),
            (Tone::Busy, (76, 194, 255), (0, 99, 177)),
            (Tone::Success, (108, 203, 95), (15, 123, 15)),
            (Tone::Warning, (252, 225, 0), (157, 93, 0)),
            (Tone::Error, (255, 153, 164), (196, 43, 28)),
        ] {
            assert_eq!(dark.accent(tone), expected_dark);
            assert_eq!(light.accent(tone), expected_light);
            assert_eq!(contrast.accent(tone), contrast.fg);
        }
    }

    #[test]
    fn recording_clock_tolerates_updates_ahead_of_the_paint_snapshot() {
        let timing =
            RecordingTiming { session: 1, elapsed: Duration::from_secs(9), updated_at: Instant::now(), paused: false };
        assert_eq!(timing.elapsed_at(timing.updated_at - Duration::from_millis(1)), timing.elapsed);
    }

    #[test]
    fn elapsed_clock_excludes_pauses_and_formats_minutes() {
        use crate::platform::RecordingTiming;
        let now = Instant::now();
        let mut timing =
            RecordingTiming { session: 1, elapsed: Duration::from_millis(59_750), updated_at: now, paused: false };
        assert_eq!(format_elapsed(timing.elapsed_at(now + Duration::from_millis(250))), "1:00");
        timing.paused = true;
        assert_eq!(format_elapsed(timing.elapsed_at(now + Duration::from_secs(50))), "0:59");
        timing.elapsed = Duration::from_secs(60);
        timing.updated_at = now + Duration::from_secs(50);
        timing.paused = false;
        assert_eq!(format_elapsed(timing.elapsed_at(now + Duration::from_secs(52))), "1:02");
        assert_eq!(format_elapsed(Duration::ZERO), "0:00");
        assert_eq!(format_elapsed(Duration::from_secs(600)), "10:00");
    }

    #[test]
    fn bars_are_bounded_and_readable_at_all_dpi_scales() {
        for dpi in [96, 120, 144, 192, 288] {
            let max = scale(18, dpi);
            assert_eq!(bar_height(f32::NAN, max), 1);
            assert_eq!(bar_height(f32::INFINITY, max), 1);
            assert_eq!(bar_height(-1.0, max), 1);
            assert_eq!(bar_height(2.0, max), max);
            assert_eq!(bar_height(0.5, max), (max as f32 * 0.5).round() as i32);
        }
        assert_eq!(bar_height(1.0, 0), 0);
    }

    #[test]
    fn stage_text_wraps_and_ellipsizes_at_whole_words() {
        let measure = |s: &str| s.chars().count() as i32;
        assert_eq!(fit_status("Yazıya dökülüyor…", 20, measure), "Yazıya dökülüyor…");
        assert_eq!(
            fit_status("Yeniden deneniyor 120 saniye sonra", 20, measure),
            "Yeniden deneniyor\n120 saniye sonra"
        );
        assert_eq!(
            fit_status("Temizleniyor ve sırada bekleyen başka kayıtlar var", 17, measure),
            "Temizleniyor ve\nsırada bekleyen…"
        );
        assert_eq!(fit_status("Çokuzunbirkayıtadı", 5, measure), "…");
        assert_eq!(fit_status("bir", 0, measure), "");
    }

    #[test]
    fn live_preview_keeps_the_latest_words_and_long_unicode_tokens() {
        let measure = |s: &str| s.chars().count() as i32;
        let value = fit_live("earlier words followed by the latest words", 16, measure);
        assert!(value.starts_with('…'));
        assert!(value.ends_with("latest words"));
        assert!(value.lines().count() <= 2);
        let token = fit_live(&"ğ".repeat(60), 10, measure);
        assert!(token.starts_with('…'));
        assert!(token.ends_with('ğ'));
        assert!(token.chars().count() <= 10);
        assert_eq!(fit_live("ğüş", 20, measure), "ğüş");
    }

    #[test]
    fn pasted_text_starts_at_the_beginning_and_marks_a_cut() {
        let measure = |s: &str| s.chars().count() as i32;
        assert_eq!(fit_text("bir iki\n üç dört", 8, 4, measure), ["bir iki", "üç dört"]);
        assert_eq!(fit_text("bir iki üç dört beş altı", 8, 2, measure), ["bir iki", "üç dört…"]);
        assert_eq!(fit_text("https://ornek.com/uzun bak", 8, 3, measure), ["https:/…", "bak"]);
        assert!(fit_text("  \n", 8, 3, measure).is_empty());
        assert_eq!(fit_text(&"ğ".repeat(100_000), 8, 3, measure), ["ğğğğğğğ…"]);
    }

    #[test]
    fn marks_cover_whole_words_only() {
        let line = "otomati, otomatik ve kişaretleme otomati…";
        let ranges = word_ranges(line, &["otomati".into(), "kişaretleme".into(), String::new()]);
        assert_eq!(ranges.iter().map(|r| &line[r.clone()]).collect::<Vec<_>>(), ["otomati", "kişaretleme"]);
        assert_eq!(ranges[0], 0..7);
    }

    #[test]
    fn live_text_drops_whole_words_before_cutting_one() {
        let measure = |s: &str| s.chars().count() as i32;
        assert_eq!(fit_live("bir iki", 10, measure), "bir iki");
        assert_eq!(fit_live("toplantıdan önce taslağı gönderelim", 12, measure), "…taslağı\ngönderelim");
        assert!(fit_live("kısa çokuzunbirkelimeolduğuiçinsığmaz", 6, measure).ends_with("maz"));
    }

    #[test]
    fn one_line_is_kept_or_shortened_at_a_character() {
        let measure = |s: &str| s.chars().count() as i32;
        assert_eq!(fit_line("Dinliyor", 8, measure), "Dinliyor");
        assert_eq!(fit_line("Çok uzun bir stil adı", 9, measure), "Çok uzun…");
        assert_eq!(fit_line("ğğğ", 1, measure), "…");
        assert_eq!(fit_line("ğğğ", 0, measure), "");
    }

    #[test]
    fn scale_rounds() {
        assert_eq!(scale(260, 96), 260);
        assert_eq!(scale(260, 144), 390);
        assert_eq!(scale(24, 120), 30);
        assert_eq!(scale(10, 120), 13); // 12.5 rounds up
        assert_eq!(overlay_height(false, 96), 88);
        assert_eq!(overlay_height(true, 192), 208);
    }

    #[test]
    fn right_center_at_96_dpi() {
        let r = overlay_rect(WORK, OverlayPosition::RightCenter, 96, 56);
        assert_eq!(
            r,
            RectI { left: 1920 - 24 - 420, top: (1040 - 56) / 2, right: 1920 - 24, bottom: (1040 - 56) / 2 + 56 }
        );
    }

    #[test]
    fn all_positions_at_150_percent() {
        let h = overlay_height(false, 144); // 132
        let (w, m) = (630, 36);
        let r = overlay_rect(WORK, OverlayPosition::LeftCenter, 144, h);
        assert_eq!((r.left, r.top, r.width(), r.height()), (m, (1040 - h) / 2, w, h));
        let r = overlay_rect(WORK, OverlayPosition::TopCenter, 144, h);
        assert_eq!((r.left, r.top), ((1920 - w) / 2, m));
        let r = overlay_rect(WORK, OverlayPosition::BottomCenter, 144, h);
        assert_eq!((r.left, r.bottom), ((1920 - w) / 2, 1040 - m));
        let r = overlay_rect(WORK, OverlayPosition::RightCenter, 144, h);
        assert_eq!(r.right, 1920 - m);
    }

    #[test]
    fn work_area_offset_and_secondary_monitor() {
        // Secondary monitor left of the primary with a taskbar on top.
        let work = RectI { left: -2560, top: 48, right: 0, bottom: 1440 };
        let r = overlay_rect(work, OverlayPosition::TopCenter, 96, 56);
        assert_eq!((r.left, r.top), (-2560 + (2560 - 420) / 2, 48 + 24));
        let r = overlay_rect(work, OverlayPosition::RightCenter, 96, 56);
        assert_eq!(r.right, -24);
        assert_eq!(r.top, 48 + (1392 - 56) / 2);
    }

    #[test]
    fn tiny_work_area_is_clamped() {
        let work = RectI { left: 100, top: 100, right: 300, bottom: 140 };
        for pos in [
            OverlayPosition::RightCenter,
            OverlayPosition::LeftCenter,
            OverlayPosition::TopCenter,
            OverlayPosition::BottomCenter,
        ] {
            let r = overlay_rect(work, pos, 96, 56);
            assert!(
                r.left >= work.left && r.right <= work.right && r.top >= work.top && r.bottom <= work.bottom,
                "{pos:?} {r:?}"
            );
            assert_eq!((r.width(), r.height()), (200, 40));
        }
    }
}
