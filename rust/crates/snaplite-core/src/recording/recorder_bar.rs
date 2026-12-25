//! The bar shown while recording, relative to its top left corner: the time, then buttons that look like those of the bar
//! before it, icons of one size whose tooltips say what they do. Also the tray icon of that time.

use std::borrow::Cow;
use std::time::Duration;

use crate::app::hotkey::Hotkey;
use crate::bar;
use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect, scaled};
use crate::icons::{self, Glyph};
use crate::overlay::buttons;
use crate::pixels::Surface;
use crate::strings;
use crate::text::{self, Font};

/// What the recorder is doing, as its bar shows it. Preparing includes the countdown; asking is about discarding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderState {
    Preparing,
    Recording,
    Paused,
    Asking,
    Saving,
}

impl RecorderState {
    pub fn new(stopping: bool, asking: bool, has_first_frame: bool, paused: bool) -> Self {
        if stopping {
            Self::Saving
        } else if asking {
            Self::Asking
        } else if !has_first_frame {
            Self::Preparing
        } else if paused {
            Self::Paused
        } else {
            Self::Recording
        }
    }

    /// Whether there is a video that can be paused or discarded.
    fn is_running(self) -> bool {
        matches!(self, Self::Recording | Self::Paused)
    }

    fn can_stop(self) -> bool {
        self.is_running() || self == Self::Preparing
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecorderButton {
    None,
    Move,
    Pause,
    Stop,
    Discard,
}

impl RecorderButton {
    /// Whether dragging from here moves the bar, as the title of a window does.
    pub fn moves_bar(self) -> bool {
        matches!(self, Self::None | Self::Move)
    }
}

pub struct RecorderBarLayout {
    pub panel: Rect,
    /// Shows that the bar can be moved out of the way. All of it but the buttons can be dragged; this says so.
    pub grip: Rect,
    pub dot: Rect,
    pub time: Rect,
    pub note: Rect,
    /// The line between what is said and the buttons.
    pub divider: Rect,
    /// Pauses the recording, or goes on with a paused one.
    pub pause: Rect,
    /// Stops the recording, or cancels it before the first frame.
    pub stop: Rect,
    /// Stops without keeping the video, after a question.
    pub discard: Rect,
    pub note_text: Option<String>,
    /// Of the words, and of the numbers of the time.
    pub font_size: i32,
    pub time_size: i32,
    pub scale: f32,
}

impl RecorderBarLayout {
    pub fn new(note: Option<String>, scale: f32) -> Self {
        let (font_size, time_size) = (scaled(13.0, scale), scaled(18.0, scale));
        let (pad, cell, gap) = (scaled(bar::PAD, scale), scaled(bar::CELL, scale), scaled(12.0, scale));
        let (divider_width, dot_size) = (2 * pad + 1, scaled(12.0, scale));
        let grip = Rect::from_size(pad, pad, scaled(26.0, scale), cell);
        let dot = Rect::from_size(grip.r + scaled(7.0, scale), pad + (cell - dot_size) / 2, dot_size, dot_size);
        // Wide enough for everything that is shown there, so that nothing moves while recording.
        let widest = text::width("00:00:00", Font::label(time_size))
            .max(text::width(strings::saving_video(), Font::label(font_size)))
            .max(text::width(strings::preparing_video(), Font::label(font_size)));
        let time = Rect::from_size(dot.r + scaled(10.0, scale), pad, widest, cell);
        let mut x = time.r + gap;
        let mut note_rect = Rect::default();
        if let Some(note) = &note {
            note_rect = Rect::from_size(x, pad, text::width(note, Font::label(font_size)), cell);
            x = note_rect.r + gap;
        }
        let divider = Rect::from_size(x, 3 * pad, 1, cell - 4 * pad);
        let pause = Rect::from_size(x - pad + divider_width, pad, cell, cell);
        let stop = pause.offset(cell, 0);
        let discard = stop.offset(cell, 0);
        let panel = Rect::new(0, 0, discard.r + pad, cell + 2 * pad);
        Self { panel, grip, dot, time, note: note_rect, divider, pause, stop, discard, note_text: note, font_size, time_size, scale }
    }

    /// The button at a point, if it does something now.
    pub fn button_at(&self, p: Point, state: RecorderState) -> RecorderButton {
        if self.grip.contains(p) {
            RecorderButton::Move
        } else if state.can_stop() && self.stop.contains(p) {
            RecorderButton::Stop
        } else if state.is_running() && self.pause.contains(p) {
            RecorderButton::Pause
        } else if state.is_running() && self.discard.contains(p) {
            RecorderButton::Discard
        } else {
            RecorderButton::None
        }
    }

    pub fn rect_of(&self, button: RecorderButton) -> Rect {
        match button {
            RecorderButton::Move => self.grip,
            RecorderButton::Pause => self.pause,
            RecorderButton::Stop => self.stop,
            RecorderButton::Discard => self.discard,
            RecorderButton::None => Rect::default(),
        }
    }

    /// Onto a surface that shows the panel; `elapsed` is the length of the video so far.
    pub fn paint(&self, s: &mut Surface, state: RecorderState, elapsed: Duration, hover: RecorderButton) {
        let scale = self.scale;
        let paused = matches!(state, RecorderState::Paused | RecorderState::Asking);
        let words = matches!(state, RecorderState::Preparing | RecorderState::Saving);
        let (running, can_stop) = (state.is_running(), state.can_stop());
        let icon = bar::ICON_UNIT * scale;
        {
            let g = &mut Canvas::new(s, Align::Edges);
            g.bordered_rect(self.panel, 8.0 * scale, bar::FILL, bar::BORDER);
            if hover == RecorderButton::Move {
                bar::tile(g, self.grip, scale, bar::HOVER);
            }
            let grip_ink = if hover == RecorderButton::Move { bar::INK } else { bar::INK_DIM };
            icons::draw(g, Glyph::Grip, self.grip, grip_ink, icon * 0.9, 0);
            // The dot blinks while recording and stands still while paused.
            let dot = self.dot;
            if state == RecorderState::Recording && elapsed.subsec_millis() >= 500 {
                let (w, h) = (dot.width() as f32 - 2.0 * scale, dot.height() as f32 - 2.0 * scale);
                g.ellipse(bar::RED, 1.5 * scale, dot.l as f32 + scale, dot.t as f32 + scale, w, h);
            } else {
                let color = if paused { bar::YELLOW } else { bar::RED };
                g.fill_ellipse(color, dot.l as f32, dot.t as f32, dot.width() as f32, dot.height() as f32);
            }

            // Lit like a choice that is on in the bar before: the recording stands still until this is pressed again.
            if state == RecorderState::Paused {
                bar::tile(g, self.pause, scale, bar::ACCENT_TINT);
            }
            if hover == RecorderButton::Pause {
                bar::tile(g, self.pause, scale, if state == RecorderState::Paused { bar::ACCENT_TINT } else { bar::HOVER });
            }
            let pause_ink = if !running {
                bar::INK_OFF
            } else if paused {
                bar::ACCENT
            } else {
                bar::INK
            };
            icons::draw(g, if paused { Glyph::Play } else { Glyph::Pause }, self.pause, pause_ink, icon, 0);
            let stop_fill = if !can_stop {
                bar::HOVER
            } else if hover == RecorderButton::Stop {
                bar::RED_HOVER
            } else {
                bar::RED_FILL
            };
            bar::tile(g, self.stop, scale, stop_fill);
            let stop_glyph = if state == RecorderState::Preparing { Glyph::Close } else { Glyph::Stop };
            icons::draw(g, stop_glyph, self.stop, if can_stop { bar::WHITE } else { bar::INK_OFF }, icon, 0);
            if hover == RecorderButton::Discard {
                bar::tile(g, self.discard, scale, bar::HOVER);
            }
            icons::draw(g, Glyph::Trash, self.discard, if running { bar::INK } else { bar::INK_OFF }, icon, 0);
        }
        s.fill(self.divider, bar::BORDER);
        let mut say = |words: &str, at: Rect, size: i32, ink: u32| {
            let font = Font::label(size);
            text::draw(s, words, at.l, text::centre(at.t, at.height(), font), font, ink);
        };
        let size = if words { self.font_size } else { self.time_size };
        say(&time_text(state, elapsed), self.time, size, if paused { bar::YELLOW } else { bar::INK });
        if let Some(note) = &self.note_text {
            say(note, self.note, self.font_size, bar::YELLOW);
        }
    }
}

/// What a button does now, with the shortcut that does the same.
pub fn tip_of(button: RecorderButton, state: RecorderState, stop: Hotkey, pause: Hotkey) -> Cow<'static, str> {
    let with =
        |text: &'static str, key: Hotkey| if key.is_set() { format!("{text} ({})", key.shown()).into() } else { Cow::Borrowed(text) };
    match button {
        RecorderButton::Move => strings::move_bar().into(),
        RecorderButton::Pause => with(if state == RecorderState::Paused { strings::resume() } else { strings::pause() }, pause),
        RecorderButton::Stop => {
            with(if state == RecorderState::Preparing { strings::cancel_recording() } else { strings::stop_and_save() }, stop)
        }
        RecorderButton::Discard => strings::discard_video().into(),
        RecorderButton::None => "".into(),
    }
}

/// What the bar shows where the time goes: preparing until the first frame, saving once stopped.
pub fn time_text(state: RecorderState, elapsed: Duration) -> Cow<'static, str> {
    match state {
        RecorderState::Preparing => strings::preparing_video().into(),
        RecorderState::Saving => strings::saving_video().into(),
        _ => elapsed_text(elapsed).into(),
    }
}

/// Hours, minutes and seconds.
pub fn elapsed_text(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// Where the bar before it was, so that the buttons do not jump away: below the recorded area, else above it, else inside
/// at the bottom. Only the taskbar stays free, because it is needed while recording. `work` is the monitor without it.
pub fn place(panel: Rect, area: Rect, work: Rect, scale: f32) -> Point {
    let bar = buttons::place(area, work, scaled(10.0, scale), panel.width(), panel.height());
    Point::new(bar.l, bar.t)
}

/// The tray icon shown while recording: a red dot with a light ring, so it shows on dark and light taskbars. Fills
/// top-down rows of `size` straight (not premultiplied) 0xAARRGGBB pixels.
pub fn draw_recording_dot(pixels: &mut [u32], size: i32) {
    let (c, outer, inner) = (size as f32 / 2.0, size as f32 * 0.47, size as f32 * 0.36);
    for (y, row) in (0..size).zip(pixels.chunks_exact_mut(size.max(1) as usize)) {
        for (x, pixel) in (0..size).zip(row) {
            let (dx, dy) = (x as f32 + 0.5 - c, y as f32 + 0.5 - c);
            let d = (dx * dx + dy * dy).sqrt();
            let (alpha, red) = ((outer - d + 0.5).clamp(0.0, 1.0), (inner - d + 0.5).clamp(0.0, 1.0));
            // Red inside, white in the ring, blended across the edge between them.
            let g = (255.0 * (1.0 - red) + 0x3B as f32 * red) as u32;
            let b = (255.0 * (1.0 - red) + 0x30 as f32 * red) as u32;
            *pixel = ((alpha * 255.0 + 0.5) as u32) << 24 | 255 << 16 | g << 8 | b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::hotkey::Modifiers;
    use crate::input::Key;
    use crate::overlay::record_bar::RecordBar;
    use crate::pixels::Bitmap;
    use crate::strings::Language;

    const STATES: [RecorderState; 5] =
        [RecorderState::Preparing, RecorderState::Recording, RecorderState::Paused, RecorderState::Asking, RecorderState::Saving];

    #[test]
    fn the_bar_says_preparing_until_the_first_frame_then_shows_the_time() {
        let five = Duration::from_secs(5);
        assert_eq!(time_text(RecorderState::Preparing, Duration::ZERO), strings::preparing_video());
        assert_eq!(time_text(RecorderState::Recording, five), "00:00:05");
        assert_eq!(time_text(RecorderState::Paused, five), "00:00:05");
        assert_eq!(time_text(RecorderState::Asking, five), "00:00:05");
        assert_eq!(time_text(RecorderState::Saving, five), strings::saving_video());
    }

    #[test]
    fn elapsed_time_reads_as_hours_minutes_seconds() {
        for (seconds, expected) in [(0, "00:00:00"), (61, "00:01:01"), (3 * 3600 + 25 * 60 + 7, "03:25:07")] {
            assert_eq!(elapsed_text(Duration::from_secs(seconds)), expected);
        }
    }

    #[test]
    fn the_bar_goes_below_the_area_or_above_it_and_leaves_the_taskbar_free() {
        let monitor = Rect::new(0, 0, 1920, 1080);
        let work = Rect { b: 1032, ..monitor };
        let panel = RecorderBarLayout::new(None, 1.0).panel;
        let at = |area: Rect| {
            let p = place(panel, area, work, 1.0);
            panel.offset(p.x, p.y)
        };
        assert!(at(Rect::new(400, 300, 1000, 800)).t >= 800);
        assert!(at(Rect::new(400, 300, 1000, 1000)).b <= 300);
        assert!(work.contains_rect(at(monitor)));
        assert!(work.contains_rect(at(Rect::new(0, 960, 200, 1020))));
    }

    #[test]
    fn it_takes_the_place_of_the_bar_before_and_its_buttons_have_their_size() {
        let work = Rect::new(0, 0, 3840, 2080);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let layout = RecorderBarLayout::new(None, scale);
            for area in [work, Rect::new(0, 0, 40, 40), Rect::new(3700, 2000, 3840, 2080), Rect::new(1000, 500, 1900, 1200)] {
                let before = RecordBar::new(area, work, scale, false);
                let p = place(layout.panel, area, work, scale);
                assert_eq!((p.y, layout.panel.height()), (before.panel.t, before.panel.height()), "{area:?}");
                for r in [layout.pause, layout.stop, layout.discard] {
                    let button = before.buttons[0].rect;
                    assert_eq!((r.width(), r.height(), r.t + p.y), (button.width(), button.height(), button.t));
                }
            }
        }
    }

    #[test]
    fn tooltips_say_what_a_button_does_now_and_which_keys_do_the_same() {
        let stop = Hotkey::new(Modifiers::CTRL, Key::PrintScreen);
        let pause = Hotkey::new(Modifiers::ALT, Key::Char('P'));
        let tip = |button, state| tip_of(button, state, stop, pause);
        assert_eq!(tip(RecorderButton::Pause, RecorderState::Recording), format!("{} ({})", strings::pause(), pause.shown()));
        assert_eq!(tip(RecorderButton::Pause, RecorderState::Paused), format!("{} ({})", strings::resume(), pause.shown()));
        assert_eq!(tip(RecorderButton::Stop, RecorderState::Recording), format!("{} ({})", strings::stop_and_save(), stop.shown()));
        assert_eq!(tip(RecorderButton::Stop, RecorderState::Preparing), format!("{} ({})", strings::cancel_recording(), stop.shown()));
        assert_eq!(tip(RecorderButton::Discard, RecorderState::Recording), strings::discard_video());
        assert_eq!(tip(RecorderButton::Move, RecorderState::Recording), strings::move_bar());
        assert_eq!(tip_of(RecorderButton::Pause, RecorderState::Recording, stop, Hotkey::default()), strings::pause());
    }

    #[test]
    fn tray_dot_is_red_in_the_middle_and_clear_in_the_corners() {
        let mut pixels = [0; 16 * 16];
        draw_recording_dot(&mut pixels, 16);
        assert_eq!(pixels[0] >> 24, 0);
        let middle = pixels[8 * 16 + 8];
        assert_eq!(middle >> 24, 0xFF);
        assert_eq!(middle >> 16 & 0xFF, 0xFF);
        assert!(middle >> 8 & 0xFF < 0x80);
    }

    #[test]
    fn buttons_of_the_bar_work_only_when_they_mean_something() {
        use RecorderButton::{Discard, Move, None, Pause, Stop};
        use RecorderState::{Asking, Paused, Preparing, Recording, Saving};
        let bar = RecorderBarLayout::new(Option::None, 1.0);
        let at = |r: Rect, state| bar.button_at(Point::new((r.l + r.r) / 2, (r.t + r.b) / 2), state);
        assert_eq!(at(bar.pause, Preparing), None);
        assert_eq!(at(bar.pause, Recording), Pause);
        assert_eq!(at(bar.pause, Paused), Pause);
        assert_eq!(at(bar.pause, Saving), None);
        assert_eq!(at(bar.stop, Preparing), Stop); // cancels
        assert_eq!(at(bar.stop, Saving), None);
        assert_eq!(at(bar.time, Recording), None);
        assert_eq!(at(bar.discard, Preparing), None); // there is no video yet
        assert_eq!(at(bar.discard, Recording), Discard);
        assert_eq!(at(bar.discard, Paused), Discard);
        assert_eq!(at(bar.discard, Saving), None);
        assert!([bar.pause, bar.stop, bar.discard].iter().all(|&r| at(r, Asking) == None)); // the question comes first
        // The bar can be moved whatever it is doing.
        assert!(STATES.iter().all(|&state| at(bar.grip, state) == Move));
        assert!(!(bar.grip.intersects(bar.dot) || bar.dot.intersects(bar.time)));
        assert!(!(bar.pause.intersects(bar.stop) || bar.time.intersects(bar.pause) || bar.stop.intersects(bar.discard)));
        assert!(bar.panel.contains_rect(bar.discard));
    }

    #[test]
    fn the_bar_is_painted_in_every_state() {
        use RecorderButton::{Discard, Move, Pause, Stop};
        for scale in [1.0, 1.5] {
            for language in Language::ALL {
                strings::set_language(language);
                let bar = RecorderBarLayout::new(Some(strings::no_microphone().into()), scale);
                let over = [Move, Pause, Stop, Discard].map(|b| (RecorderState::Recording, b));
                let mut seen: Vec<Vec<u32>> = Vec::new();
                for (state, hover) in STATES.map(|s| (s, RecorderButton::None)).into_iter().chain(over) {
                    let mut picture = Bitmap::new(bar.panel.width(), bar.panel.height());
                    let mut s = picture.surface();
                    s.fill(bar.panel, bar::FILL);
                    bar.paint(&mut s, state, Duration::from_secs(65), hover);
                    let pixels = picture.to_vec();
                    assert!(!seen.contains(&pixels), "{state:?} {hover:?}");
                    seen.push(pixels);
                }
            }
        }
    }
}
