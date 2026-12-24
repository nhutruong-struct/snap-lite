//! The question whether to throw a video away: where its parts go, relative to its top left corner, and how it looks.

use crate::bar;
use crate::canvas::{Align, Canvas};
use crate::geometry::{Point, Rect, scaled};
use crate::icons::{self, Glyph};
use crate::pixels::Surface;
use crate::strings::{self, Language};
use crate::text::{self, Font};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Discard,
    Keep,
}

impl Answer {
    pub fn other(self) -> Self {
        if self == Self::Keep { Self::Discard } else { Self::Keep }
    }
}

pub struct DiscardLayout {
    pub panel: Rect,
    badge: Rect,
    text: Point,
    discard: Rect,
    keep: Rect,
    detail_text: String,
    keep_text: &'static str,
    scale: f32,
}

/// The semibold font has no Japanese characters, and those from others look patched together beside it.
fn heading(px: i32) -> Font {
    if strings::language() == Language::Japanese { Font::label(px) } else { Font::typed(px) }
}

impl DiscardLayout {
    /// `length` is how long the video is so far, as the bar shows it; `was_paused` whether the user had paused the recording
    /// before, so that it will not go on by itself.
    pub fn new(length: &str, was_paused: bool, scale: f32) -> Self {
        let px = |length| scaled(length, scale);
        let keep_text = if was_paused { strings::keep_video() } else { strings::resume() };
        let detail_text = strings::discard_detail(length);
        let (pad, title, button) = (px(22.0), heading(px(18.0)), heading(px(15.0)));
        let badge = Rect::from_size(pad, pad, px(44.0), px(44.0));
        let text = Point::new(badge.r + px(16.0), pad);
        let (detail_width, lines) = text::measure(&detail_text, Font::label(px(14.0)));
        let width = px(300.0).max(detail_width).max(text::width(strings::discard_question(), title));
        let (right, top) = (text.x + width, text.y + text::line_height(title) + px(8.0) + lines + px(22.0));
        let widest = text::width(strings::discard_video(), button).max(text::width(keep_text, button));
        let button_width = px(108.0).max(widest + px(40.0));
        let keep = Rect::from_size(right - button_width, top, button_width, px(36.0));
        let discard = keep.offset(-button_width - px(12.0), 0);
        let panel = Rect::new(0, 0, right + pad, keep.b + pad - px(4.0));
        Self { panel, badge, text, discard, keep, detail_text, keep_text, scale }
    }

    pub fn button_at(&self, p: Point) -> Option<Answer> {
        if self.discard.contains(p) {
            Some(Answer::Discard)
        } else if self.keep.contains(p) {
            Some(Answer::Keep)
        } else {
            None
        }
    }

    /// `focus` is the button that Enter presses.
    pub fn paint(&self, s: &mut Surface, focus: Answer, hover: Option<Answer>) {
        let scale = self.scale;
        let px = |length| scaled(length, scale);
        s.fill(self.panel, bar::FILL);
        {
            let g = &mut Canvas::new(s, Align::Edges);
            let badge = self.badge;
            g.bordered_rect(self.panel, 8.0 * scale, bar::FILL, bar::BORDER);
            let tint = 0x3300_0000 | bar::RED & 0x00FF_FFFF;
            g.fill_ellipse(tint, badge.l as f32, badge.t as f32, badge.width() as f32, badge.height() as f32);
            icons::draw(g, Glyph::Trash, badge, bar::RED, 1.2 * scale, 0);
            let discard = if hover == Some(Answer::Discard) { bar::RED_HOVER } else { bar::RED_FILL };
            g.round_rect(self.discard, 7.0 * scale, discard);
            g.round_rect(self.keep, 7.0 * scale, if hover == Some(Answer::Keep) { bar::PRESSED } else { bar::HOVER });
            let (r, off) = (if focus == Answer::Discard { self.discard } else { self.keep }, 2.5 * scale);
            let (x, y, w, h) = (r.l as f32 - off, r.t as f32 - off, r.width() as f32 + 2.0 * off, r.height() as f32 + 2.0 * off);
            g.round_frame(bar::ACCENT, 2.0 * scale, x, y, w, h, 9.0 * scale);
        }
        let (title, button, p) = (heading(px(18.0)), heading(px(15.0)), self.text);
        text::draw(s, strings::discard_question(), p.x, p.y, title, bar::INK);
        text::draw(s, &self.detail_text, p.x, p.y + text::line_height(title) + px(8.0), Font::label(px(14.0)), bar::INK_DIM);
        for (r, words, ink) in [(self.discard, strings::discard_video(), bar::WHITE), (self.keep, self.keep_text, bar::INK)] {
            let x = r.l + (r.width() - text::width(words, button)) / 2;
            text::draw(s, words, x, text::centre(r.t, r.height(), button), button, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::Bitmap;

    #[test]
    fn the_question_and_its_buttons_fit_in_every_language() {
        for (language, scale) in Language::ALL.into_iter().flat_map(|l| [1.0, 1.5, 2.0].map(|s| (l, s))) {
            strings::set_language(language);
            for was_paused in [false, true] {
                let d = DiscardLayout::new("01:23:45", was_paused, scale);
                assert!([d.badge, d.discard, d.keep].iter().all(|&r| d.panel.contains_rect(r)));
                assert!(!d.discard.intersects(d.keep) && !d.badge.intersects(d.discard));
                assert!(d.detail_text.contains("01:23:45"));
                let detail = text::measure(&d.detail_text, Font::label(scaled(14.0, scale))).0;
                assert!(d.text.x + detail <= d.panel.r - scaled(16.0, scale));
                assert!(d.panel.width() as f32 <= 640.0 * scale, "{language:?}: {} wide", d.panel.width());
                for (r, words) in [(d.discard, strings::discard_video()), (d.keep, d.keep_text)] {
                    assert!(text::width(words, heading(scaled(15.0, scale))) + scaled(40.0, scale) <= r.width());
                }

                let mut pictures = [None, Some(Answer::Discard), Some(Answer::Keep)].map(|hover| {
                    let mut picture = Bitmap::new(d.panel.width(), d.panel.height());
                    d.paint(&mut picture.surface(), Answer::Keep, hover);
                    picture.to_vec()
                });
                pictures.sort();
                assert!(pictures.windows(2).all(|p| p[0] != p[1]), "a button under the mouse looks different");
            }
        }
    }

    #[test]
    fn only_its_buttons_answer() {
        let d = DiscardLayout::new("00:00:05", false, 1.0);
        let middle = |r: Rect| Point::new((r.l + r.r) / 2, (r.t + r.b) / 2);
        assert_eq!(d.button_at(middle(d.discard)), Some(Answer::Discard));
        assert_eq!(d.button_at(middle(d.keep)), Some(Answer::Keep));
        assert_eq!(d.button_at(middle(d.badge)), None);
        assert_eq!(d.button_at(Point::new(1, 1)), None);
    }
}
