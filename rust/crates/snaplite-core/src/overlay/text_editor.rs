//! The text being typed on the image: content, caret and how both are drawn.

use std::ops::Range;

use crate::geometry::{Point, Rect};
use crate::pixels::Surface;
use crate::text::{self, Font};

use super::shapes::Shape;

pub struct TextEditor {
    position: Point,
    text: String,
    /// Where the next letter goes, in bytes.
    caret: usize,
    /// How many bytes before the caret an input method is still working on, and may replace.
    draft: usize,
    pub color: u32,
    pub size: i32,
    pub caret_visible: bool,
}

impl TextEditor {
    pub fn new(position: Point, color: u32, size: i32) -> Self {
        Self { position, text: String::new(), caret: 0, draft: 0, color, size, caret_visible: true }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    fn font(&self) -> Font {
        Font::typed(self.size)
    }

    pub fn bounds(&self) -> Rect {
        let (w, h) = text::measure(&self.text, self.font());
        Rect::from_size(self.position.x, self.position.y, w.max(self.size) + 2, h).inflate(self.size / 4 + 4)
    }

    fn line_start(&self) -> usize {
        self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1)
    }

    pub fn caret_position(&self) -> Point {
        let start = self.line_start();
        let line = self.text[..start].matches('\n').count() as i32;
        Point::new(
            self.position.x + text::width(&self.text[start..self.caret], self.font()),
            self.position.y + line * text::line_height(self.font()),
        )
    }

    /// Puts what an input method has made of the keys so far in the place of what it had made before. It is nothing once that is over.
    pub fn compose(&mut self, s: &str) {
        let start = self.caret - self.draft;
        self.text.replace_range(start..self.caret, s);
        (self.caret, self.draft) = (start + s.len(), s.len());
    }

    pub fn is_composing(&self) -> bool {
        self.draft > 0
    }

    /// What the input method was working on stays as it is.
    pub fn keep_draft(&mut self) {
        self.draft = 0;
    }

    /// All of it, with the caret and how many bytes before it are a draft: some input methods look at what is there already.
    pub fn content(&self) -> (&str, usize, usize) {
        (&self.text, self.caret, self.draft)
    }

    /// Puts a text in the place of any part, from and to a byte. It is what the input method works on from now on, if it is a draft.
    pub fn replace(&mut self, part: Range<usize>, s: &str, is_draft: bool) {
        let start = part.start;
        self.text.replace_range(part, s);
        (self.caret, self.draft) = (start + s.len(), if is_draft { s.len() } else { 0 });
    }

    pub fn insert(&mut self, s: &str) {
        // Text from a document or a web page can have ends of lines that a keyboard does not have.
        let s = s.replace("\r\n", "\n").replace(['\r', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'], "\n").replace('\t', "    ");
        self.text.insert_str(self.caret, &s);
        self.caret += s.len();
    }

    pub fn backspace(&mut self) {
        let end = self.caret;
        self.left();
        self.text.drain(self.caret..end);
    }

    pub fn delete(&mut self) {
        let start = self.caret;
        self.right();
        self.text.drain(start..self.caret);
        self.caret = start;
    }

    pub fn left(&mut self) {
        self.caret = self.text[..self.caret].char_indices().next_back().map_or(0, |(i, _)| i);
    }

    pub fn right(&mut self) {
        self.caret += self.text[self.caret..].chars().next().map_or(0, char::len_utf8);
    }

    pub fn home(&mut self) {
        self.caret = self.line_start();
    }

    pub fn end(&mut self) {
        self.caret += self.text[self.caret..].find('\n').unwrap_or(self.text.len() - self.caret);
    }

    pub fn into_shape(self) -> Shape {
        Shape::Text { position: self.position, text: self.text, color: self.color, size: self.size }
    }

    pub fn draw(&self, s: &mut Surface) {
        text::draw(s, &self.text, self.position.x, self.position.y, self.font(), self.color);
        if self.draft > 0 {
            let (end, thickness) = (self.caret_position(), (self.size / 14).max(1));
            let width = text::width(&self.text[self.line_start()..self.caret], self.font());
            let start = text::width(&self.text[self.line_start()..self.caret - self.draft], self.font());
            let y = end.y + text::line_height(self.font()) - thickness;
            s.fill(Rect::from_size(end.x - (width - start), y, width - start, thickness), self.color & 0x00FF_FFFF);
        }
        if !self.caret_visible {
            return;
        }
        let c = self.caret_position();
        let (height, w) = (text::line_height(self.font()), (self.size / 14).max(1));
        s.fill(Rect::from_size(c.x - 1, c.y, w + 2, height), 0);
        s.fill(Rect::from_size(c.x, c.y + 1, w, height - 2), 0x00FF_FFFF);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caret_is_on_the_line_where_pasted_text_ends() {
        for end in ["\n", "\r\n", "\r", "\u{c}", "\u{85}", "\u{2028}", "\u{2029}"] {
            let mut t = TextEditor::new(Point::new(50, 40), 0xFFFF_0000, 24);
            t.insert(&format!("first{end}x"));
            let font = Font::typed(24);
            assert_eq!(t.caret_position(), Point::new(50 + text::width("x", font), 40 + text::line_height(font)), "{end:?}");
        }
    }

    #[test]
    fn an_input_method_replaces_its_draft_until_it_is_done() {
        let mut t = TextEditor::new(Point::default(), 0, 20);
        t.insert("là t");
        t.left();
        for draft in ["V", "Vi", "Viê", "Việ", "Việt"] {
            t.compose(draft);
            assert!(t.is_composing());
        }
        assert_eq!(t.text(), "là Việtt");
        t.compose("");
        t.insert("Việt ");
        assert!(!t.is_composing());
        assert_eq!(t.text(), "là Việt t");
        t.compose("n");
        t.keep_draft();
        t.compose("");
        assert_eq!(t.text(), "là Việt nt");
    }

    #[test]
    fn an_input_method_can_change_letters_that_are_there_already() {
        let mut t = TextEditor::new(Point::default(), 0, 20);
        t.insert("tieng Viet");
        t.replace(7..10, "iệt", false);
        assert_eq!(t.content(), ("tieng Việt", 12, 0));
        t.replace(1..5, "iến", true);
        assert_eq!(t.content(), ("tiến Việt", 6, 5));
        t.compose("iếng");
        assert_eq!(t.content(), ("tiếng Việt", 7, 6));
    }

    #[test]
    fn a_letter_is_one_step_whatever_it_is_made_of() {
        let mut t = TextEditor::new(Point::default(), 0, 20);
        t.insert("aệ😀\nb");
        t.left();
        t.left();
        t.backspace();
        assert_eq!(t.text(), "aệ\nb");
        t.home();
        t.right();
        t.delete();
        assert_eq!(t.text(), "a\nb");
        t.end();
        t.insert("!");
        assert_eq!(t.text(), "a!\nb");
        (0..9).for_each(|_| t.right());
        t.delete();
        (0..9).for_each(|_| t.left());
        t.backspace();
        assert_eq!(t.text(), "a!\nb");
    }
}
