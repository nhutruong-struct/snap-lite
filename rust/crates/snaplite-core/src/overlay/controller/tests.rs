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

    /// What was asked for since the last time, without the search for regions and corners.
    fn requests(&mut self) -> Vec<Request> {
        self.asked.extend(self.o.take_requests());
        self.asked.drain(..).filter(|r| !matches!(r, Request::FindRegions(..) | Request::FindCorners(_))).collect()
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

/// Two monitors side by side, of which one is to be chosen.
fn choosing_a_monitor(with_taskbar: bool) -> (Session, [Rect; 2]) {
    let mut s = Session::with(1.0, Options { screens: Some(with_taskbar), windows: windows(&[FRONT]), ..Options::default() });
    let both = [Rect::new(0, 0, 500, 800), Rect::new(500, 100, 1280, 800)];
    s.o.monitors = both.iter().map(|&bounds| Monitor { bounds, work: Rect { b: bounds.b - TASKBAR, ..bounds }, scale: 1.0 }).collect();
    (s, both)
}

#[test]
fn a_click_captures_the_monitor_under_the_mouse_and_only_that_one() {
    for with_taskbar in [true, false] {
        let (mut s, both) = choosing_a_monitor(with_taskbar);
        let [left, right] = both.map(|m| if with_taskbar { m } else { Rect { b: m.b - TASKBAR, ..m } });
        s.o.mouse_move(at(900, 400), false);
        assert_eq!((s.o.target, s.o.cursor()), (right, Cursor::Hand));
        s.o.mouse_move(at(20, 790), false);
        assert_eq!(s.o.target, left, "also over its taskbar");
        assert!(s.o.start.is_none() && !s.o.crosshair.is_shown() && s.o.lens.rect.is_empty());
        assert_eq!(s.requests(), []);
        s.drag(600, 300, 600, 300);
        assert_eq!(s.requests(), [Request::Screen(right)]);
        // Where the button is let go counts, and letting go of one that was pressed before means nothing.
        s.drag(600, 300, 100, 300);
        assert_eq!(s.requests(), [Request::Screen(left)]);
        s.o.mouse_up(at(600, 300), false);
        assert_eq!(s.requests(), []);
        assert!(s.key(Key::Enter));
        assert_eq!(s.requests(), [Request::Screen(right)]);
    }
}

#[test]
fn choosing_a_monitor_offers_nothing_else() {
    let (mut s, _) = choosing_a_monitor(true);
    s.o.mouse_move(at(600, 300), false);
    for letter_key in ['A', 'F', 'R', 'C', 'P'] {
        assert!(!s.key(letter(letter_key)));
    }
    assert!(!s.command('A') && !s.command('C'));
    s.o.wheel(1);
    assert!(s.o.selection().is_empty());
    assert_eq!(s.requests(), []);
    s.o.right_click();
    s.key(Key::Escape);
    assert_eq!(s.requests(), [Request::Close, Request::Close]);
}

#[test]
fn the_monitor_that_a_click_captures_is_lit_and_says_so() {
    let (mut s, [left, right]) = choosing_a_monitor(true);
    s.o.mouse_move(at(900, 400), false);
    let lit = |s: &Session, r: Rect| s.render().at(at(r.l + 40, r.b - 60)) == s.o.image.at(at(r.l + 40, r.b - 60));
    assert!(lit(&s, right) && !lit(&s, left));
    assert!(right.contains_rect(s.o.tip.rect));
    s.o.take_dirty();
    s.o.mouse_move(at(100, 400), false);
    assert!(lit(&s, left) && !lit(&s, right) && left.contains_rect(s.o.tip.rect));
    let dirty: Vec<Rect> = s.o.take_dirty().collect();
    assert!([left, right].iter().all(|m| dirty.contains(m)));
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
fn a_ring_as_large_as_the_line_is_the_pointer_while_drawing() {
    let mut s = Session::new();
    s.drag(300, 200, 700, 500);
    let plain = s.render();
    let rings = |s: &mut Session| {
        s.o.take_dirty();
        s.o.brush.map(|b| b.bounds())
    };
    s.keys("A");
    s.o.mouse_move(at(500, 350), false);
    assert_eq!(s.o.cursor(), Cursor::None);
    let ring = rings(&mut s).unwrap();
    let seen = s.render();
    let is_red = |p: &Point| seen.at(*p) >> 16 & 255 > 0xE0 && seen.at(*p) >> 8 & 255 < 0x90;
    let red = (ring.l..ring.r).flat_map(|x| (ring.t..ring.b).map(move |y| at(x, y))).filter(is_red);
    assert!(red.count() > 20);
    assert_eq!(seen.at(at(500, 350)), plain.at(at(500, 350)), "the middle stays free");

    // As wide as the line once that is wider than the smallest ring, also while it draws and the mouse leaves the selection.
    s.o.wheel(9);
    assert!(rings(&mut s).unwrap().width() > ring.width());
    s.o.mouse_down(at(500, 350));
    assert!(rings(&mut s).is_some());
    s.o.mouse_move(at(900, 350), false);
    assert_eq!(s.o.cursor(), Cursor::None);
    assert!(rings(&mut s).unwrap().contains(at(900, 350)));
    // On the tip of the arrow it would hide how sharp that is.
    s.o.mouse_move(at(650, 250), false);
    assert_eq!((s.o.cursor(), rings(&mut s)), (Cursor::None, None));
    s.o.mouse_up(at(650, 250), false);
    assert_eq!(rings(&mut s), None);
    s.o.mouse_move(at(660, 300), false);
    assert!(rings(&mut s).is_some());
    s.o.mouse_move(at(900, 350), false);

    // Elsewhere the pointer is that of the system.
    assert_ne!(s.o.cursor(), Cursor::None);
    assert_eq!(rings(&mut s), None);
    s.hover(ButtonId::Undo);
    assert_eq!((s.o.cursor(), rings(&mut s)), (Cursor::Hand, None));
    s.o.mouse_move(at(600, 450), false);
    assert!(rings(&mut s).is_some());
    s.keys("T");
    assert_eq!((s.o.cursor(), rings(&mut s)), (Cursor::Text, None));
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

// ---- the magnifier keeps out of the way

fn lens_covers(s: &Session) -> Rect {
    s.o.lens.rect.intersect(s.o.selection().inflate(painter::frame_reach(1.0)))
}

#[test]
fn before_the_first_point_the_magnifier_is_not_where_the_area_will_be_dragged() {
    let mut s = Session::new();
    for x in (0..1280).step_by(40) {
        for y in (0..800).step_by(40) {
            s.o.mouse_move(at(x, y), false);
            let lens = s.o.lens.rect;
            // Over the start bar there is none; in the top left corner there is no other room.
            if lens.is_empty() || (x < 300 && y < 200) {
                continue;
            }
            assert!(s.monitor.contains_rect(lens), "({x}, {y}): {lens:?}");
            assert!(!lens.intersects(Rect { l: x, t: y, ..s.monitor }), "({x}, {y}): {lens:?} is below and to the right");
        }
    }
    // Also after it had no room there: at the top, and at the right edge.
    for from in [at(640, 400), at(100, 20), at(1275, 400)] {
        let mut s = Session::new();
        s.o.mouse_move(from, false);
        s.o.mouse_move(at(640, 400), false);
        assert_eq!(s.o.lens.quadrant, magnifier::Quadrant::TopRight, "from {from:?}");
    }
}

#[test]
fn while_dragging_the_magnifier_never_covers_the_area_in_any_direction_or_at_an_edge() {
    // Down and right, down and left, up and left, up and right; then along the edges, where one of the places is cut off.
    let free = [(900, 650), (300, 650), (300, 150), (900, 150), (1275, 450), (5, 450), (700, 795), (300, 5), (1000, 795), (1275, 300)];
    // Into a corner, where every place covers some of the area: there it only has to stay on the monitor and off the mouse.
    let corners = [(1275, 795), (5, 795), (5, 5), (1275, 5)];
    for (x, y) in free.into_iter().chain(corners) {
        let mut s = Session::new();
        s.o.mouse_down(at(640, 400));
        for i in 1..=12 {
            let mouse = at(640 + (x - 640) * i / 12, 400 + (y - 400) * i / 12);
            s.o.mouse_move(mouse, false);
            let lens = s.o.lens.rect;
            assert!(s.monitor.contains_rect(lens), "to ({x}, {y}): {lens:?}");
            assert!(!lens.intersects(Rect::at(mouse).inflate(5)), "to ({x}, {y}): {lens:?} hides the mouse at {mouse:?}");
            if free.contains(&(x, y)) {
                assert!(lens_covers(&s).is_empty(), "to ({x}, {y}): {lens:?} covers {:?}", s.o.selection());
            }
        }
    }
}

#[test]
fn the_magnifier_does_not_jump_to_and_fro_while_a_drag_is_nearly_straight() {
    let mut s = Session::new();
    s.o.mouse_down(at(640, 200));
    let mut places = vec![];
    // Down and to the left, a little more and a little less than the gap to the magnifier.
    for (i, dx) in [3, 30, 8, 35, 2, 25, 10, 40, 5].into_iter().enumerate() {
        s.o.mouse_move(at(640 - dx, 400 + i as i32 * 10), false);
        assert!(lens_covers(&s).is_empty());
        if places.last() != Some(&s.o.lens.quadrant) {
            places.push(s.o.lens.quadrant);
        }
    }
    assert_eq!(places, [magnifier::Quadrant::TopRight, magnifier::Quadrant::TopLeft]);
}

#[test]
fn the_magnifier_keeps_off_a_selection_whose_edges_are_dragged() {
    for (x, y, to) in
        [(300, 400, at(250, 420)), (900, 400, at(950, 380)), (600, 200, at(620, 150)), (600, 600, at(580, 650)), (300, 200, at(330, 240))]
    {
        let mut s = Session::new();
        s.drag(300, 200, 899, 599);
        s.o.mouse_down(at(x, y));
        s.o.mouse_move(to, false);
        assert!(!s.o.lens.rect.is_empty(), "({x}, {y})");
        assert!(lens_covers(&s).is_empty(), "({x}, {y}): {:?} covers {:?}", s.o.lens.rect, s.o.selection());
    }
}

// ---- marks that were drawn can be chosen, moved and deleted

/// The picture with these marks drawn from scratch, one after the other.
fn from_scratch(shapes: Vec<Shape>) -> Vec<u32> {
    let mut fresh = Session::new();
    let mut history = History::default();
    shapes.into_iter().for_each(|shape| _ = history.apply(&mut fresh.o.image, shape));
    fresh.pixels()
}

fn as_drawn(s: &Session) -> bool {
    s.pixels() == from_scratch(s.o.history.shapes())
}

/// An area with a box, a highlighter over it, a part hidden over both, an arrow and two numbers.
fn with_marks() -> Session {
    let mut s = Session::new();
    s.drag(40, 60, 1200, 700);
    s.pick(ButtonId::Box);
    s.drag(200, 150, 500, 400);
    s.pick(ButtonId::Marker);
    s.drag(150, 300, 700, 320);
    s.pick(ButtonId::Pixelate);
    s.drag(450, 350, 650, 450);
    s.pick(ButtonId::Arrow);
    s.drag(600, 200, 800, 500);
    s.pick(ButtonId::Step);
    s.drag(300, 550, 300, 550);
    s.drag(400, 550, 400, 550);
    s.o.set_tool(None);
    assert_eq!(s.o.history.shapes().len(), 6);
    s
}

fn steps(s: &Session) -> Vec<i32> {
    s.o.history.shapes().iter().filter_map(|m| if let Shape::Step { number, .. } = m { Some(*number) } else { None }).collect()
}

#[test]
fn a_mark_moves_under_and_over_others_as_if_it_had_been_drawn_there() {
    let mut s = with_marks();
    let before = s.pixels();
    assert!(as_drawn(&s));
    // The box, by its left side, under the highlighter and what is hidden.
    let was = s.o.history.shapes()[0].bounds();
    s.drag(201, 250, 261, 280);
    assert_eq!(s.o.history.shapes()[0].bounds(), was.offset(60, 30));
    assert!(as_drawn(&s));
    let moved = s.pixels();
    s.command('Z');
    assert!(s.pixels() == before);
    s.command('Y');
    assert!(s.pixels() == moved);

    // What is hidden, onto the arrow and back over the box.
    s.drag(560, 380, 660, 420);
    assert!(as_drawn(&s));
    s.drag(660, 420, 500, 300);
    assert!(as_drawn(&s));
    s.command('Z');
    s.command('Z');
    assert!(s.pixels() == moved);
}

#[test]
fn a_mark_is_deleted_with_its_button_or_a_key_and_comes_back_with_undo() {
    let mut s = with_marks();
    let all = s.pixels();
    let pixelate = s.o.history.mark_at(at(550, 420), 0.0);
    s.drag(550, 420, 550, 420);
    assert_eq!(s.o.chosen, pixelate);
    s.key(Key::Delete);
    assert_eq!((s.o.chosen, s.o.history.shapes().len()), (None, 5));
    assert!(as_drawn(&s));
    s.command('Z');
    assert!(s.pixels() == all);
    s.command('Y');
    assert!(as_drawn(&s) && s.o.history.shapes().len() == 5);

    // Backspace deletes too; the numbers that are left stay as they are, and the next one is after the highest.
    s.drag(300, 550, 300, 550);
    s.key(Key::Backspace);
    assert_eq!(steps(&s), [2]);
    s.keys("N");
    s.drag(700, 600, 700, 600);
    assert_eq!(steps(&s), [2, 3]);

    // The button deletes when it is let go over it, not elsewhere.
    s.o.set_tool(None);
    s.drag(700, 600, 700, 600);
    let button = s.o.delete_button().unwrap();
    let on = at(button.l + button.width() / 2, button.t + button.height() / 2);
    s.o.mouse_move(on, false);
    assert!(s.o.over_delete);
    assert_eq!(s.o.cursor(), Cursor::Hand);
    assert_eq!(s.o.tip.text, strings::delete_mark());
    s.o.mouse_down(on);
    s.o.mouse_up(at(1000, 650), false);
    assert_eq!(steps(&s), [2, 3]);
    s.o.mouse_move(on, false);
    s.o.mouse_down(on);
    s.o.mouse_up(on, false);
    assert_eq!(steps(&s), [2]);
    assert!(s.o.chosen.is_none() && as_drawn(&s));
}

#[test]
fn with_a_tool_a_click_on_a_mark_chooses_it_and_a_drag_from_it_draws() {
    let mut s = Session::new();
    s.drag(40, 60, 1200, 700);
    s.pick(ButtonId::Step);
    s.drag(300, 300, 300, 300);
    s.drag(305, 302, 305, 302);
    assert_eq!(steps(&s), [1]);
    assert!(s.o.chosen.is_some());
    // While one is chosen a click elsewhere only lets go of it; the next one stamps.
    s.drag(600, 300, 600, 300);
    assert_eq!((steps(&s), s.o.chosen), (vec![1], None));
    s.drag(600, 300, 600, 300);
    assert_eq!(steps(&s), [1, 2]);

    // An arrow that starts on a box is drawn, the box stays.
    s.pick(ButtonId::Box);
    s.drag(100, 400, 300, 550);
    s.pick(ButtonId::Arrow);
    s.drag(100, 450, 500, 650);
    assert_eq!(s.o.history.shapes().len(), 4);
    assert!(s.o.chosen.is_none());
    // Where both are, the arrow is on top; once chosen it moves, though a tool is on.
    s.drag(300, 550, 300, 550);
    assert_eq!(s.o.chosen, s.o.history.mark_at(at(500, 650), 0.0));
    assert_eq!(s.o.cursor(), Cursor::Move);
    let arrow = s.o.history.shapes()[3].bounds();
    s.drag(300, 550, 330, 520);
    assert_eq!(s.o.history.shapes()[3].bounds(), arrow.offset(30, -30));
    assert_eq!(s.o.history.shapes().len(), 4);
    assert!(as_drawn(&s));

    // A text is begun by a click as before, and on a mark only after a drag.
    s.pick(ButtonId::Text);
    s.drag(600, 300, 600, 300);
    assert!(!s.o.is_typing() && s.o.chosen.is_some());
    s.drag(800, 300, 800, 300);
    assert!(!s.o.is_typing() && s.o.chosen.is_none());
    s.drag(800, 300, 800, 300);
    assert!(s.o.is_typing());
    s.key(Key::Escape);
    s.drag(600, 300, 610, 310);
    assert!(s.o.is_typing());
}

#[test]
fn without_a_tool_a_mark_is_moved_at_once_and_the_pointer_says_so() {
    let mut s = with_marks();
    s.o.mouse_move(at(800, 650), false);
    assert_eq!(s.o.cursor(), Cursor::Move); // the selection
    s.o.mouse_move(at(201, 250), false);
    assert_eq!(s.o.cursor(), Cursor::Hand);
    s.o.mouse_move(at(350, 250), false);
    assert_eq!(s.o.cursor(), Cursor::Move); // in the empty middle of the box is the selection again
    let sel = s.o.selection();
    s.drag(201, 250, 221, 250);
    assert_eq!(s.o.selection(), sel);
    assert!(s.o.chosen.is_some());
    s.o.mouse_move(at(221, 250), false);
    assert_eq!(s.o.cursor(), Cursor::Move);
    s.keys("R");
    s.o.mouse_move(at(221, 250), false);
    assert_eq!(s.o.cursor(), Cursor::Move); // chosen: it moves
    s.o.mouse_move(at(605, 210), false);
    assert_eq!(s.o.cursor(), Cursor::None); // not chosen: a drag draws
    // A mark is not dragged out of the selection, where it could not be clicked again.
    s.o.set_tool(None);
    s.drag(221, 250, -500, 250);
    assert!(s.o.history.shapes()[0].bounds().intersects(sel));
}

#[test]
fn keys_move_and_delete_the_chosen_mark_but_belong_to_a_text_while_typing() {
    let mut s = with_marks();
    let was = s.o.history.shapes()[0].bounds();
    s.drag(201, 250, 201, 250);
    s.key(Key::Right);
    s.key(Key::Right);
    s.o.key_down(Key::Down, Held::SHIFT);
    assert_eq!(s.o.history.shapes()[0].bounds(), was.offset(2, 10));
    assert_eq!(s.o.selection(), Rect::new(40, 60, 1201, 701));
    assert!(as_drawn(&s));
    s.command('Z'); // all of it at once
    assert_eq!(s.o.history.shapes()[0].bounds(), was);
    assert!(s.o.chosen.is_some());
    // Esc lets go of it, the next one closes.
    s.key(Key::Escape);
    assert!(s.o.chosen.is_none() && s.requests().is_empty());
    s.key(Key::Right);
    assert_eq!(s.o.selection(), Rect::new(41, 60, 1202, 701));
    s.key(Key::Left);
    s.key(Key::Escape);
    assert_eq!(s.requests(), [Request::Close]);

    let mut s = with_marks();
    s.drag(201, 250, 201, 250);
    s.keys("T");
    s.drag(900, 600, 900, 600); // lets go of the box
    s.drag(900, 600, 900, 600);
    assert!(s.o.is_typing() && s.o.chosen.is_none());
    s.o.type_text("ab");
    s.key(Key::Backspace);
    assert_eq!(s.o.typed().unwrap().0, "a");
    assert_eq!(s.o.history.shapes().len(), 6);
}

#[test]
fn copies_never_have_the_frame_or_the_button_of_a_chosen_mark() {
    let options =
        Options { watermark: Watermark::new("© ABC"), stamp: Some(Stamp::new(StampPlace::TopRight, TIME)), ..Options::default() };
    let mut s = with_marks();
    let mut plain = Session::with(1.0, options);
    s.o.watermark = Watermark::new("© ABC");
    s.o.stamp = plain.o.stamp.take();
    let area = s.o.selection();
    let copied = |s: &mut Session| s.o.with_stamp(area, |image| image.crop(area).to_vec());
    let unchosen = copied(&mut s);
    s.drag(201, 250, 201, 250);
    let (frame, button) = s.o.chosen_parts().unwrap();
    let seen = s.render();
    assert!(
        seen.at(at(frame.l, frame.t + 2)) != s.pixel(frame.l, frame.t + 2)
            || seen.at(at(frame.l, frame.t + 6)) != s.pixel(frame.l, frame.t + 6)
    );
    assert_ne!(
        seen.at(at(button.l + button.width() / 2, button.t + button.height() / 2)),
        s.pixel(button.l + button.width() / 2, button.t + button.height() / 2)
    );
    assert!(copied(&mut s) == unchosen);
    assert!(as_drawn(&s));
    s.command('C');
    assert_eq!(s.requests(), [Request::Copy(area)]);
}

#[test]
fn repainting_only_dirty_areas_holds_for_choosing_moving_and_deleting_marks() {
    for scale in [1.0, 2.0] {
        let mut r = Replay::new(Session::with(scale, Options::default()));
        r.drag(40, 60, 1200, 700);
        for (c, from, to) in
            [('R', (200, 150), (500, 400)), ('H', (150, 300), (700, 320)), ('B', (450, 350), (650, 450)), ('A', (600, 200), (800, 500))]
        {
            r.check(|s| _ = s.key(letter(c)));
            r.drag(from.0, from.1, to.0, to.1);
        }
        r.check(|s| s.o.set_tool(None));
        r.moves(&[(201, 250), (350, 250)]);
        r.drag(201, 250, 300, 330); // the box
        r.check(|s| _ = s.key(Key::Left));
        r.check(|s| _ = s.o.key_down(Key::Up, Held::SHIFT));
        let button = r.s.o.delete_button().unwrap();
        let on = (button.l + 2, button.t + button.height() / 2);
        r.moves(&[on, (on.0 + 40, on.1 + 40), on]);
        r.drag(560, 400, 560, 400); // what is hidden
        r.check(|s| _ = s.key(Key::Delete));
        r.check(|s| _ = s.command('Z'));
        r.check(|s| _ = s.command('Z'));
        r.check(|s| _ = s.command('Y'));
        r.drag(700, 350, 700, 350); // the arrow
        let button = r.s.o.delete_button().unwrap();
        let on = (button.l + button.width() / 2, button.t + button.height() / 2);
        r.moves(&[on]);
        r.check(|s| s.o.mouse_down(at(on.0, on.1)));
        r.check(|s| s.o.mouse_up(at(on.0, on.1), false));
        r.drag(560, 400, 600, 640); // moved while the mouse is down, then let go of with Esc
        r.check(|s| s.o.mouse_down(at(600, 640)));
        r.moves(&[(640, 600), (700, 500)]);
        r.check(|s| _ = s.key(Key::Escape));
        r.check(|s| _ = s.key(Key::Escape));
        r.check(|s| s.o.right_click());
    }
}

/// How long a mark takes to follow the mouse on a large picture; run with `--release --ignored --nocapture`.
#[test]
#[ignore = "measures time"]
fn moving_a_mark_on_a_large_picture_is_fast() {
    let (w, h) = (5120, 2880);
    let mut image = Bitmap::new(w, h);
    image.iter_mut().enumerate().for_each(|(i, p)| *p = (i as u32).wrapping_mul(2_654_435_761) & 0xFF_FFFF);
    let monitors = vec![Monitor { bounds: image.bounds(), work: image.bounds(), scale: 2.0 }];
    let mut o = Overlay::new(image, DrawingStyle::default(), monitors, Options::default());
    let mut screen = Bitmap::new(w, h);
    let gesture = |o: &mut Overlay, from: Point, to: Point| {
        o.mouse_down(from);
        o.mouse_move(to, false);
        o.mouse_up(to, false);
    };
    gesture(&mut o, at(100, 100), at(5000, 2800));
    for (key, from, to) in [
        ('R', at(800, 600), at(2400, 1800)),
        ('H', at(600, 1000), at(3000, 1100)),
        ('B', at(1500, 1500), at(2200, 2000)),
        ('A', at(500, 500), at(3500, 2500)),
    ] {
        o.key_down(Key::Char(key), Held::NONE);
        gesture(&mut o, from, to);
    }
    for (key, x) in [('N', 4000), ('N', 4200), ('V', 4400), ('P', 4600)] {
        o.key_down(Key::Char(key), Held::NONE);
        gesture(&mut o, at(x, 300), at(x + 50, 400));
    }
    o.set_tool(None);
    o.paint(&mut screen.surface());
    o.take_dirty();
    // The large box, by its left side, through the highlighter, what is hidden and the arrow.
    o.mouse_down(at(801, 1200));
    let mut slowest = std::time::Duration::ZERO;
    let mut total = std::time::Duration::ZERO;
    for i in 1..=60 {
        let started = std::time::Instant::now();
        o.mouse_move(at(801 + 6 * i, 1200 + 4 * i), false);
        let dirty: Vec<Rect> = o.take_dirty().collect();
        for r in dirty {
            o.paint(&mut screen.surface().clip(r));
        }
        let took = started.elapsed();
        (slowest, total) = (slowest.max(took), total + took);
    }
    o.mouse_up(at(1161, 1440), false);
    println!("a box of 1600 × 1200 on {w} × {h}: {:?} on average, {slowest:?} at most", total / 60);
    // A small mark.
    o.mouse_down(at(4025, 325));
    let started = std::time::Instant::now();
    for i in 1..=60 {
        o.mouse_move(at(4025 - 5 * i, 325 + 5 * i), false);
        let dirty: Vec<Rect> = o.take_dirty().collect();
        for r in dirty {
            o.paint(&mut screen.surface().clip(r));
        }
    }
    println!("a number: {:?} on average", started.elapsed() / 60);
}

#[test]
fn a_window_that_was_clicked_is_cut_at_its_corners_and_nothing_else_is() {
    let (front, back) = (Rect::new(700, 100, 1000, 400), Rect::new(200, 200, 800, 600));
    let start = || {
        let mut s = Session::with(1.0, Options { windows: windows(&[front, back]), ..Options::default() });
        s.o.mouse_move(at(300, 400), false);
        s
    };
    let cut = |s: &mut Session, area: Rect| {
        s.o.with_corners(area, |image, cutout| cutout.pixels(image).filter(|(_, c)| *c == 0).map(|(p, _)| p).collect::<Vec<_>>())
    };
    let mut s = start();
    s.drag(300, 400, 300, 400);
    let window = AppWindow { handle: 2, bounds: back };
    assert!(s.o.take_requests().contains(&Request::FindCorners(window)));
    assert!(cut(&mut s, back).is_empty(), "they are not known yet");
    s.o.corners_found(9, Corners::round(back, 10.0));
    assert!(cut(&mut s, back).is_empty(), "those of another window");
    s.o.corners_found(window.handle, Corners::round(back, 10.0));
    let outside = cut(&mut s, back);
    assert!(outside.contains(&at(200, 200)) && outside.contains(&at(200, 599)) && outside.contains(&at(799, 599)));
    assert!(!outside.contains(&at(799, 200)), "the other window is in front of this corner");

    // What is drawn over a corner stays, until it is undone.
    s.pick(ButtonId::Box);
    s.drag(260, 260, 201, 201);
    let drawn = cut(&mut s, back);
    assert!(drawn.len() < outside.len() && drawn.contains(&at(799, 599)), "{} of {}", drawn.len(), outside.len());
    assert!(s.command('Z'));
    assert_eq!(cut(&mut s, back), outside);

    // The same with its key.
    let mut s = start();
    assert!(s.key(letter('A')));
    s.o.corners_found(window.handle, Corners::round(back, 10.0));
    assert_eq!(cut(&mut s, back), outside);

    // Another area, though the window is in it, is what the screen showed.
    let mut s = start();
    s.drag(300, 400, 300, 400);
    s.o.corners_found(window.handle, Corners::round(back, 10.0));
    s.key(Key::Right);
    let moved = s.o.selection();
    assert!(moved != back && cut(&mut s, moved).is_empty());
    let mut s = start();
    s.drag(200, 200, 799, 599);
    assert_eq!((s.o.selection(), s.requests()), (back, vec![]), "drawn by hand");
}

#[test]
fn the_date_stays_on_a_corner_that_it_covers() {
    let back = Rect::new(200, 200, 800, 600);
    let cut = |stamp: Option<Stamp>| {
        let mut s = Session::with(1.0, Options { windows: windows(&[back]), stamp, ..Options::default() });
        s.o.mouse_move(at(300, 400), false);
        s.drag(300, 400, 300, 400);
        s.o.corners_found(1, Corners::round(back, 120.0));
        s.o.with_corners(back, |image, cutout| cutout.pixels(image).count())
    };
    assert!(cut(Some(Stamp::new(StampPlace::TopRight, TIME))) < cut(None));
}
