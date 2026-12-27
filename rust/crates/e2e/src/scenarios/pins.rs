//! Pictures that stay in front. The scene is hidden once there is one: then what is seen there is the pin.

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::input::Key;
use snaplite_core::overlay::buttons::ButtonId;

use crate::picture::{self, EXACT, PHOTO};
use crate::platform;
use crate::stage::{COMMAND, Done, NONE, Stage, expect, middle, pause, seconds, wait_for};

const AREA: Rect = Rect::from_size(202, 180, 480, 320);

/// Pins the area with the key. The mouse is over it afterwards, and it has the keys.
fn place(s: &mut Stage) -> Result<Rect, String> {
    s.show_scene()?;
    s.start()?;
    s.capture(AREA)?;
    s.key(Key::Char('P'), COMMAND)?;
    s.wait_until_overlay_closed()?;
    let pin = s.wait_for_window("the pin does not show")?;
    s.hide_scene();
    s.click(middle(pin))?;
    pause(seconds(0.7)); // the next click is not the second one of this
    Ok(pin)
}

/// How far a pin may be from where it belongs, in pixels: macOS puts windows only at whole points, which are two pixels each.
const OFF: i32 = 1;
const RIM: i32 = 6;

/// Whether the picture is seen where it belongs.
fn expect_picture(s: &Stage, at: Rect) -> Done {
    let around = at.inflate(OFF);
    let photo = s.photograph(around, "pin.png")?;
    let places = (-OFF..=OFF).flat_map(|y| (-OFF..=OFF).map(move |x| (x, y)));
    let mut all = places.map(|(x, y)| {
        let place = at.offset(x, y).offset(-around.l, -around.t);
        // The system lights the edge of a window a little.
        picture::expect_scene(&picture::crop(&photo, place.inflate(-RIM)), AREA.inflate(-RIM), &[], PHOTO)
    });
    let last = all.next().unwrap_or(Ok(()));
    if last.is_ok() || all.any(|r| r.is_ok()) { Ok(()) } else { last }
}

pub fn pin(s: &mut Stage) -> Done {
    let pin = place(s)?;
    let area = s.on_screen(AREA);
    let is_there = pin.contains_rect(area.inflate(1 - OFF)) && area.inflate(1 + 2 * OFF).contains_rect(pin);
    expect(is_there, format!("the pin is at {pin:?}, not around {area:?}"))?;
    s.move_mouse(Point::new(pin.l - 60, pin.t - 60))?;
    expect_picture(s, area)?;
    // Another one by its button.
    s.show_scene()?;
    s.capture(Rect::from_size(750, 200, 200, 150))?;
    s.click_tool(Rect::from_size(750, 200, 200, 150), ButtonId::Pin)?;
    s.wait_until_overlay_closed()?;
    wait_for("the second pin does not show", seconds(5.0), || (s.windows().len() == 2).then_some(()))
}

pub fn mouse(s: &mut Stage) -> Done {
    let first = place(s)?;
    let from = middle(first);
    s.drag(from, Point::new(from.x + 120, from.y + 64))?;
    let moved = s.wait_for_window("the pin is gone")?;
    expect(moved == first.offset(120, 64), format!("dragging moved it to {moved:?}"))?;
    let elsewhere = Point::new(moved.l - 80, moved.t - 60);
    s.move_mouse(elsewhere)?;
    expect_picture(s, s.on_screen(AREA).offset(120, 64))?;

    // The wheel zooms, and with the key for commands it changes how much can be seen through it.
    s.move_mouse(middle(moved))?;
    s.wheel(2, NONE)?;
    let zoomed = s.wait_for_window("the pin is gone")?;
    expect(zoomed.width() != moved.width(), "the wheel does not zoom")?;
    s.key(Key::Char('0'), NONE)?;
    pause(seconds(0.3));
    let back = s.wait_for_window("the pin is gone")?;
    expect((back.width(), back.height()) == (moved.width(), moved.height()), "0 does not bring back the size")?;
    let before = s.photograph(back.inflate(-1), "opaque.png")?;
    s.wheel(if zoomed.width() > moved.width() { -4 } else { 4 }, COMMAND)?;
    let after = s.photograph(back.inflate(-1), "see-through.png")?;
    let changed = before.iter().zip(after.iter()).filter(|(a, b)| !picture::is_near(**a, **b, 8)).count();
    expect(changed > before.len() / 4, format!("only {changed} pixels changed when it became see-through"))?;
    // SnapLite tells a double click from a drag itself on Linux; elsewhere the system does.
    if cfg!(target_os = "linux") {
        s.shaky_double_click(middle(back))?;
    } else {
        s.double_click(middle(back))?;
    }
    s.wait_for_no_window("a double click does not close the pin")
}

pub fn keys(s: &mut Stage) -> Done {
    let pin = place(s)?;
    platform::fill_clipboard("nothing yet")?;
    s.key(Key::Char('C'), COMMAND)?;
    picture::expect_scene(&s.copied()?, AREA, &[], EXACT)?;
    s.key(Key::Char('S'), COMMAND)?;
    let file = s.saved_after(0)?;
    picture::expect_scene(&s.open_picture(&file)?, AREA, &[], EXACT)?;
    s.write("+")?;
    pause(seconds(0.3));
    let larger = s.wait_for_window("the pin is gone")?;
    expect(larger.width() > pin.width(), "+ does not enlarge it")?;
    s.write("-")?;
    s.write("-")?;
    pause(seconds(0.3));
    let smaller = s.wait_for_window("the pin is gone")?;
    expect(smaller.width() < pin.width(), "- does not make it smaller")?;
    s.key(Key::Escape, NONE)?;
    s.wait_for_no_window("Esc does not close the pin")
}

pub fn menu(s: &mut Stage) -> Done {
    let pin = place(s)?;
    let at = middle(pin);
    let choose = |s: &mut Stage, entry: usize| -> Done {
        s.right_click(at)?;
        s.choose_entry(entry)
    };
    platform::fill_clipboard("nothing yet")?;
    choose(s, 0)?;
    picture::expect_scene(&s.copied()?, AREA, &[], EXACT)?;
    choose(s, 1)?;
    s.saved_after(0)?;
    // Half see-through, and back.
    let photo = |s: &Stage, name: &str| s.photograph(pin.inflate(-30), name);
    let before = photo(s, "opaque.png")?;
    choose(s, 4)?;
    s.move_mouse(Point::new(pin.l - 80, pin.t - 60))?;
    let half = photo(s, "half.png")?;
    choose(s, 3)?;
    s.move_mouse(Point::new(pin.l - 80, pin.t - 60))?;
    let again = photo(s, "again.png")?;
    let differ = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(a, b)| !picture::is_near(**a, **b, 8)).count();
    expect(differ(&before, &half) > before.len() / 4, "it is not see-through")?;
    expect(differ(&before, &again) < before.len() / 50, "it is not opaque again")?;
    // Back to its size.
    s.move_mouse(at)?;
    s.wheel(2, NONE)?;
    choose(s, 2)?;
    let back = s.wait_for_window("the pin is gone")?;
    expect((back.width(), back.height()) == (pin.width(), pin.height()), "the entry does not bring back the size")?;
    choose(s, 5)?;
    s.wait_for_no_window("the entry does not close the pin")?;
    // All of several.
    s.show_scene()?;
    for x in [202, 500, 800] {
        s.capture(Rect::from_size(x, 180, 200, 150))?;
        s.key(Key::Char('P'), COMMAND)?;
        s.wait_until_overlay_closed()?;
        pause(seconds(0.4));
    }
    expect(s.windows().len() == 3, "there are not three pins")?;
    let first = middle(s.on_screen(Rect::from_size(202, 180, 200, 150)));
    s.right_click(first)?;
    s.choose_entry(6)?;
    s.wait_for_no_window("the entry does not close all pins")?;
    expect(s.is_running(), "SnapLite is gone")
}
