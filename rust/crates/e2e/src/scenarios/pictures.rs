//! From the shortcut to a picture on the clipboard or in a file.

use std::fs;

use snaplite_core::app::hotkey::Modifiers;
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::geometry::{Point, Rect, scaled};
use snaplite_core::input::Key;
use snaplite_core::overlay::buttons::ButtonId;
use snaplite_core::overlay::palette::{COLORS, Palette, WIDTHS};
use snaplite_core::overlay::shapes::{GREEN, RED};
use snaplite_core::pixels::Bitmap;

use crate::feature::Feature;
use crate::picture::{self, EXACT, PHOTO};
use crate::scene::{self, PART};
use crate::stage::{COMMAND, Done, NONE, Stage, expect, middle, pause, seconds, stamp_places};
use crate::{platform, video};

/// Odd on purpose: no edge lies on one of a square or of a point.
const AREA: Rect = Rect::from_size(103, 141, 701, 523);
/// How many pixels of text are as many as `at_double` at twice the usual size, where they were counted: text grows both ways.
fn text_pixels(s: &Stage, at_double: usize) -> usize {
    (at_double as f32 * s.display.scale * s.display.scale / 4.0) as usize
}

/// All of the picture of the scene.
fn whole(s: &Stage) -> Rect {
    Rect::from_size(0, 0, s.scene_area().width(), s.scene_area().height())
}

fn begin(s: &mut Stage) -> Done {
    s.show_scene()?;
    s.start()
}

pub fn copy(s: &mut Stage) -> Done {
    begin(s)?;
    s.capture(AREA)?;
    s.copy_and_compare(AREA, &[])?;
    // From the last corner to the first one.
    let (other, r) = (Rect::from_size(400, 300, 90, 60), s.on_screen(Rect::from_size(400, 300, 90, 60)));
    for by_button in [false, true] {
        s.open_overlay()?;
        s.drag(Point::new(r.r - 1, r.b - 1), Point::new(r.l, r.t))?;
        platform::fill_clipboard("nothing yet")?;
        if by_button {
            s.click_tool(other, ButtonId::Copy)?
        } else {
            s.key(Key::Char('C'), COMMAND)?
        }
        picture::expect_scene(&s.copied()?, other, &[], EXACT)?;
        s.wait_until_overlay_closed()?;
    }
    expect(s.pictures().is_empty(), "copying saved a file too")
}

pub fn save(s: &mut Stage) -> Done {
    begin(s)?;
    platform::fill_clipboard("as before")?;
    for (count, by_button) in [false, true].into_iter().enumerate() {
        s.capture(AREA)?;
        if by_button {
            s.click_tool(AREA, ButtonId::Save)?
        } else {
            s.key(Key::Char('S'), COMMAND)?
        }
        let file = s.saved_after(count)?;
        s.wait_until_overlay_closed()?;
        picture::expect_scene(&s.open_picture(&file)?, AREA, &[], EXACT)?;
    }
    expect(platform::text_on_clipboard().as_deref() == Some("as before"), "saving changed the clipboard")
}

pub fn save_dialog(s: &mut Stage) -> Done {
    s.settings.ask_where_to_save = true;
    begin(s)?;
    s.capture(AREA)?;
    s.key(Key::Char('S'), COMMAND)?;
    s.wait_for_dialog()?;
    expect(s.pictures().is_empty(), "it did not ask")?;
    s.key(Key::Escape, NONE)?;
    pause(seconds(1.0));
    expect(s.pictures().is_empty(), "it saved although that was cancelled")?;
    if !s.is_overlay_open() {
        s.capture(AREA)?;
    }
    s.key(Key::Char('S'), COMMAND)?;
    s.wait_for_dialog()?;
    s.key(Key::Enter, NONE)?;
    let file = s.saved_after(0)?;
    picture::expect_scene(&s.open_picture(&file)?, AREA, &[], EXACT)?;
    s.wait_until_overlay_closed()
}

pub fn save_jpg(s: &mut Stage) -> Done {
    s.settings.format = ImageFormat::Jpg;
    s.show_scene()?;
    let mut sizes = Vec::new();
    for (count, quality) in [95, 20].into_iter().enumerate() {
        s.settings.jpeg_quality = quality;
        s.start()?;
        s.capture(AREA)?;
        s.key(Key::Char('S'), COMMAND)?;
        s.saved_after(count)?;
        let files = s.pictures();
        let newest = files.iter().max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()).ok_or("no file")?;
        expect(newest.extension().is_some_and(|e| e == "jpg"), "it is no .jpg")?;
        sizes.push(fs::metadata(newest).map_err(|e| e.to_string())?.len());
        let png = s.folder.join("from-jpg.png");
        video::to_png(newest, &png)?;
        let shown = s.open_picture(&png)?;
        expect((shown.width(), shown.height()) == (AREA.width(), AREA.height()), "it has another size")?;
        // Blurred at the edges of the squares, so only their middles count.
        let middles = (6..40).flat_map(|x| (8..33).map(move |y| Point::new(x * 20 + 10, y * 20 + 10)));
        let near = if quality > 50 { PHOTO } else { 3 * PHOTO };
        let is_right = |p: &Point| picture::is_near(shown.at(Point::new(p.x - AREA.l, p.y - AREA.t)), scene::color_at(*p), near);
        let wrong = middles.filter(|p| AREA.contains(*p) && !is_right(p)).count();
        expect(wrong == 0, format!("{wrong} squares have another colour at quality {quality}"))?;
    }
    expect(sizes[1] * 2 < sizes[0], format!("the quality makes no difference: {sizes:?} bytes"))
}

pub fn leave(s: &mut Stage) -> Done {
    begin(s)?;
    platform::fill_clipboard("as before")?;
    // Esc ends all of it at once.
    s.capture(AREA)?;
    s.key(Key::Escape, NONE)?;
    s.wait_until_overlay_closed()?;
    // The right button goes back to choosing, and closes when nothing is chosen.
    s.capture(AREA)?;
    let at = middle(s.on_screen(AREA));
    s.right_click(at)?;
    expect(s.is_overlay_open(), "the first right click closed the overlay")?;
    s.select(PART)?;
    s.copy_and_compare(PART, &[])?;
    platform::fill_clipboard("as before")?;
    s.open_overlay()?;
    s.right_click(at)?;
    s.wait_until_overlay_closed()?;
    s.capture(AREA)?;
    s.click_tool(AREA, ButtonId::Close)?;
    s.wait_until_overlay_closed()?;
    expect(platform::text_on_clipboard().as_deref() == Some("as before"), "leaving changed the clipboard")?;
    expect(s.pictures().is_empty(), "leaving saved a file")
}

// ---- drawing

const TOOLS: [(ButtonId, char); 11] = [
    (ButtonId::Pen, 'P'),
    (ButtonId::Line, 'L'),
    (ButtonId::Arrow, 'A'),
    (ButtonId::Box, 'R'),
    (ButtonId::Ellipse, 'E'),
    (ButtonId::Marker, 'H'),
    (ButtonId::Text, 'T'),
    (ButtonId::Step, 'N'),
    (ButtonId::Pixelate, 'B'),
    (ButtonId::Tick, 'V'),
    (ButtonId::Cross, 'X'),
];
const BOARD: Rect = Rect::from_size(60, 120, 900, 600);

/// In three rows of three.
fn field(i: usize) -> Rect {
    Rect::from_size(BOARD.l + (i as i32 % 3) * 300, BOARD.t + (i as i32 / 3) * 200, 300, 200)
}

/// One for each tool, in three rows of four.
fn small_field(i: usize) -> Rect {
    Rect::from_size(BOARD.l + (i as i32 % 4) * 225, BOARD.t + (i as i32 / 4) * 200, 225, 200)
}

fn draw_all(s: &mut Stage, choose: fn(&mut Stage, ButtonId, char) -> Done) -> Done {
    begin(s)?;
    s.capture(BOARD)?;
    for (i, (tool, key)) in TOOLS.into_iter().enumerate() {
        choose(s, tool, key)?;
        let r = s.on_screen(small_field(i).inflate(-60));
        match tool {
            ButtonId::Text => {
                s.click(Point::new(r.l, middle(r).y))?;
                s.write("Abc")?;
                s.key(Key::Escape, NONE)?;
            }
            ButtonId::Step | ButtonId::Tick | ButtonId::Cross => s.click(middle(r))?,
            _ => s.drag(Point::new(r.l, r.t), Point::new(r.r - 1, r.b - 1))?,
        }
    }
    let picture = s.copy()?;
    // Only inside the fields.
    let used: Vec<Rect> = (0..TOOLS.len()).map(|i| small_field(i).inflate(-20)).collect();
    picture::expect_scene(&picture, BOARD, &used, EXACT)?;
    let style = s.settings.style;
    for (i, (tool, _)) in TOOLS.into_iter().enumerate() {
        let color = match tool {
            ButtonId::Tick => GREEN,
            ButtonId::Cross => RED,
            _ => style.color,
        };
        let changed = picture::count_changed(&picture, BOARD, small_field(i), EXACT);
        let colored = picture::count_colored(&picture, BOARD, small_field(i), color);
        let is_drawn = match tool {
            // Lets the picture through.
            ButtonId::Marker => changed > 2000 && colored < changed / 10,
            ButtonId::Pixelate => changed > 2000 && colored == 0,
            ButtonId::Text => colored > text_pixels(s, 150) && changed >= colored,
            _ => colored > 150 && changed >= colored,
        };
        expect(is_drawn, format!("{tool:?}: {changed} pixels changed, {colored} have the colour"))?;
    }
    Ok(())
}

pub fn draw_with_keys(s: &mut Stage) -> Done {
    draw_all(s, |s, _, key| s.letter(key))
}

pub fn draw_with_buttons(s: &mut Stage) -> Done {
    draw_all(s, |s, tool, _| s.click_tool(BOARD, tool))
}

/// With a program for typing Vietnamese, such as OpenKey, an `R` after an `A` becomes an `ả`.
pub fn change_tool(s: &mut Stage) -> Done {
    begin(s)?;
    let r = field(4).inflate(-60);
    let corner = Rect::from_size(r.r - 30, r.t - 5, 35, 30);
    for (keys, is_box) in [("AR", true), ("ER", true), ("RA", false), ("AAR", true), ("LAAL", true)] {
        s.capture(BOARD)?;
        keys.chars().try_for_each(|key| s.letter(key))?;
        let on = s.on_screen(r);
        // The last one goes from corner to corner the other way, so that a line passes there too.
        let (from, to) = if keys == "LAAL" { ((on.l, on.b - 1), (on.r - 1, on.t)) } else { ((on.l, on.t), (on.r - 1, on.b - 1)) };
        s.drag(Point::new(from.0, from.1), Point::new(to.0, to.1))?;
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        let (all, there) = [BOARD, corner].map(|part| picture::count_colored(&picture, BOARD, part, s.settings.style.color)).into();
        expect(all > 300, format!("{keys}: nothing is drawn"))?;
        expect((there > 50) == is_box, format!("{keys}: another tool draws, with {there} pixels in the corner"))?;
    }
    Ok(())
}

pub fn undo(s: &mut Stage) -> Done {
    begin(s)?;
    type Step = fn(&mut Stage, bool) -> Done;
    let by_key: Step = |s, back| s.key(Key::Char('Z'), if back { COMMAND } else { COMMAND | Modifiers::SHIFT });
    let by_other_key: Step = |s, back| s.key(Key::Char(if back { 'Z' } else { 'Y' }), COMMAND);
    let by_button: Step = |s, back| s.click_tool(BOARD, if back { ButtonId::Undo } else { ButtonId::Redo });
    for step in [by_key, by_other_key, by_button] {
        s.capture(BOARD)?;
        for (i, key) in [(0, 'R'), (4, 'L')] {
            s.letter(key)?;
            let r = s.on_screen(field(i).inflate(-60));
            s.drag(Point::new(r.l, r.t), Point::new(r.r - 1, r.b - 1))?;
        }
        step(s, true)?;
        step(s, true)?;
        step(s, false)?;
        // The box is there again, the line is not.
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        picture::expect_scene(&picture, BOARD, &[field(0).inflate(-40)], EXACT)?;
        expect(picture::count_colored(&picture, BOARD, field(0), s.settings.style.color) > 500, "redo brought nothing back")?;
    }
    Ok(())
}

/// A box dragged to another place without a tool, a line chosen with a click while its tool is on and deleted by its key. The
/// frame and the button of what is chosen are in no copy.
pub fn marks(s: &mut Stage) -> Done {
    begin(s)?;
    s.capture(BOARD)?;
    let (from, to) = (s.on_screen(field(0).inflate(-60)), field(2).inflate(-60));
    s.letter('R')?;
    s.drag(Point::new(from.l, from.t), Point::new(from.r - 1, from.b - 1))?;
    s.letter('R')?; // no tool: a drag on the box moves it at once
    let (side, there) = (Point::new(from.l, middle(from).y), s.on_screen(to));
    s.drag(side, Point::new(side.x + there.l - from.l, side.y + there.t - from.t))?;
    s.letter('L')?;
    let line = s.on_screen(field(4).inflate(-60));
    s.drag(Point::new(line.l, middle(line).y), Point::new(line.r - 1, middle(line).y))?;
    s.click(middle(line))?;
    s.key(Key::Delete, NONE)?;
    let picture = s.copy()?;
    s.wait_until_overlay_closed()?;
    let moved = to.inflate(12);
    picture::expect_scene(&picture, BOARD, &[moved], EXACT)?;
    expect(picture::count_colored(&picture, BOARD, moved, s.settings.style.color) > 500, "the box is not where it was dragged to")
}

pub fn palette(s: &mut Stage) -> Done {
    const COLOR: usize = 3;
    const MARKER: usize = 5;
    const WIDTH: usize = 4;
    begin(s)?;
    s.capture(BOARD)?;
    let ui = s.toolbar(BOARD);
    let palette = Palette::new(ui.rect_of(ButtonId::Color), ui.panel, s.display.bounds, s.display.scale);
    s.letter('L')?;
    s.click_tool(BOARD, ButtonId::Color)?;
    s.click(middle(palette.width_cells[WIDTH]))?;
    s.click(middle(palette.color_cells[COLOR]))?;
    let r = s.on_screen(field(4));
    s.drag(Point::new(r.l + 50, middle(r).y), Point::new(r.r - 50, middle(r).y))?;
    // The marker has a colour of its own; the wheel changes the width.
    s.letter('H')?;
    s.click_tool(BOARD, ButtonId::Color)?;
    s.click(middle(palette.color_cells[MARKER]))?;
    s.move_mouse(middle(r))?;
    s.wheel(1, NONE)?;
    let picture = s.copy()?;
    s.wait_until_overlay_closed()?;
    let column = Rect::from_size(middle(field(4)).x, field(4).t, 1, field(4).height());
    let (thick, wanted) = (picture::count_colored(&picture, BOARD, column, COLORS[COLOR]), scaled(WIDTHS[WIDTH] as f32, s.display.scale));
    expect((thick as i32 - wanted).abs() <= 2, format!("the line is {thick} pixels thick, not {wanted}"))?;
    s.quit()?;
    let kept = s.saved_settings().style;
    expect(kept.color == COLORS[COLOR], format!("the colour is not kept: {:06X}", kept.color))?;
    expect(kept.marker_color == COLORS[MARKER], format!("the colour of the marker is not kept: {:06X}", kept.marker_color))?;
    expect((kept.width - WIDTHS[WIDTH]).abs() == 1, format!("the wheel made the width {}", kept.width))
}

pub fn text(s: &mut Stage) -> Done {
    const LINES: [&str; 2] = ["Tiếng Việt", "日本語 ok"];
    begin(s)?;
    let at = Point::new(field(0).l + 60, field(0).t + 80);
    let place = |s: &mut Stage| -> Done {
        s.capture(BOARD)?;
        s.letter('T')?;
        let at = s.on_screen(Rect::at(at));
        s.click(Point::new(at.l, at.t))
    };
    let finish = |s: &mut Stage| -> Result<Bitmap, String> {
        // Copying ends the text too; Enter would only begin another line.
        platform::fill_clipboard("nothing yet")?;
        s.key(Key::Char('C'), COMMAND)?;
        let picture = s.copied()?;
        s.wait_until_overlay_closed()?;
        Ok(picture)
    };
    place(s)?;
    s.write(LINES[0])?;
    s.key(Key::Enter, NONE)?;
    s.write(LINES[1])?;
    let typed = finish(s)?;
    let colored = picture::count_colored(&typed, BOARD, BOARD, s.settings.style.color);
    let enough = text_pixels(s, 1500);
    expect(colored > enough, format!("only {colored} pixels have the colour of the text, not more than {enough}"))?;

    // The same by a detour: corrected, and with a letter in the middle that was forgotten.
    place(s)?;
    s.write("Tiếng Vit")?;
    s.key(Key::Left, NONE)?;
    s.write("ệx")?;
    s.key(Key::Backspace, NONE)?;
    s.key(Key::End, NONE)?;
    s.key(Key::Enter, NONE)?;
    s.write("本語 okk")?;
    s.key(Key::Left, NONE)?;
    s.key(Key::Delete, NONE)?;
    s.key(Key::Home, NONE)?;
    s.write("日")?;
    let corrected = finish(s)?;
    expect(corrected[..] == typed[..], "a corrected text does not look like the same one typed at once")?;

    // And from the clipboard.
    platform::fill_clipboard(&LINES.join("\n"))?;
    place(s)?;
    s.key(Key::Char('V'), COMMAND)?;
    pause(seconds(0.3));
    let pasted = finish(s)?;
    expect(pasted[..] == typed[..], "a pasted text does not look like the same one typed")
}

// ---- which area

pub fn change_area(s: &mut Stage) -> Done {
    begin(s)?;
    s.capture(AREA)?;
    let (r, c) = (s.on_screen(AREA), middle(s.on_screen(AREA)));
    // Moved by its middle.
    s.drag(c, Point::new(c.x + 37, c.y - 21))?;
    let mut now = AREA.offset(37, -21);
    // Its right and its lower edge, then its first corner.
    let r = r.offset(37, -21);
    s.drag(Point::new(r.r - 1, c.y), Point::new(r.r - 1 - 60, c.y))?;
    now.r -= 60;
    s.drag(Point::new(c.x, r.b - 1), Point::new(c.x, r.b - 1 + 44))?;
    now.b += 44;
    s.drag(Point::new(r.l, r.t), Point::new(r.l + 15, r.t + 25))?;
    (now.l, now.t) = (now.l + 15, now.t + 25);
    // Moved by the arrow keys, and resized with Shift.
    for key in [Key::Left, Key::Left, Key::Up, Key::Right, Key::Down, Key::Down] {
        s.key(key, NONE)?;
    }
    now = now.offset(-1, 1);
    for key in [Key::Right, Key::Right, Key::Down, Key::Left, Key::Up, Key::Up] {
        s.key(key, Modifiers::SHIFT)?;
    }
    now = Rect { r: now.r + 1, b: now.b - 1, ..now };
    s.copy_and_compare(now, &[])
}

pub fn whole_areas(s: &mut Stage) -> Done {
    begin(s)?;
    // So that there is a last one.
    s.capture(AREA)?;
    s.copy_and_compare(AREA, &[])?;
    let inside = middle(s.on_screen(AREA));
    let scene = whole(s);
    let expect_display = |s: &Stage, picture: &Bitmap, shown: Rect| -> Done {
        expect((picture.width(), picture.height()) == (shown.width(), shown.height()), "it is not as large as the display")?;
        let area = s.scene_area();
        let at = picture::find_scene(picture, scene);
        expect(at == Some(Point::new(area.l - shown.l, area.t - shown.t)), format!("the scene is at {at:?} in it"))
    };
    let (all, work) = (s.display.bounds, s.display.work);
    for (key, held, shown) in [('F', NONE, all), ('W', NONE, work), ('A', COMMAND, all)] {
        s.open_overlay()?;
        s.move_mouse(inside)?;
        s.key(Key::Char(key), held)?;
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        expect_display(s, &picture, shown).map_err(|e| format!("{key}: {e}"))?;
    }
    // The area before this one was the whole display, so another one first.
    s.capture(AREA)?;
    s.copy_and_compare(AREA, &[])?;
    s.open_overlay()?;
    s.letter('R')?;
    s.copy_and_compare(AREA, &[]).map_err(|e| format!("R: {e}"))?;

    // The buttons at the top of the display.
    for id in [ButtonId::LastArea, ButtonId::FullScreen, ButtonId::NoTaskbar] {
        s.open_overlay()?;
        s.move_mouse(inside)?;
        let bar = s.start_bar()?;
        s.click_button(&bar.buttons, id)?;
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        match id {
            ButtonId::LastArea => picture::expect_scene(&picture, AREA, &[], EXACT),
            ButtonId::FullScreen => expect_display(s, &picture, all),
            _ => expect_display(s, &picture, work),
        }
        .map_err(|e| format!("{id:?}: {e}"))?;
    }
    Ok(())
}

pub fn window(s: &mut Stage) -> Done {
    begin(s)?;
    let (scene, at) = (whole(s), s.on_screen(Rect::from_size(300, 700, 1, 1)));
    for by_key in [false, true] {
        s.open_overlay()?;
        s.move_mouse(Point::new(at.l, at.t))?;
        pause(seconds(0.4));
        if by_key {
            s.letter('A')?
        } else {
            s.click(Point::new(at.l, at.t))?
        }
        s.copy_and_compare(scene, &[])?;
    }
    Ok(())
}

/// The corners of the scene: larger than those of any window.
pub fn corners_of(scene: Rect) -> [Rect; 4] {
    const SIZE: i32 = 80;
    let (r, b) = (scene.r - SIZE, scene.b - SIZE);
    [(scene.l, scene.t), (r, scene.t), (scene.l, b), (r, b)].map(|(l, t)| Rect::from_size(l, t, SIZE, SIZE))
}

/// Whether all four corners of a PNG file with the whole scene are transparent, and nothing else is.
pub fn expect_clear_corners(file: &[u8], scene: Rect) -> Done {
    let alpha = picture::alpha_of(file)?;
    expect(alpha.len() == scene.width() as usize * scene.height() as usize, "the picture has another size than the window")?;
    let places = corners_of(scene);
    let mut clear = [0; 4];
    for (i, _) in alpha.iter().enumerate().filter(|(_, a)| **a < 255) {
        let p = Point::new(scene.l + i as i32 % scene.width(), scene.t + i as i32 / scene.width());
        let corner = places.iter().position(|c| c.contains(p)).ok_or(format!("{},{} is not opaque", p.x, p.y))?;
        clear[corner] += 1;
    }
    let row = scene.width() as usize;
    let tips = [0, row - 1, alpha.len() - row, alpha.len() - 1].map(|i| alpha[i]);
    expect(tips == [0; 4], format!("the pixels at the four tips have the alpha {tips:?}"))?;
    // All are the same, but for a pixel here and there.
    let (least, most) = (clear.iter().min().unwrap_or(&0), clear.iter().max().unwrap_or(&0));
    expect(*least > 8 && most - least <= 12, format!("the corners have {clear:?} pixels that are not opaque"))
}

pub fn corners(s: &mut Stage) -> Done {
    s.show_round_scene()?;
    s.start()?;
    let (scene, at) = (whole(s), s.on_screen(Rect::from_size(300, 700, 1, 1)));
    let round = corners_of(scene);
    for (count, by_key) in [false, true].into_iter().enumerate() {
        s.open_overlay()?;
        s.move_mouse(Point::new(at.l, at.t))?;
        pause(seconds(0.4));
        if by_key {
            s.letter('A')?
        } else {
            s.click(Point::new(at.l, at.t))?
        }
        // At once: the picture has to wait for the corners.
        s.key(Key::Char('S'), COMMAND)?;
        let file = fs::read(s.saved_after(count)?).map_err(|e| e.to_string())?;
        s.wait_until_overlay_closed()?;
        expect_clear_corners(&file, scene)?;
        picture::expect_scene(&picture::from_png(&file)?, scene, &round, EXACT)?;
    }
    // Copied, it is the same where programs ask for it.
    s.open_overlay()?;
    s.click(Point::new(at.l, at.t))?;
    let copy = s.copy()?;
    s.wait_until_overlay_closed()?;
    picture::expect_scene(&copy, scene, &round, EXACT)?;
    if let Some(file) = platform::png_on_clipboard() {
        expect_clear_corners(&file, scene).map_err(|e| format!("on the clipboard: {e}"))?;
    } else {
        return Err("there is no PNG on the clipboard".into());
    }
    // An area that was drawn by hand is what the screen showed.
    let inside = Rect { r: scene.r - 200, ..scene };
    s.capture(inside)?;
    s.key(Key::Char('S'), COMMAND)?;
    let file = fs::read(s.saved_after(2)?).map_err(|e| e.to_string())?;
    expect(picture::alpha_of(&file)?.iter().all(|&a| a == 255), "an area that is no window has transparent pixels")
}

pub fn part(s: &mut Stage) -> Done {
    begin(s)?;
    let at = middle(s.on_screen(PART));
    s.open_overlay()?;
    s.move_mouse(at)?;
    pause(seconds(1.0)); // the app is asked about it
    s.click(at)?;
    s.copy_and_compare(PART, &[])?;
    // The wheel goes to what is around it, and back. Which way is larger, is up to the settings of the system.
    let mut sizes = Vec::new();
    for steps in [3, -3] {
        s.open_overlay()?;
        s.move_mouse(at)?;
        pause(seconds(1.0));
        s.wheel(steps, NONE)?;
        s.click(at)?;
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        sizes.push((picture.width(), picture.height()));
    }
    let scene = whole(s);
    expect(sizes.contains(&(scene.width(), scene.height())), format!("the wheel does not lead to the window: {sizes:?}"))?;
    expect(sizes.contains(&(PART.width(), PART.height())), format!("the wheel does not lead to the part: {sizes:?}"))
}

pub fn color(s: &mut Stage) -> Done {
    begin(s)?;
    s.open_overlay()?;
    for p in [Point::new(333, 444), Point::new(700, 250)] {
        let at = s.on_screen(Rect::at(p));
        s.move_mouse(Point::new(at.l, at.t))?;
        s.letter('C')?;
        pause(seconds(0.2));
        let text = platform::text_on_clipboard().unwrap_or_default();
        let color = text.strip_prefix('#').and_then(|t| u32::from_str_radix(t, 16).ok()).ok_or(format!("no colour: {text}"))?;
        expect(picture::is_near(color, scene::color_at(p), EXACT), format!("{text} is not the colour at {},{}", p.x, p.y))?;
    }
    s.leave_overlay()
}

pub fn magnifier(s: &mut Stage) -> Done {
    s.show_scene()?;
    let at = Point::new(300, 300);
    // Where it is shown: beside the mouse and above it, out of the way of an area that is dragged down.
    let beside = Rect::from_size(at.x + 60, at.y - 160, 160, 100);
    for on in [true, false] {
        s.settings.magnifier = on;
        s.start()?;
        s.open_overlay()?;
        let mouse = s.on_screen(Rect::at(at));
        s.move_mouse(Point::new(mouse.l, mouse.t))?;
        pause(seconds(0.5));
        // It repeats the pixels at the mouse, so there are fewer colours than in as much of the scene, and none is where it was.
        let photo = s.photograph(s.on_screen(beside), if on { "with.png" } else { "without.png" })?;
        let changed = overlay_changed(&photo, beside);
        s.leave_overlay()?;
        let share = changed * 100 / photo.len();
        expect(
            if on { share > 40 } else { share < 5 },
            format!("with the magnifier {on}, {share}% of the pixels beside the mouse are others"),
        )?;
    }
    Ok(())
}

/// How many pixels of a part of the scene the open overlay shows otherwise than it shows the scene. That is bright where the overlay knows
/// the scene as the window under the mouse, and else dimmed.
fn overlay_changed(photo: &Bitmap, part: Rect) -> usize {
    if platform::missing(Feature::PickWindows).is_none() {
        picture::count_changed(photo, part, part, PHOTO)
    } else {
        picture::count_changed_dimmed(photo, part, part, PHOTO)
    }
}

/// The dashed lines through the mouse that go all over the display, and the plus where they meet.
pub fn crosshair(s: &mut Stage) -> Done {
    begin(s)?;
    s.open_overlay()?;
    let at = Point::new(300, 500);
    let mouse = s.on_screen(Rect::at(at));
    s.move_mouse(Point::new(mouse.l, mouse.t))?;
    pause(seconds(0.5));
    let along = [Rect::from_size(at.x + 400, at.y - 2, 300, 5), Rect::from_size(at.x - 2, at.y - 380, 5, 250)];
    for (part, name) in along.into_iter().zip(["across.png", "down.png"]) {
        // Beside it, on the left and below: the magnifier is above and to the right of the mouse.
        for (part, is_line) in [(part, true), (part.offset(-20, 20), false)] {
            let photo = s.photograph(s.on_screen(part), name)?;
            let changed = overlay_changed(&photo, part);
            let length = part.width().max(part.height()) as usize;
            expect(
                (changed > length / 2) == is_line,
                format!("{name}: {changed} pixels beside {length} are others, a line there: {is_line}"),
            )?;
        }
    }
    // Black arms, with white on both sides of each. How thick they are depends on the display.
    let photo = s.photograph(s.on_screen(Rect::from_size(at.x - 10, at.y - 10, 21, 21)), "plus.png")?;
    let brightness = |x: i32, y: i32| (photo.at(Point::new(x, y)) >> 8) & 0xFF;
    for (along, sides) in
        [((3, 10), [(0, -1), (0, 1)]), ((17, 10), [(0, -1), (0, 1)]), ((10, 3), [(-1, 0), (1, 0)]), ((10, 17), [(-1, 0), (1, 0)])]
    {
        for (dx, dy) in sides {
            let away: Vec<u32> = (0..8).map(|d| brightness(along.0 + d * dx, along.1 + d * dy)).collect();
            let beside = away.iter().find(|&&b| b > 60);
            expect(away[0] < 60 && beside.is_some_and(|&b| b > 200), format!("a plus at the mouse, from {along:?} away: {away:?}"))?;
        }
    }
    s.leave_overlay()
}

/// The area of the last picture, also after SnapLite was closed in between. That of the last video is another one.
pub fn last_area(s: &mut Stage) -> Done {
    begin(s)?;
    s.capture(AREA)?;
    s.copy_and_compare(AREA, &[])?;
    s.quit()?;
    let kept = s.saved_settings();
    expect(kept.last_area.width() == AREA.width() && kept.last_video_area.is_empty(), format!("{:?} is kept", kept.last_area))?;
    s.settings = kept;
    s.start()?;
    s.open_overlay()?;
    s.letter('R')?;
    s.copy_and_compare(AREA, &[])
}

// ---- what else is in a picture

/// Whether each quarter of a part has some of it, and yet most of the picture can be seen.
pub fn expect_watermark(picture: &Bitmap, part: Rect, near: u32) -> Done {
    let (w, h) = (part.width() / 2, part.height() / 2);
    for (x, y) in [(0, 0), (w, 0), (0, h), (w, h)] {
        let quarter = Rect::from_size(part.l + x, part.t + y, w, h);
        let share = picture::count_changed(picture, part, quarter, near) * 100 / (w * h) as usize;
        expect((1..50).contains(&share), format!("{share}% of the pixels at {},{} are others", quarter.l, quarter.t))?;
    }
    Ok(())
}

pub fn watermark(s: &mut Stage) -> Done {
    s.settings.watermark_text = "© SnapLite 2026".into();
    begin(s)?;
    s.capture(AREA)?;
    s.copy_and_compare(AREA, &[]).map_err(|e| format!("it is switched off: {e}"))?;
    s.settings.watermark = true;
    s.start()?;
    s.capture(AREA)?;
    expect_watermark(&s.copy()?, AREA, EXACT)?;
    s.wait_until_overlay_closed()?;
    s.capture(AREA)?;
    s.key(Key::Char('S'), COMMAND)?;
    let file = s.saved_after(0)?;
    expect_watermark(&s.open_picture(&file)?, AREA, EXACT).map_err(|e| format!("in the file: {e}"))
}

pub fn scroll(s: &mut Stage) -> Done {
    use snaplite_core::scroll::bar::ScrollButton::{Cancel, Copy, Save};
    s.show_scrolling_scene()?;
    s.start()?;
    // All of it, from wherever it was when the first look was taken.
    s.capture(AREA)?;
    s.click_tool(AREA, ButtonId::Scroll)?;
    s.wait_until_overlay_closed()?;
    pause(seconds(1.5 + scene::SCROLL_TIME * 1.2));
    platform::fill_clipboard("nothing yet")?;
    s.click_scroll_bar(Copy)?;
    let picture = s.copied()?;
    s.wait_for_no_window("the bar stays")?;
    picture::expect_scene(&picture, Rect { b: AREA.b + scene::SCROLLED, ..AREA }, &[], EXACT)?;

    // To a file.
    s.capture(AREA)?;
    s.letter('S')?;
    s.wait_until_overlay_closed()?;
    pause(seconds(1.5 + scene::SCROLL_TIME * 1.2));
    s.click_scroll_bar(Save)?;
    let file = s.saved_after(0)?;
    picture::expect_scene(&s.open_picture(&file)?, Rect { b: AREA.b + scene::SCROLLED, ..AREA }, &[], EXACT)?;
    s.wait_for_no_window("the bar stays")?;

    // The shortcut that opens the overlay ends it too.
    s.capture(AREA)?;
    s.letter('S')?;
    s.wait_until_overlay_closed()?;
    pause(seconds(1.5));
    platform::fill_clipboard("nothing yet")?;
    s.shortcut(s.settings.region_hotkey);
    let picture = s.copied()?;
    expect(picture.width() == AREA.width() && picture.height() >= AREA.height(), "another picture comes with the shortcut")?;
    s.wait_for_no_window("the bar stays after the shortcut")?;

    s.capture(AREA)?;
    s.letter('S')?;
    s.wait_until_overlay_closed()?;
    pause(seconds(1.0));
    platform::fill_clipboard("nothing yet")?;
    s.click_scroll_bar(Cancel)?;
    s.wait_for_no_window("the bar stays after cancelling")?;
    pause(seconds(0.5));
    expect(platform::picture_on_clipboard().is_none() && s.pictures().len() == 1, "there is a picture although it was cancelled")
}

pub fn stamp(s: &mut Stage) -> Done {
    use snaplite_core::stamp::StampPlace::*;
    s.show_scene()?;
    let (w, h) = (AREA.width() / 2, AREA.height() / 2);
    for place in stamp_places() {
        s.settings.image_stamp = place;
        s.start()?;
        s.capture(AREA)?;
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        let (x, y) = match place {
            TopLeft => (0, 0),
            Top => (w / 2, 0),
            TopRight => (w, 0),
            BottomLeft => (0, h),
            Bottom => (w / 2, h),
            _ => (w, h),
        };
        let quarter = Rect::from_size(AREA.l + x, AREA.t + y, w + 1, h + 1);
        picture::expect_scene(&picture, AREA, &[quarter], EXACT).map_err(|e| format!("{place:?}: {e}"))?;
        let changed = picture::count_changed(&picture, AREA, quarter, EXACT);
        expect(changed > 1500, format!("{place:?}: only {changed} pixels are others"))?;
    }
    Ok(())
}

pub fn pointer(s: &mut Stage) -> Done {
    s.show_scene()?;
    let at = Point::new(500, 400);
    let around = Rect::from_size(at.x - 60, at.y - 60, 140, 140);
    for on in [true, false] {
        s.settings.capture_cursor = on;
        s.start()?;
        let mouse = s.on_screen(Rect::at(at));
        s.move_mouse(Point::new(mouse.l, mouse.t))?;
        pause(seconds(0.3));
        s.capture(AREA)?;
        let picture = s.copy()?;
        s.wait_until_overlay_closed()?;
        picture::expect_scene(&picture, AREA, &[around], EXACT)?;
        let changed = picture::count_changed(&picture, AREA, around, EXACT);
        expect((changed > 60) == on, format!("with the pointer {on}, {changed} pixels are others where it was"))?;
    }
    Ok(())
}

/// Every display in turn: by the shortcut alone where there is one, by a click on it where there are several.
fn take_screen(s: &mut Stage, with_taskbar: bool) -> Done {
    s.settings.include_taskbar = with_taskbar;
    s.settings.capture_sound = true;
    begin(s)?;
    for (count, display) in platform::displays().into_iter().enumerate() {
        platform::fill_clipboard("nothing yet")?;
        s.shortcut(s.settings.screen_hotkey);
        s.click_display(display)?;
        let copied = s.copied()?;
        let saved = s.saved_after(count)?;
        let saved = s.open_picture(&saved)?;
        expect(saved[..] == copied[..], "the file is not the picture on the clipboard")?;
        expect(!s.is_overlay_open(), "the overlay stays open")?;

        let shown = if with_taskbar { display.bounds } else { display.work };
        let size = (copied.width(), copied.height());
        // A display with other pixels per point is counted differently here.
        if display.scale == s.display.scale {
            // macOS tells every program a little different height of the menu bar beside a camera: 32 points here, 34 in SnapLite.
            let may_differ = if with_taskbar || !cfg!(target_os = "macos") { 0 } else { scaled(2.0, display.scale) };
            let is_like_it = size.0 == shown.width() && (size.1 - shown.height()).abs() <= may_differ;
            expect(is_like_it, format!("{size:?} pixels, not {} x {}", shown.width(), shown.height()))?;
        }
        let has_scene = picture::find_scene(&copied, whole(s)).is_some();
        expect(has_scene == (display.bounds == s.display.bounds), format!("the scene is in the wrong picture, or in none: {count}"))?;
    }
    Ok(())
}

/// Esc leaves the choice of a display without a picture, and its key takes the one with the mouse.
pub fn choose_display(s: &mut Stage) -> Done {
    begin(s)?;
    platform::fill_clipboard("nothing yet")?;
    s.shortcut(s.settings.screen_hotkey);
    s.wait_for_open_overlay(3.0)?;
    s.leave_overlay()?;
    pause(seconds(0.5));
    expect(s.pictures().is_empty() && platform::picture_on_clipboard().is_none(), "Esc takes a picture")?;

    s.shortcut(s.settings.screen_hotkey);
    s.wait_for_open_overlay(3.0)?;
    s.move_mouse(middle(platform::displays()[1].bounds))?;
    s.move_mouse(middle(s.display.bounds))?;
    s.key(Key::Enter, NONE)?;
    expect(picture::find_scene(&s.copied()?, whole(s)).is_some(), "it is not the display with the mouse")
}

pub fn screen(s: &mut Stage) -> Done {
    take_screen(s, true)
}

pub fn no_taskbar(s: &mut Stage) -> Done {
    take_screen(s, false)
}

pub fn second_display(s: &mut Stage) -> Done {
    let second = platform::displays()[1];
    let area = Rect::from_size(second.work.l + 200, second.work.t + 160, s.scene_area().width(), s.scene_area().height());
    s.show_scene_at(area)?;
    s.start()?;
    s.capture(AREA)?;
    s.copy_and_compare(AREA, &[])?;
    s.capture(AREA)?;
    s.letter('R')?;
    let r = s.on_screen(field(4).inflate(-60));
    s.drag(Point::new(r.l, r.t), Point::new(r.r - 1, r.b - 1))?;
    s.copy_and_compare(AREA, &[field(4).inflate(-40)])
}
