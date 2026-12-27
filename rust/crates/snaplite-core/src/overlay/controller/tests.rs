use super::super::shapes;
use super::*;
use crate::recording::setup::{COUNTDOWNS, GIF_FPS};
use crate::stamp::{Moment, StampPlace};
use crate::watermark::Watermark;

const TASKBAR: i32 = 48;
const TIME: Moment = Moment { year: 2026, month: 12, day: 24, hour: 9, minute: 5, second: 7 };

/// An overlay on one monitor, and what its window would have been asked for.
struct Session {
    o: Overlay,
    monitor: Rect,
    asked: Vec<Request>,
}

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y)
}

fn letter(c: char) -> Key {
    Key::Char(c)
}

fn windows(areas: &[Rect]) -> Vec<AppWindow> {
    areas.iter().zip(1..).map(|(&bounds, handle)| AppWindow { handle, bounds }).collect()
}

fn recording() -> Options {
    Options { setup: Some(RecordingSetup::default()), ..Options::default() }
}

impl Session {
    fn new() -> Self {
        Self::with(1.0, Options::default())
    }

    fn with(scale: f32, options: Options) -> Self {
        let mut image = Bitmap::new(1280, 800);
        let monitor = image.bounds();
        let mut s = image.surface();
        s.fill(monitor, 0x00E8_ECF0);
        s.fill(Rect::new(0, 0, 1280, 48), 0x002B_579A);
        for i in 0..14 {
            let row = format!("Row {}: account jane.doe - balance 12,345,678 - sample note", i + 1);
            text::draw(&mut s, &row, 60, 80 + i * 46, Font::label(22), 0xFF20_2830);
        }
        let monitors = vec![Monitor { bounds: monitor, work: Rect { b: monitor.b - TASKBAR, ..monitor }, scale }];
        let o = Overlay::new(image, DrawingStyle::default(), monitors, Options { magnify: true, ..options });
        Self { o, monitor, asked: Vec::new() }
    }

    /// What was asked for since the last time, without the search for regions.
    fn requests(&mut self) -> Vec<Request> {
        self.asked.extend(self.o.take_requests());
        self.asked.drain(..).filter(|r| !matches!(r, Request::FindRegions(..))).collect()
    }

    fn setup(&mut self) -> RecordingSetup {
        match self.requests().pop() {
            Some(Request::SetupChanged(setup)) => setup,
            other => panic!("{other:?}"),
        }
    }

    fn drag(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.o.mouse_down(at(x1, y1));
        for i in 1..=8 {
            self.o.mouse_move(at(x1 + (x2 - x1) * i / 8, y1 + (y2 - y1) * i / 8), false);
        }
        self.o.mouse_up(at(x2, y2), false);
    }

    fn click(&mut self, id: ButtonId) {
        let r = buttons::rect_of(self.o.buttons(), id);
        assert!(!r.is_empty(), "{id:?} is not shown");
        let p = at((r.l + r.r) / 2, (r.t + r.b) / 2);
        self.o.mouse_move(p, false);
        self.o.mouse_down(p);
        self.o.mouse_up(p, false);
    }

    /// With the mouse, as [`Self::click`]: from the list where the tool shares a button.
    fn pick(&mut self, tool: ButtonId) {
        if let Some(kind) = toolbar::kind_of(tool) {
            self.click(kind.more);
            let r = buttons::rect_of(&self.o.flyout.as_ref().unwrap().buttons, tool);
            self.o.mouse_move(at(r.l + 3, r.t + 3), false);
            self.o.mouse_down(at(r.l + 3, r.t + 3));
            self.o.mouse_up(at(r.l + 3, r.t + 3), false);
        } else {
            self.click(tool);
        }
        assert_eq!(self.o.tool, Some(tool));
        assert!(self.o.flyout.is_none());
    }

    fn hover(&mut self, id: ButtonId) -> &str {
        let r = buttons::rect_of(self.o.buttons(), id);
        self.o.mouse_move(at(r.l + 3, r.t + 3), false);
        &self.o.tip.text
    }

    fn key(&mut self, key: Key) -> bool {
        self.o.key_down(key, Held::NONE)
    }

    fn keys(&mut self, letters: &str) {
        for c in letters.chars() {
            assert!(self.key(letter(c)), "{c}");
        }
    }

    fn command(&mut self, c: char) -> bool {
        self.o.key_down(letter(c), Held::COMMAND)
    }

    fn pixels(&self) -> Vec<u32> {
        self.o.image.to_vec()
    }

    fn pixel(&self, x: i32, y: i32) -> u32 {
        self.o.image.at(at(x, y))
    }

    fn render(&self) -> Bitmap {
        let mut frame = Bitmap::new(1280, 800);
        self.o.paint(&mut frame.surface());
        frame
    }
}

#[test]
fn dragging_selects_the_pixels_from_corner_to_corner() {
    let mut s = Session::new();
    s.drag(100, 100, 499, 299);
    let area = Rect::new(100, 100, 500, 300);
    assert_eq!(s.o.selection(), area);
    s.command('C');
    assert_eq!(s.requests(), [Request::Copy(area)]);
}

#[test]
fn choosing_what_to_record_offers_no_drawing_and_records_on_enter_or_the_button() {
    let mut s = Session::with(1.0, recording());
    s.drag(101, 51, 420, 290);
    assert!(s.o.toolbar.is_none());
    let ids: Vec<ButtonId> = s.o.buttons().iter().map(|b| b.id).collect();
    assert_eq!(ids[ids.len() - 2..], [ButtonId::Record, ButtonId::Close]);
    assert!(!s.key(letter('B')) && !s.command('C') && !s.command('S'));
    assert_eq!(s.requests(), []);
    s.key(Key::Enter);
    assert_eq!(s.requests(), [Request::Record(Rect::new(101, 51, 421, 291))]);
    s.key(letter('F'));
    s.click(ButtonId::Record);
    assert_eq!(s.requests(), [Request::Record(s.monitor)]);
}

#[test]
fn what_goes_into_the_video_is_chosen_on_the_bar_with_the_mouse_or_a_key() {
    let mut s = Session::with(1.0, recording());
    assert!(!s.key(letter('M'))); // no bar yet, so nothing would show the change
    s.drag(300, 200, 900, 600);
    let was = RecordingSetup::default();
    s.click(ButtonId::Microphone);
    assert_eq!(s.setup(), RecordingSetup { microphone: true, ..was });
    for id in [ButtonId::SystemSound, ButtonId::Pointer, ButtonId::ClickMark, ButtonId::ClickSound] {
        s.click(id);
    }
    let all = RecordingSetup { microphone: true, system_sound: false, pointer: false, click_mark: true, click_sound: true, ..was };
    assert_eq!(s.setup(), all);
    s.keys("SMPHC");
    assert_eq!(s.setup(), was);

    let waits = COUNTDOWNS.map(|_| {
        s.key(letter('T'));
        s.setup().countdown
    });
    assert_eq!(waits, [5, 10, 0, 3]);
    s.click(ButtonId::FrameRate);
    assert_eq!(s.setup().fps, 60);
}

#[test]
fn clicks_are_no_choice_where_nobody_tells_of_them_and_what_was_chosen_stays() {
    let was = RecordingSetup { click_mark: true, ..RecordingSetup::default() };
    let mut s = Session::with(1.0, Options { setup: Some(was), clicks_unknown: true, ..Options::default() });
    s.drag(300, 200, 900, 600);
    let ids: Vec<ButtonId> = s.o.buttons().iter().map(|b| b.id).collect();
    assert_eq!(ids.len(), 8);
    assert!(!ids.contains(&ButtonId::ClickMark) && !ids.contains(&ButtonId::ClickSound));
    assert!(!s.key(letter('H')) && !s.key(letter('C')));
    assert_eq!(s.requests(), []);
    s.key(letter('M'));
    assert_eq!(s.setup(), RecordingSetup { microphone: true, ..was });
}

#[test]
fn a_gif_has_no_sound_and_what_was_chosen_for_videos_comes_back_with_them() {
    let mut s = Session::with(1.0, recording());
    s.drag(300, 200, 900, 600);
    s.keys("MCRG");
    let gif = s.setup();
    assert!(gif.gif);
    // Clicks and keys on what a GIF does not have change nothing.
    for id in [ButtonId::SystemSound, ButtonId::Microphone, ButtonId::ClickSound, ButtonId::FrameRate] {
        s.click(id);
        assert_eq!(s.setup(), gif);
    }
    s.keys("SMCR");
    assert_eq!(s.setup(), gif);
    let real = gif.effective();
    assert_eq!((real.fps, real.system_sound, real.microphone, real.click_sound, real.pointer), (GIF_FPS, false, false, false, true));
    s.click(ButtonId::Format);
    let video = s.setup();
    assert_eq!(video, RecordingSetup { microphone: true, click_sound: true, fps: 60, ..RecordingSetup::default() });
    assert_eq!(video, video.effective());
}

#[test]
fn the_tooltip_says_what_a_button_does_and_follows_what_is_chosen() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
        let mut s = Session::with(scale, recording());
        s.drag(300, 200, 900, 600);
        let ids: Vec<ButtonId> = s.o.buttons().iter().map(|b| b.id).collect();
        for id in ids {
            assert!(!s.hover(id).is_empty(), "{id:?}");
            let (tip, bar) = (s.o.tip.rect, s.o.bar_panel().unwrap());
            assert!(s.monitor.contains_rect(tip) && !tip.intersects(bar), "{id:?}: {tip:?}");
        }
        assert_eq!(s.hover(ButtonId::Microphone), "Ghi âm từ micro: đang tắt (M)");
        s.click(ButtonId::Microphone);
        assert_eq!(s.o.tip.text, "Ghi âm từ micro: đang bật (M)");
        // A key changes the text under the mouse too.
        s.keys("M");
        assert_eq!(s.o.tip.text, "Ghi âm từ micro: đang tắt (M)");

        assert_eq!(s.hover(ButtonId::Countdown), "Đếm ngược 3 giây trước khi quay (T)");
        s.click(ButtonId::Countdown);
        s.click(ButtonId::Countdown);
        assert_eq!(s.o.tip.text, "Đếm ngược 10 giây trước khi quay (T)");
        s.keys("HCR");
        s.click(ButtonId::Countdown);
        assert_eq!(s.o.tip.text, "Quay ngay, không đếm ngược (T)");
        assert_eq!(s.hover(ButtonId::FrameRate), "60 khung hình mỗi giây (R)");

        // In a GIF some choices mean nothing: the tooltip says why, and names no key.
        s.click(ButtonId::Format);
        assert!(s.o.tip.text.starts_with("Ảnh động GIF"));
        for id in [ButtonId::SystemSound, ButtonId::Microphone, ButtonId::ClickSound] {
            assert_eq!(s.hover(id), "Ảnh GIF không có tiếng");
        }
        assert_eq!(s.hover(ButtonId::FrameRate), format!("{GIF_FPS} khung hình mỗi giây"));
        s.o.mouse_move(at(600, 400), false);
        assert_eq!(s.o.tip.text, "");
    }
}

#[test]
fn dragging_backwards_and_past_the_edge_stays_inside_the_image() {
    let mut s = Session::new();
    s.drag(1200, 700, -50, -50);
    assert_eq!(s.o.selection(), Rect::new(0, 0, 1201, 701));
    s.drag(600, 400, 5000, 5000);
    assert_eq!(s.o.selection(), Rect::new(79, 99, 1280, 800));
}

#[test]
fn clicking_outside_keeps_the_selection_but_dragging_outside_replaces_it() {
    let mut s = Session::new();
    s.drag(300, 300, 499, 399);
    s.drag(50, 50, 50, 50);
    assert_eq!(s.o.selection(), Rect::new(300, 300, 500, 400));
    s.drag(50, 50, 149, 149);
    assert_eq!(s.o.selection(), Rect::new(50, 50, 150, 150));
}

#[test]
fn edges_and_corners_resize_and_may_cross_over() {
    let mut s = Session::new();
    s.drag(300, 300, 499, 399);
    s.drag(499, 350, 549, 350);
    assert_eq!(s.o.selection(), Rect::new(300, 300, 550, 400));
    s.drag(300, 300, 250, 280);
    assert_eq!(s.o.selection(), Rect::new(250, 280, 550, 400));
    s.drag(250, 340, 650, 340);
    assert_eq!(s.o.selection(), Rect::new(550, 280, 650, 400));
}

#[test]
fn arrow_keys_move_and_resize() {
    let mut s = Session::new();
    s.drag(0, 0, 99, 99);
    s.key(Key::Left);
    assert_eq!(s.o.selection(), Rect::new(0, 0, 100, 100));
    s.key(Key::Right);
    s.o.key_down(Key::Down, Held::SHIFT);
    assert_eq!(s.o.selection(), Rect::new(1, 0, 101, 101));
}

#[test]
fn every_drawing_tool_changes_the_image_and_undoes_exactly() {
    use ButtonId::*;
    for tool in [Pen, Line, Arrow, Box, Ellipse, Marker, Step, Tick, Cross, Pixelate] {
        let mut s = Session::new();
        s.drag(40, 60, 900, 600);
        let before = s.pixels();
        s.pick(tool);
        s.drag(100, 100, 600, 420);
        let after = s.pixels();
        assert!(before != after, "{tool:?}");
        s.command('Z');
        assert!(before == s.pixels(), "{tool:?}");
        s.command('Y');
        assert!(after == s.pixels(), "{tool:?}");
    }
}

/// What is seen while a shape is dragged is what is then in the picture.
#[test]
fn a_shape_looks_the_same_before_and_after_the_button_is_let_go() {
    use ButtonId::*;
    for tool in [Pen, Line, Arrow, Box, Ellipse, Marker, Step, Tick, Cross, Pixelate] {
        let mut s = Session::new();
        s.drag(40, 60, 900, 600);
        s.pick(tool);
        s.o.mouse_down(at(100, 100));
        s.o.mouse_move(at(410, 333), false);
        s.o.mouse_move(at(600, 420), false);
        let inside = |b: &Bitmap| (80..560).flat_map(|y| b.row(60, y, 800).to_vec()).collect::<Vec<u32>>();
        let dragged = inside(&s.render());
        s.o.mouse_up(at(600, 420), false);
        assert!(dragged == inside(&s.o.image), "{tool:?}");
    }
}

#[test]
fn typing_text_supports_vietnamese_japanese_editing_and_paste() {
    let mut s = Session::new();
    s.drag(40, 60, 900, 600);
    let before = s.pixels();
    s.click(ButtonId::Text);
    s.drag(700, 300, 700, 300);
    assert!(s.o.is_typing());
    "Lỗi ở đây 日本語x".chars().for_each(|c| s.o.type_text(&c.to_string()));
    s.key(Key::Backspace);
    s.requests();
    s.command('V');
    assert_eq!(s.requests(), [Request::Paste]);
    s.o.insert_text("\r\nline 2");
    assert!(!s.key(letter('P'))); // a letter, not the pen shortcut
    assert_eq!(s.o.tool, Some(ButtonId::Text));
    s.o.type_text("\r"); // comes with the key
    assert_eq!(s.o.typing.as_ref().unwrap().text(), "Lỗi ở đây 日本語\nline 2");
    s.key(Key::Escape);
    assert!(!s.o.is_typing());
    assert_eq!(s.requests(), []);
    assert!(before != s.pixels());
    s.command('Z');
    assert!(before == s.pixels());
}

#[test]
fn what_an_input_method_works_on_is_shown_and_never_lost() {
    let mut s = Session::new();
    s.drag(40, 60, 900, 600);
    s.click(ButtonId::Text);
    s.drag(700, 300, 700, 300);
    ["c", "ch", "cha", "chao", "chào"].iter().for_each(|draft| s.o.compose(draft));
    assert!(s.o.is_composing());
    s.o.type_text("chào ");
    assert!(!s.o.is_composing());
    s.o.compose("bạn");
    let text = |s: &Session| s.o.typing.as_ref().unwrap().text().to_owned();
    assert_eq!(text(&s), "chào bạn");
    s.key(Key::Left);
    assert!(!s.o.is_composing(), "the keys of the text end it");
    assert_eq!(text(&s), "chào bạn");
    s.key(Key::End);
    s.o.compose("nhé");
    s.drag(600, 500, 600, 500); // clicked elsewhere: another text begins
    assert!(!s.o.is_composing());
    assert_eq!(text(&s), "");
    s.o.compose("x"); // for the new one
    assert_eq!(text(&s), "x");
}

#[test]
fn copy_includes_text_that_is_still_being_typed() {
    let mut s = Session::new();
    s.drag(40, 60, 900, 600);
    let before = s.pixels();
    s.keys("T");
    s.drag(700, 300, 700, 300);
    s.o.type_text("abc");
    s.click(ButtonId::Copy);
    assert!(before != s.pixels());
    assert_eq!(s.requests(), [Request::Copy(s.o.selection())]);
}

#[test]
fn buttons_act_on_release_and_only_when_still_over_them() {
    let mut s = Session::new();
    s.drag(100, 100, 500, 300);
    let r = buttons::rect_of(s.o.buttons(), ButtonId::Close);
    let close = at(r.l + 5, r.t + 5);
    s.o.mouse_down(close);
    s.o.mouse_up(at(5, 5), false);
    s.o.mouse_down(close);
    assert_eq!(s.requests(), []);
    s.o.mouse_up(close, false);
    assert_eq!(s.requests(), [Request::Close]);
}

#[test]
fn pixelate_hides_the_text_under_it() {
    let mut s = Session::new();
    s.drag(40, 60, 900, 600);
    s.click(ButtonId::Pixelate);
    s.drag(60, 80, 500, 110);
    // Every block is one flat colour.
    let block = s.o.style().width * 2 + 6;
    for y in (84 / block * block..96).step_by(block as usize) {
        for x in (84 / block * block..480).step_by(block as usize) {
            assert_eq!(s.pixel(x, y), s.pixel(x + block - 1, y + block - 1));
        }
    }
}

#[test]
fn the_palette_changes_colour_and_width() {
    let mut s = Session::new();
    s.drag(100, 100, 900, 600);
    s.click(ButtonId::Color);
    let c = s.o.palette.as_ref().unwrap().color_cells[5];
    s.o.mouse_down(at(c.l + 5, c.t + 5));
    assert_eq!(s.o.style().color, COLORS[5]);
    assert!(s.o.palette.is_none());
    s.click(ButtonId::Color);
    let w = s.o.palette.as_ref().unwrap().width_cells[4];
    s.o.mouse_down(at(w.l + 5, w.t + 5));
    assert_eq!(s.o.style().width, 8);
}

#[test]
fn a_key_held_down_repeats_only_what_can_be_done_again() {
    let repeats = |key: Key, command: bool| Overlay::repeats(key, command);
    assert!(['A', 'R', 'F', 'Z'].into_iter().all(|c| !repeats(letter(c), false)));
    assert!(['A', 'C', 'S', 'P'].into_iter().all(|c| !repeats(letter(c), true)));
    assert!(['Z', 'Y', 'V'].into_iter().all(|c| repeats(letter(c), true)));
    assert!([Key::Left, Key::Down, Key::Backspace, Key::Delete].into_iter().all(|key| repeats(key, false)));
    assert!(!repeats(Key::Escape, false) && !repeats(Key::Escape, true));
}

/// The real window repaints only the areas that are reported. If one were missed the user would see leftovers, so a session is
/// replayed both ways and compared.
struct Replay {
    s: Session,
    screen: Bitmap,
    step: i32,
}

impl Replay {
    fn new(mut s: Session) -> Self {
        let screen = s.render();
        s.o.take_dirty();
        Self { s, screen, step: 0 }
    }

    fn check(&mut self, act: impl FnOnce(&mut Session)) {
        act(&mut self.s);
        let dirty: Vec<Rect> = self.s.o.take_dirty().collect();
        for r in dirty {
            self.s.o.paint(&mut self.screen.surface().clip(r));
        }
        let full = self.s.render();
        if let Some(i) = (0..full.len()).find(|&i| full[i] != self.screen[i]) {
            panic!("step {}: different at ({}, {})", self.step, i % 1280, i / 1280);
        }
        self.step += 1;
    }

    fn drag(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.check(|s| s.o.mouse_down(at(x1, y1)));
        for i in 1..=6 {
            self.check(|s| s.o.mouse_move(at(x1 + (x2 - x1) * i / 6, y1 + (y2 - y1) * i * i / 36), false));
        }
        self.check(|s| s.o.mouse_up(at(x2, y2), false));
    }

    fn moves(&mut self, points: &[(i32, i32)]) {
        points.iter().for_each(|&(x, y)| self.check(|s| s.o.mouse_move(at(x, y), false)));
    }

    fn over_buttons(&mut self, count: usize) {
        let places: Vec<(i32, i32)> = self.s.o.buttons().iter().take(count).map(|b| (b.rect.l + 4, b.rect.t + 4)).collect();
        self.moves(&places);
    }
}

#[test]
fn repainting_only_dirty_areas_gives_the_same_picture_as_repainting_everything() {
    for scale in [1.0, 1.75] {
        let place = if scale > 1.0 { StampPlace::TopLeft } else { StampPlace::Bottom };
        let mut r = Replay::new(Session::with(
            scale,
            Options {
                windows: windows(&[Rect::new(300, 100, 900, 500), Rect::new(0, 50, 1100, 800)]),
                last: Rect::new(700, 420, 1100, 700),
                stamp: Some(Stamp::new(place, TIME)),
                watermark: Watermark::new(if scale > 1.0 { "© ABC" } else { "" }),
                ..Options::default()
            },
        ));
        r.moves(&[(50, 10), (150, 60), (400, 200), (850, 480), (1200, 400), (1240, 40), (640, 35), (1279, 799), (0, 0), (400, 200)]);
        r.check(|s| s.keys("C"));
        r.check(|s| s.o.color_copied());
        r.moves(&[(401, 200)]);
        let found = [Rect::new(302, 102, 898, 498), Rect::new(310, 140, 700, 490), Rect::new(320, 190, 480, 220)];
        r.check(|s| s.o.regions_found(1, &found));
        [-1, 1, 1, -2].into_iter().for_each(|steps| r.check(|s| s.o.wheel(steps)));
        r.check(|s| s.o.regions_found(1, &found[1..2]));
        r.check(|s| s.o.wheel(3));
        r.drag(400, 200, 402, 201);
        assert_eq!(r.s.o.selection(), Rect::new(300, 100, 900, 500));
        r.moves(&[(150, 700)]);
        r.check(|s| s.o.right_click());
        r.drag(200, 150, 800, 600);
        r.drag(400, 400, 300, 350);
        r.drag(r.s.o.selection().r - 1, 400, 900, 400);
        for c in "PLAREHNVXB".chars() {
            r.check(|s| _ = s.key(letter(c)));
            r.drag(250, 200, 600, 420);
            r.check(|s| s.o.wheel(1));
        }
        r.check(|s| s.keys("T"));
        r.check(|s| s.o.mouse_down(at(300, 300)));
        r.check(|s| s.o.mouse_up(at(300, 300), false));
        for c in "Note\nẤn 押す".chars() {
            r.check(|s| if c == '\n' { _ = s.key(Key::Enter) } else { s.o.type_text(&c.to_string()) });
        }
        r.check(|s| s.o.blink_caret());
        r.check(|s| _ = s.key(Key::Home));
        r.check(|s| _ = s.key(Key::Delete));
        r.check(|s| s.o.wheel(-2));
        for more in [ButtonId::MoreForms, ButtonId::MoreForms, ButtonId::MoreMarks, ButtonId::MorePens] {
            r.check(|s| s.click(more));
        }
        let row = r.s.o.flyout.as_ref().unwrap().buttons[1].rect;
        r.moves(&[(row.l + 3, row.t - 3), (row.l + 3, row.t + 3)]);
        r.check(|s| s.o.mouse_down(at(row.l + 3, row.t + 3)));
        r.check(|s| s.click(ButtonId::MoreForms));
        r.check(|s| s.keys("E"));
        r.check(|s| s.click(ButtonId::Color));
        let cell = r.s.o.palette.as_ref().unwrap().color_cells[3];
        r.moves(&[(cell.l + 3, cell.t + 3)]);
        r.check(|s| s.o.mouse_down(at(cell.l + 3, cell.t + 3)));
        r.over_buttons(100);
        (0..11).for_each(|_| r.check(|s| _ = s.command('Z')));
        (0..4).for_each(|_| r.check(|s| _ = s.command('Y')));
        r.check(|s| _ = s.command('A'));
        r.check(|s| _ = s.key(Key::Right));
        r.check(|s| s.o.right_click());
        r.moves(&[(400, 200)]);
        r.check(|s| s.keys("R"));
        assert_eq!(r.s.o.selection(), Rect::new(700, 420, 1100, 700));
    }
}

#[test]
fn the_same_holds_while_choosing_what_to_record() {
    for scale in [1.0, 1.25] {
        let options = Options { windows: windows(&[Rect::new(300, 100, 900, 500)]), last: Rect::new(5, 5, 900, 90), ..recording() };
        let mut r = Replay::new(Session::with(scale, options));
        r.moves(&[(50, 700), (600, 300), (640, 30), (600, 300)]);
        r.check(|s| s.o.mouse_down(at(200, 200)));
        r.moves(&[(300, 300), (1000, 700), (900, 500)]);
        r.check(|s| s.o.mouse_up(at(900, 500), false));
        r.over_buttons(9);
        "SMPHCTRGGR".chars().for_each(|c| r.check(|s| _ = s.key(letter(c))));
        r.check(|s| s.o.right_click());
        r.check(|s| s.keys("R"));
    }
}

#[test]
fn the_magnifier_follows_the_mouse_while_aiming_and_copies_the_colour() {
    let mut s = Session::new();
    s.o.mouse_move(at(640, 20), false);
    assert!(s.o.lens.rect.is_empty()); // over the start bar there is nothing to aim at
    s.o.mouse_move(at(20, 20), false);
    assert!(!s.o.lens.rect.contains(at(20, 20)));
    s.requests();
    s.keys("C");
    assert_eq!(s.requests(), [Request::CopyColor("#2B579A".into())]);
    assert!(!s.o.lens.copied);
    s.o.color_copied();
    assert!(s.o.lens.copied);
    for corner in [at(0, 799), at(1279, 0), at(1279, 799)] {
        s.o.mouse_move(corner, false);
        assert!(s.monitor.contains_rect(s.o.lens.rect) && !s.o.lens.rect.contains(corner), "{corner:?}: {:?}", s.o.lens.rect);
    }

    s.o.mouse_down(at(200, 200));
    s.o.mouse_move(at(600, 500), false);
    assert!(!s.o.lens.rect.is_empty());
    s.o.mouse_up(at(600, 500), false);
    assert!(s.o.lens.rect.is_empty());
    s.o.mouse_down(at(400, 300)); // moving all of it needs no aim
    s.o.mouse_move(at(420, 320), false);
    assert!(s.o.lens.rect.is_empty());
    s.o.mouse_up(at(420, 320), false);
    s.o.mouse_down(at(620, 520));
    s.o.mouse_move(at(640, 540), false);
    assert!(!s.o.lens.rect.is_empty());
}

#[test]
fn the_last_area_can_be_chosen_again_with_the_button_or_a_key() {
    let of = |last: Rect| Session::with(1.0, Options { last, ..Options::default() });
    let last = Rect::new(100, 200, 700, 600);
    let mut s = of(last);
    s.o.mouse_move(at(900, 500), false);
    s.click(ButtonId::LastArea);
    assert_eq!(s.o.selection(), last);
    assert!(s.o.toolbar.is_some());
    s.o.right_click();
    s.keys("R");
    assert_eq!(s.o.selection(), last);
    s.keys("R");
    assert_eq!(s.o.tool, Some(ButtonId::Box)); // the same key is a tool once something is selected

    // Partly on a monitor that is gone since: what is left of it. Without one there is no button.
    let mut cut = of(Rect::new(1000, 700, 1600, 1100));
    cut.keys("R");
    assert_eq!(cut.o.selection(), Rect::new(1000, 700, 1280, 800));
    let mut none = of(Rect::new(3000, 0, 3100, 100));
    none.o.mouse_move(at(900, 500), false);
    assert!(none.o.buttons().iter().all(|b| b.id != ButtonId::LastArea));
    none.keys("R");
    assert!(none.o.selection().is_empty());
}

#[test]
fn tools_of_a_kind_share_a_button_that_shows_the_one_used_last() {
    let mut s = Session::new();
    s.drag(100, 100, 900, 600);
    assert_eq!(s.hover(ButtonId::Pen), strings::pen());
    s.pick(ButtonId::Marker);
    s.keys("X");
    let ids: Vec<ButtonId> = s.o.buttons().iter().map(|b| b.id).collect();
    assert!(ids.contains(&ButtonId::Marker) && ids.contains(&ButtonId::Cross));
    assert!(!ids.contains(&ButtonId::Pen) && !ids.contains(&ButtonId::Tick));
    // For the next capture too.
    assert_eq!(s.o.style().tools, [ButtonId::Marker, ButtonId::Arrow, ButtonId::Cross]);

    // The button itself turns the tool off and on, and the list always turns one on.
    s.click(ButtonId::Cross);
    assert_eq!(s.o.tool, None);
    s.pick(ButtonId::Cross);
    s.pick(ButtonId::Cross);

    // The list closes with the arrow, Esc, a click elsewhere and the palette.
    s.click(ButtonId::MoreMarks);
    s.click(ButtonId::MoreMarks);
    assert!(s.o.flyout.is_none());
    s.click(ButtonId::MoreMarks);
    s.key(Key::Escape);
    assert!(s.o.flyout.is_none() && s.requests().is_empty());
    s.click(ButtonId::MorePens);
    s.click(ButtonId::Color);
    assert!(s.o.flyout.is_none() && s.o.palette.is_some());
    s.click(ButtonId::MorePens);
    assert!(s.o.flyout.is_some() && s.o.palette.is_none());
    s.drag(1200, 20, 1200, 20);
    assert!(s.o.flyout.is_none());
}

#[test]
fn a_tick_is_green_and_a_cross_red_whatever_colour_is_chosen() {
    let mut s = Session::new();
    s.drag(40, 60, 900, 600);
    for (tool, color) in [('V', shapes::GREEN), ('X', shapes::RED)] {
        s.keys(&tool.to_string());
        s.drag(700, 300, 700, 300);
        // Both have a line a little to the lower left of the middle.
        let near = (690..700).flat_map(|x| (300..315).map(move |y| (x, y)));
        assert!(near.into_iter().any(|(x, y)| s.pixel(x, y) & 0xFF_FFFF == color & 0xFF_FFFF), "{tool}");
        s.command('Z');
    }
}

#[test]
fn two_lines_cross_the_monitor_at_the_mouse_while_aiming() {
    let mut s = Session::new();
    let lines = |s: &Session| s.o.crosshair.lines().map(|l| (l.width(), l.height()));
    s.o.mouse_move(at(640, 20), false);
    assert_eq!(lines(&s), [(0, 0); 2]); // over the start bar there is nothing to aim at
    s.o.mouse_move(at(200, 300), false);
    assert_eq!(lines(&s), [(1280, 1), (1, 800)]);
    let seen = s.render();
    let row: Vec<u32> = (900..916).map(|x| seen.at(at(x, 300)) & 0xFF_FFFF).collect();
    assert_eq!(row.iter().filter(|&&p| p == 0xFF_FFFF).count(), 8, "half of a dashed line is light");
    s.o.mouse_down(at(200, 300));
    s.o.mouse_move(at(600, 500), false);
    assert_eq!(s.o.crosshair.at, at(600, 500));
    s.o.mouse_up(at(600, 500), false);
    assert_eq!(lines(&s), [(0, 0); 2]);
    s.drag(400, 400, 420, 420); // moving all of it needs no aim
    assert_eq!(lines(&s), [(0, 0); 2]);
}

#[test]
fn a_plus_takes_the_place_of_the_pointer_while_aiming() {
    let mut s = Session::new();
    let row = |s: &mut Session, x: i32, y: i32| (x - 12..x + 13).map(|x| s.render().at(at(x, y)) & 0xFF_FFFF).collect::<Vec<_>>();
    let (white, black) = (0xFF_FFFF, 0);
    s.o.mouse_move(at(640, 20), false);
    assert_ne!(s.o.cursor(), Cursor::None); // over the start bar it is a pointer as usual
    s.o.mouse_move(at(200, 300), false);
    assert_eq!(s.o.cursor(), Cursor::None);
    let middle = row(&mut s, 200, 300);
    assert_eq!((middle[1], middle[23]), (white, white));
    assert!(middle[2..23].iter().all(|&p| p == black));
    let beside = row(&mut s, 200, 301);
    assert_eq!((beside[11], beside[12], beside[13]), (white, black, white));

    // While an area is dragged it lies over its frame, and nothing of it stays behind.
    s.o.mouse_down(at(200, 300));
    s.o.mouse_move(at(600, 500), false);
    assert_eq!(s.o.cursor(), Cursor::None);
    assert!(row(&mut s, 600, 500)[2..23].iter().all(|&p| p == black));
    s.o.mouse_move(at(640, 540), false);
    assert_ne!(row(&mut s, 600, 500)[12], black);
    s.o.mouse_up(at(640, 540), false);
    assert_ne!(s.o.cursor(), Cursor::None);
    assert_ne!(row(&mut s, 640, 540)[2], black);

    // In the corner of the monitor there is only a part of it.
    let mut s = Session::new();
    s.o.mouse_move(at(1279, 799), false);
    assert_eq!((s.render().at(at(1279, 799)) & 0xFF_FFFF, s.render().at(at(1278, 798)) & 0xFF_FFFF), (black, white));
}

#[test]
fn steps_are_numbered_one_after_the_other_also_after_undo() {
    let mut s = Session::new();
    s.drag(100, 100, 1000, 600);
    s.keys("N");
    (0..3).for_each(|i| s.drag(200 + i * 100, 300, 200 + i * 100, 300));
    let three = s.pixels();
    s.click(ButtonId::Undo);
    assert!(three != s.pixels());
    s.click(ButtonId::Redo);
    assert!(three == s.pixels());
    s.click(ButtonId::Undo);
    s.drag(400, 300, 400, 300);
    assert!(three == s.pixels()); // a 3 again, not a 4
    // It can be put in its place before the button is let go.
    s.o.mouse_down(at(500, 500));
    s.o.mouse_move(at(600, 400), false);
    s.o.mouse_up(at(600, 400), false);
    assert_ne!(three[400 * 1280 + 590], s.pixel(590, 400));
    assert_eq!(three[500 * 1280 + 500], s.pixel(500, 500));
}

#[test]
fn pinning_takes_the_selection_with_its_drawings() {
    let mut s = Session::new();
    s.command('P');
    assert_eq!(s.requests(), []);
    s.drag(100, 100, 499, 299);
    s.click(ButtonId::Pin);
    s.command('P');
    let pin = Request::Pin(Rect::new(100, 100, 500, 300));
    assert_eq!(s.requests(), [pin.clone(), pin]);
    assert_eq!(s.o.tool, None); // not the pen
}

const FRONT: Rect = Rect::new(300, 100, 900, 500);
const BACK: Rect = Rect::new(0, 50, 1100, 800);

fn with_windows(areas: &[Rect]) -> Session {
    Session::with(1.0, Options { windows: windows(areas), ..Options::default() })
}

#[test]
fn clicking_selects_the_front_window_under_the_mouse() {
    let mut s = with_windows(&[FRONT, BACK]);
    for (p, expected) in [(at(1200, 20), Rect::default()), (at(100, 700), BACK), (at(500, 300), FRONT)] {
        s.o.mouse_move(p, false);
        assert_eq!(s.o.target, expected);
    }
    s.o.mouse_down(at(500, 300));
    s.o.mouse_move(at(503, 304), false); // a click is rarely perfectly still
    s.o.mouse_up(at(503, 304), false);
    assert_eq!(s.o.selection(), FRONT);
    assert!(s.o.target.is_empty() && s.o.toolbar.is_some());
    s.key(Key::Enter);
    assert_eq!(s.requests(), [Request::Copy(FRONT)]);
}

#[test]
fn regions_inside_a_window_can_be_picked_and_resized_with_the_wheel() {
    let (side, item, page) = (Rect::new(300, 140, 500, 500), Rect::new(310, 200, 490, 230), Rect::new(500, 140, 900, 500));
    let mut s = with_windows(&[FRONT, BACK]);
    let go = |s: &mut Session, x: i32, y: i32, regions: &[Rect]| {
        s.o.mouse_move(at(x, y), false);
        let front = AppWindow { handle: 1, bounds: FRONT };
        assert_eq!(s.o.take_requests(), [Request::FindRegions(front, at(x, y))]);
        s.o.regions_found(1, regions);
    };

    s.o.mouse_move(at(400, 210), false);
    assert_eq!(s.o.target, FRONT); // until the app has answered
    go(&mut s, 400, 210, &[Rect::new(302, 102, 898, 498), side, item]);
    assert_eq!(s.o.target, side); // not the small item, nor the layer that is as good as the window
    for (steps, expected) in [(-1, item), (-5, item), (1, side)] {
        s.o.wheel(steps);
        assert_eq!(s.o.target, expected);
    }
    go(&mut s, 700, 300, &[page]);
    assert_eq!(s.o.target, page);

    // The whole window, once chosen, stays chosen while the mouse moves around in it.
    s.o.wheel(1);
    assert_eq!(s.o.target, FRONT);
    go(&mut s, 400, 210, &[side, item]);
    assert_eq!(s.o.target, FRONT);
    // It ends with the window, and a late answer about that window changes nothing.
    s.o.mouse_move(at(100, 700), false);
    s.o.regions_found(1, &[side]);
    assert_eq!(s.o.target, BACK);

    go(&mut s, 400, 210, &[side, item]);
    s.o.mouse_down(at(400, 210));
    s.o.regions_found(1, &[page]); // an answer while the button is down does not swap the target
    s.o.mouse_up(at(400, 210), false);
    assert_eq!(s.o.selection(), side);
    s.o.regions_found(1, &[page]);
    assert_eq!(s.o.selection(), side);
    assert!(s.o.target.is_empty());
}

#[test]
fn the_a_key_selects_the_whole_window_and_after_that_the_arrow_tool() {
    let mut s = with_windows(&[FRONT, BACK]);
    s.keys("A");
    assert!(s.o.selection().is_empty()); // the mouse has not been over a window yet
    s.o.mouse_move(at(400, 210), false);
    s.o.regions_found(1, &[Rect::new(300, 140, 500, 500)]);
    s.keys("A");
    assert_eq!((s.o.selection(), s.o.tool), (FRONT, None));
    s.keys("A");
    assert_eq!(s.o.tool, Some(ButtonId::Arrow));
}

#[test]
fn dragging_inside_a_window_selects_a_region_even_when_no_move_was_reported() {
    let mut s = with_windows(&[FRONT, BACK]);
    s.drag(400, 200, 600, 350);
    assert_eq!(s.o.selection(), Rect::new(400, 200, 601, 351));

    let mut s = with_windows(&[FRONT, BACK]);
    s.o.mouse_move(at(400, 200), false);
    s.o.mouse_down(at(400, 200));
    s.o.mouse_up(at(600, 350), false);
    assert_eq!(s.o.selection(), Rect::new(400, 200, 601, 351));
}

#[test]
fn clicking_where_there_is_no_window_selects_nothing() {
    let mut s = with_windows(&[FRONT]);
    s.drag(50, 50, 50, 50);
    assert!(s.o.selection().is_empty());
    assert_eq!(s.requests(), []);
}

#[test]
fn start_bar_and_keys_select_the_full_screen_with_or_without_the_taskbar() {
    let all = Rect::new(0, 0, 1280, 800);
    let work = Rect { b: 800 - TASKBAR, ..all };
    for (button, key, expected) in [(ButtonId::FullScreen, 'F', all), (ButtonId::NoTaskbar, 'W', work)] {
        let mut s = with_windows(&[FRONT, all]);
        s.o.mouse_move(at(1200, 700), false);
        assert_eq!(s.o.target, all);
        s.hover(button);
        assert!(s.o.target.is_empty()); // the bar covers the windows behind it
        assert_eq!(s.o.cursor(), Cursor::Hand);
        s.click(button);
        assert_eq!(s.o.selection(), expected);
        assert!(s.o.start.is_none());

        s.o.right_click();
        assert!(s.o.start.is_some());
        s.key(letter(key));
        assert_eq!(s.o.selection(), expected);
    }
}

#[test]
fn right_click_returns_to_choosing_and_keeps_drawings() {
    let mut s = with_windows(&[FRONT, BACK]);
    s.drag(500, 300, 500, 300);
    s.pick(ButtonId::Box);
    s.drag(400, 200, 600, 350);
    let drawn = s.pixel(500, 200);

    s.o.mouse_move(at(100, 700), false);
    s.o.right_click();
    assert!(s.o.selection().is_empty() && s.o.toolbar.is_none());
    assert_eq!((s.o.target, s.pixel(500, 200)), (BACK, drawn));

    s.drag(100, 700, 100, 700);
    assert_eq!(s.o.selection(), BACK);
    s.o.right_click();
    assert_eq!(s.requests(), []);
    s.o.right_click();
    assert_eq!(s.requests(), [Request::Close]);
}

#[test]
fn the_pointer_says_what_a_drag_would_do() {
    let mut s = Session::new();
    s.drag(300, 200, 700, 500);
    for (x, y, expected) in [
        (500, 350, Cursor::Move),
        (100, 100, Cursor::Cross),
        (300, 350, Cursor::SizeWE),
        (500, 500, Cursor::SizeNS),
        (300, 200, Cursor::SizeNWSE),
        (700, 500, Cursor::SizeNWSE),
        (700, 200, Cursor::SizeNESW),
    ] {
        s.o.mouse_move(at(x, y), false);
        assert_eq!(s.o.cursor(), expected, "({x}, {y})");
    }
    s.keys("T");
    s.o.mouse_move(at(500, 350), false);
    assert_eq!(s.o.cursor(), Cursor::Text);
}

#[test]
fn the_selection_shows_the_date_and_time_but_the_picture_has_it_only_in_the_copy() {
    let options = Options { stamp: Some(Stamp::new(StampPlace::TopRight, TIME)), ..Options::default() };
    let (mut with, mut without) = (Session::with(1.25, options), Session::with(1.25, Options::default()));
    with.drag(200, 150, 900, 600);
    without.drag(200, 150, 900, 600);
    let place = with.o.stamp.as_ref().unwrap().rect();
    let p = at((place.l + place.r) / 2, place.t + 2);
    assert_ne!(with.render().at(p), without.render().at(p));
    assert_eq!(with.pixel(p.x, p.y), without.pixel(p.x, p.y));
    let area = with.o.selection();
    assert_ne!(with.o.with_stamp(area, |image| image.at(p)), without.o.with_stamp(area, |image| image.at(p)));
}

#[test]
fn the_watermark_is_shown_once_the_selection_stands_and_is_in_every_copy() {
    let options = Options { watermark: Watermark::new("© ABC"), ..Options::default() };
    let (mut with, mut without) = (Session::with(1.0, options), Session::with(1.0, Options::default()));
    let differs = |a: &Bitmap, b: &Bitmap| a.iter().zip(b.iter()).any(|(a, b)| a != b);
    for s in [&mut with, &mut without] {
        s.o.mouse_down(at(200, 150));
        s.o.mouse_move(at(900, 600), false);
    }
    assert!(!differs(&with.render(), &without.render()), "it would slow down what follows the mouse");
    for s in [&mut with, &mut without] {
        s.o.mouse_up(at(900, 600), false);
    }
    assert!(differs(&with.render(), &without.render()));
    let area = with.o.selection();
    let before = with.o.image().to_vec();
    let copy = with.o.with_stamp(area, |image| image.to_vec());
    assert!(copy != before && with.o.image()[..] == before[..]);
}

#[test]
fn a_long_picture_is_offered_where_the_screen_can_be_looked_at_again_and_again() {
    let mut s = Session::with(1.0, Options { scrolls: true, ..Options::default() });
    s.key(letter('S'));
    assert_eq!(s.requests(), []); // nothing is chosen yet
    s.drag(300, 200, 899, 599);
    let area = Rect::new(300, 200, 900, 600);
    s.key(letter('S'));
    s.click(ButtonId::Scroll);
    assert_eq!(s.requests(), [Request::Scroll(area), Request::Scroll(area)]);

    let mut s = Session::new();
    s.drag(300, 200, 899, 599);
    s.key(letter('S'));
    assert_eq!(s.requests(), []);
    assert!(!s.o.buttons().iter().any(|b| b.id == ButtonId::Scroll));
}
