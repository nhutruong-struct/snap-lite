//! The icon beside the clock. The desktop shows it, and its menu, from what SnapLite tells over the bus. GNOME does that only with
//! an extension, which Ubuntu has; without one, opening SnapLite again shows its window.

use std::cell::{Cell, RefCell};

use snaplite_core::icons;
use snaplite_core::recording::recorder_bar::draw_recording_dot;

use super::bus::value::{Value, options};
use super::menu::Entry;
use super::{app, app_icon, bus, event_loop, x};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
const MENU_PATH: &str = "/MenuBar";
/// Of the icons in the menu: seen on light and on dark ground, as nobody says which it will be.
const MENU_INK: u32 = 0xFF80_8894;

#[derive(Clone, Default, PartialEq)]
struct Look {
    tip: String,
    is_recording: bool,
}

thread_local! {
    static LOOK: RefCell<Look> = RefCell::default();
    static IS_OFFERED: Cell<bool> = const { Cell::new(false) };
    /// Goes up whenever the menu changes.
    static REVISION: Cell<u32> = const { Cell::new(1) };
}

/// Whether the desktop shows such icons.
pub fn has_place() -> bool {
    bus::is_there(WATCHER)
}

/// Shows the icon, or changes the one that is there.
pub fn show(tip: &str, is_recording: bool) {
    let new = Look { tip: tip.to_owned(), is_recording };
    let changed = LOOK.with_borrow_mut(|look| std::mem::replace(look, new.clone()) != new);
    if !IS_OFFERED.replace(true) {
        bus::export(ITEM_PATH, answer);
        bus::export(MENU_PATH, answer_about_menu);
        // Whatever shows icons may come later, or start again.
        std::mem::forget(bus::watch(WATCHER, |is_there| {
            if is_there {
                offer();
            }
        }));
        offer();
    } else if changed {
        for what in ["NewIcon", "NewToolTip", "NewTitle"] {
            bus::signal(ITEM_PATH, ITEM, what, vec![]);
        }
        update_menu();
    }
}

fn offer() {
    bus::tell(WATCHER, WATCHER_PATH, WATCHER, "RegisterStatusNotifierItem", vec![bus::own_name().as_str().into()]);
}

/// The menu says something else from now on.
pub fn update_menu() {
    REVISION.set(REVISION.get() + 1);
    bus::signal(MENU_PATH, MENU, "LayoutUpdated", vec![REVISION.get().into(), 0i32.into()]);
}

// ---- the icon

/// In the order of the network, without premultiplied alpha.
fn icon(is_recording: bool, size: i32) -> Value {
    let (size, pixels) = if is_recording {
        let mut pixels = vec![0; (size * size) as usize];
        draw_recording_dot(&mut pixels, size);
        (size, pixels.into_iter().map(plain).collect())
    } else {
        app_icon(size)
    };
    let bytes = pixels.into_iter().flat_map(u32::to_be_bytes).collect();
    Value::Struct(vec![size.into(), size.into(), Value::Bytes(bytes)])
}

/// Takes the alpha out of the colours again.
fn plain(premultiplied: u32) -> u32 {
    let alpha = premultiplied >> 24;
    let color = |shift: u32| ((premultiplied >> shift & 255) * 255).checked_div(alpha).unwrap_or(0).min(255) << shift;
    alpha << 24 | color(16) | color(8) | color(0)
}

fn properties(interface: &str) -> Vec<(&'static str, Value)> {
    if interface != ITEM {
        return vec![];
    }
    let look = LOOK.with_borrow(Clone::clone);
    let icons = |sizes: &[i32]| Value::List("(iiay)".into(), sizes.iter().map(|&s| icon(look.is_recording, s)).collect());
    let tip = Value::Struct(vec!["".into(), icons(&[]), "SnapLite".into(), look.tip.as_str().into()]);
    vec![
        ("Category", "ApplicationStatus".into()),
        ("Id", "snaplite".into()),
        ("Title", "SnapLite".into()),
        ("Status", "Active".into()),
        ("WindowId", 0i32.into()),
        ("IconName", "".into()),
        ("IconPixmap", icons(&[16, 24, 32, 48])),
        ("OverlayIconName", "".into()),
        ("AttentionIconName", "".into()),
        ("ToolTip", tip),
        ("ItemIsMenu", false.into()),
        ("Menu", Value::Path(MENU_PATH.into())),
    ]
}

fn answer(m: &bus::Message) -> Option<Vec<Value>> {
    match m.member.as_str() {
        "Activate" | "SecondaryActivate" => event_loop::soon(|| {
            x::clicked_elsewhere();
            app::on_tray_click();
        }),
        "ContextMenu" | "Scroll" | "ProvideXdgActivationToken" => {} // the desktop shows the menu
        _ => return bus::answer_properties(m, properties),
    }
    Some(vec![])
}

// ---- the menu

fn about(entry: &Entry) -> Vec<(&'static str, Value)> {
    if entry.id == 0 {
        return vec![("type", "separator".into())];
    }
    // An underline marks the letter that chooses an entry, unless there are two.
    let mut all = vec![("label", entry.text.replace('_', "__").as_str().into()), ("enabled", true.into()), ("visible", true.into())];
    if let Some(glyph) = entry.icon {
        all.push(("icon-data", Value::Bytes(picture_of(glyph))));
    }
    if !entry.key.is_empty() {
        let keys = entry.key.split('+').map(|key| match key {
            "Ctrl" => "Control".into(),
            "Win" => "Super".into(),
            "PrtSc" => "Print".into(),
            other => other.into(),
        });
        all.push(("shortcut", Value::List("as".into(), vec![Value::List("s".into(), keys.collect())])));
    }
    all
}

fn picture_of(glyph: icons::Glyph) -> Vec<u8> {
    const SIZE: i32 = 32;
    let rgba: Vec<u8> = icons::picture(glyph, SIZE, MENU_INK)
        .into_iter()
        .map(plain)
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8])
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, SIZE as u32, SIZE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let _ = encoder.write_header().and_then(|mut w| w.write_image_data(&rgba));
    bytes
}

/// The numbers that the desktop gets: 0 is the menu itself, and every line needs one of its own.
fn numbered() -> Vec<(i32, Entry)> {
    (0..).zip(app::menu()).map(|(i, e)| (if e.id == 0 { 1000 + i } else { e.id }, e)).collect()
}

fn layout_of(id: i32, about: Value, children: Vec<Value>) -> Value {
    let children = children.into_iter().map(|c| Value::Variant(Box::new(c))).collect();
    Value::Struct(vec![id.into(), about, Value::List("v".into(), children)])
}

fn answer_about_menu(m: &bus::Message) -> Option<Vec<Value>> {
    let number = |i: usize| m.body.get(i).and_then(Value::number).unwrap_or(0) as i32;
    let entry = |id: i32| numbered().into_iter().find(|e| e.0 == id).map(|e| e.1);
    Some(match m.member.as_str() {
        "GetLayout" => {
            let parent = number(0);
            let layout = if parent == 0 {
                let children = numbered().iter().map(|(id, e)| layout_of(*id, options(about(e)), vec![])).collect();
                layout_of(0, options(vec![("children-display", "submenu".into())]), children)
            } else {
                layout_of(parent, options(entry(parent).map_or(vec![], |e| about(&e))), vec![])
            };
            vec![REVISION.get().into(), layout]
        }
        "GetGroupProperties" => {
            let wanted: Vec<i64> = m.body.first()?.entries().iter().filter_map(Value::number).collect();
            let all = numbered().into_iter().filter(|e| wanted.is_empty() || wanted.contains(&e.0.into()));
            let all = all.map(|(id, e)| Value::Struct(vec![id.into(), options(about(&e))]));
            vec![Value::List("(ia{sv})".into(), all.collect())]
        }
        "GetProperty" => {
            let name = m.body.get(1)?.text()?;
            let value = about(&entry(number(0))?).into_iter().find(|p| p.0 == name)?.1;
            vec![Value::Variant(Box::new(value))]
        }
        "Event" => {
            on_menu_event(number(0), m.body.get(1)?.text()?);
            vec![]
        }
        "EventGroup" => {
            for event in m.body.first()?.entries() {
                if let [id, what, ..] = event.entries() {
                    on_menu_event(id.number().unwrap_or(0) as i32, what.text().unwrap_or_default());
                }
            }
            vec![Value::List("i".into(), vec![])]
        }
        "AboutToShow" => vec![false.into()],
        "AboutToShowGroup" => vec![Value::List("i".into(), vec![]), Value::List("i".into(), vec![])],
        _ => {
            return bus::answer_properties(m, |interface| {
                if interface != MENU {
                    return vec![];
                }
                let folders = Value::List("s".into(), vec![]);
                vec![("Version", 3u32.into()), ("TextDirection", "ltr".into()), ("Status", "normal".into()), ("IconThemePath", folders)]
            });
        }
    })
}

fn on_menu_event(id: i32, what: &str) {
    if what == "clicked" {
        // The desktop waits for the answer.
        event_loop::soon(move || {
            x::clicked_elsewhere();
            app::choose(id);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_come_back_out_of_their_alpha() {
        assert_eq!(plain(0), 0);
        assert_eq!(plain(0xFF12_3456), 0xFF12_3456);
        assert_eq!(plain(0x8040_0000), 0x807F_0000);
    }

    #[test]
    fn the_icon_has_as_many_bytes_as_it_says() {
        for is_recording in [false, true] {
            let icon = icon(is_recording, 24);
            let [w, h, Value::Bytes(bytes)] = icon.entries() else { panic!("{icon:?}") };
            assert_eq!((w.number(), h.number(), bytes.len()), (Some(24), Some(24), 24 * 24 * 4));
        }
        assert!(portal_reads(&picture_of(icons::Glyph::Region)));
    }

    fn portal_reads(png: &[u8]) -> bool {
        crate::app_icon::decode(png).is_some_and(|(size, pixels)| size == 32 && pixels.iter().any(|p| p >> 24 > 200))
    }
}
