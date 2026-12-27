//! What screen readers are told, on the bus that desktops have for them: GNOME there tells where the icon of SnapLite is in its top
//! bar, and the scene tells about its part as an app does.

use std::collections::VecDeque;

use snaplite_core::geometry::{Point, Rect};

use super::bus::{self, Bus, Value};
use super::{SCENE_TITLE, x};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const NOTHING: &str = "/org/a11y/atspi/null";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const APPLICATION: &str = "org.a11y.atspi.Application";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

type Thing = (String, String);

fn ask(bus: &mut Bus, thing: &Thing, interface: &str, member: &str, body: Vec<Value>) -> Vec<Value> {
    bus.call(&thing.0, &thing.1, interface, member, body).unwrap_or_default()
}

fn children_of(bus: &mut Bus, thing: &Thing) -> Vec<Thing> {
    let answer = ask(bus, thing, ACCESSIBLE, "GetChildren", vec![]);
    let all = answer.first().map_or(&[][..], Value::entries).iter().filter_map(|entry| match entry.entries() {
        [app, path] => Some((app.text()?.to_owned(), path.text()?.to_owned())),
        _ => None,
    });
    all.filter(|t| t.1 != NOTHING).take(500).collect()
}

fn text_of(answer: &[Value]) -> String {
    answer.first().and_then(Value::text).unwrap_or_default().to_owned()
}

fn name_of(bus: &mut Bus, thing: &Thing) -> String {
    text_of(&ask(bus, thing, PROPERTIES, "Get", vec![ACCESSIBLE.into(), "Name".into()]))
}

/// The extension of GNOME that shows such icons opens the menu on one click, and has the app do what it does on a click on two.
pub fn clicks_on_tray_icon() -> i64 {
    2
}

/// The icon is a menu in the top bar of GNOME, with the title that SnapLite gives it.
pub fn tray_icon(_process: u32) -> Option<Point> {
    let mut bus = Bus::accessibility()?;
    let apps = children_of(&mut bus, &(REGISTRY.into(), ROOT.into()));
    let shell = apps.into_iter().find(|app| name_of(&mut bus, app) == "gnome-shell")?;
    let mut search = VecDeque::from([(shell, 0)]);
    let mut count = 0;
    while let Some((thing, depth)) = search.pop_front() {
        count += 1;
        if count > 5000 {
            break;
        }
        if depth > 0
            && name_of(&mut bus, &thing) == "SnapLite"
            && text_of(&ask(&mut bus, &thing, ACCESSIBLE, "GetRoleName", vec![])) == "menu"
        {
            let answer = ask(&mut bus, &thing, COMPONENT, "GetExtents", vec![0u32.into()]);
            let numbers: Vec<i64> = answer.first()?.entries().iter().filter_map(Value::number).collect();
            let [l, t, w, h] = numbers[..] else { return None };
            let r = x().ours(Rect::from_size(l as i32, t as i32, w as i32, h as i32));
            return (w > 0 && h > 0).then(|| Point::new((r.l + r.r) / 2, (r.t + r.b) / 2));
        }
        if depth < 24 {
            search.extend(children_of(&mut bus, &thing).into_iter().map(|c| (c, depth + 1)));
        }
    }
    None
}

// ---- the scene

const WINDOW_PATH: &str = "/org/a11y/atspi/accessible/scene";
const PART_PATH: &str = "/org/a11y/atspi/accessible/part";

/// What the scene tells: about itself as an app, its window and the part in it. `window` is on the screen, `part` in the window.
fn answer_about_scene(m: &bus::Message, me: &str, window: Rect, part: Rect) -> Option<Vec<Value>> {
    let node = [ROOT, WINDOW_PATH, PART_PATH].iter().position(|p| *p == m.path);
    let thing = |path: &str| Value::Struct(vec![me.into(), Value::Path(path.into())]);
    let Some(node) = node else {
        return match (m.interface.as_str(), m.member.as_str()) {
            ("org.freedesktop.DBus.Peer", "Ping") => Some(vec![]),
            _ => None,
        };
    };
    let children: Vec<Value> = match node {
        0 => vec![thing(WINDOW_PATH)],
        1 => vec![thing(PART_PATH)],
        _ => vec![],
    };
    let (name, role, role_name) = [("e2e", 75u32, "application"), (SCENE_TITLE, 23, "frame"), ("part", 43, "push button")][node];
    let parent = match node {
        0 => Value::Struct(vec!["".into(), Value::Path(NOTHING.into())]),
        1 => thing(ROOT),
        _ => thing(WINDOW_PATH),
    };
    let whole = Rect::from_size(0, 0, window.width(), window.height());
    let (on_screen, in_window) = if node == 2 { (part.offset(window.l, window.t), part) } else { (window, whole) };
    let property = |interface: &str, named: &str| -> Option<Value> {
        Some(match (interface, named) {
            (ACCESSIBLE, "Name") => name.into(),
            (ACCESSIBLE, "Description" | "AccessibleId") => "".into(),
            (ACCESSIBLE, "Parent") => parent.clone(),
            (ACCESSIBLE, "ChildCount") => Value::I32(children.len() as i32),
            (ACCESSIBLE, "Locale") => "en_US.UTF-8".into(),
            (APPLICATION, "ToolkitName") if node == 0 => "e2e".into(),
            (APPLICATION, "Version") if node == 0 => "1".into(),
            (APPLICATION, "AtspiVersion") if node == 0 => "2.1".into(),
            (APPLICATION, "Id") if node == 0 => Value::I32(1),
            _ => return None,
        })
    };
    let text = |m: &bus::Message, i: usize| m.body.get(i).and_then(Value::text).unwrap_or_default().to_owned();
    let place = |to: i64| if to == 0 { on_screen } else { in_window };
    let to = m.body.first().and_then(Value::number).unwrap_or(0);
    let r = place(to);
    Some(match (m.interface.as_str(), m.member.as_str()) {
        (PROPERTIES, "Get") => vec![Value::Variant(Box::new(property(&text(m, 0), &text(m, 1))?))],
        (PROPERTIES, "GetAll") => {
            let names = ["Name", "Description", "Parent", "ChildCount", "Locale", "AccessibleId", "ToolkitName", "Version", "AtspiVersion"];
            let interface = text(m, 0);
            let pair = |n: &&str| Some(Value::Pair(Box::new((*n).into()), Box::new(Value::Variant(Box::new(property(&interface, n)?)))));
            vec![Value::List("{sv}".into(), names.iter().filter_map(pair).collect())]
        }
        (ACCESSIBLE, "GetChildren") => vec![Value::List("(so)".into(), children)],
        (ACCESSIBLE, "GetChildAtIndex") => {
            vec![children.get(to as usize).cloned().unwrap_or_else(|| Value::Struct(vec!["".into(), Value::Path(NOTHING.into())]))]
        }
        (ACCESSIBLE, "GetState") => {
            const ENABLED: u32 = 1 << 8;
            const SENSITIVE: u32 = 1 << 24;
            const SHOWING: u32 = 1 << 25;
            const VISIBLE: u32 = 1 << 30;
            vec![Value::List("u".into(), vec![(ENABLED | SENSITIVE | SHOWING | VISIBLE).into(), 0u32.into()])]
        }
        (ACCESSIBLE, "GetRole") => vec![role.into()],
        (ACCESSIBLE, "GetRoleName" | "GetLocalizedRoleName") => vec![role_name.into()],
        (ACCESSIBLE, "GetIndexInParent") => vec![Value::I32(0)],
        (ACCESSIBLE, "GetApplication") => vec![thing(ROOT)],
        (ACCESSIBLE, "GetAttributes") => vec![Value::List("{ss}".into(), vec![])],
        (ACCESSIBLE, "GetRelationSet") => vec![Value::List("(ua(so))".into(), vec![])],
        (ACCESSIBLE, "GetInterfaces") => {
            let all = if node == 0 { [ACCESSIBLE, APPLICATION] } else { [ACCESSIBLE, COMPONENT] };
            vec![Value::List("s".into(), all.map(Value::from).to_vec())]
        }
        (COMPONENT, "GetExtents") if node > 0 => vec![Value::Struct([r.l, r.t, r.width(), r.height()].map(Value::I32).to_vec())],
        (COMPONENT, "GetPosition") if node > 0 => vec![Value::I32(r.l), Value::I32(r.t)],
        (COMPONENT, "GetSize") if node > 0 => vec![Value::I32(r.width()), Value::I32(r.height())],
        (COMPONENT, "GetLayer") if node > 0 => vec![(if node == 1 { 7u32 } else { 3 }).into()],
        ("org.freedesktop.DBus.Introspectable", "Introspect") => vec!["<node/>".into()],
        ("org.freedesktop.DBus.Peer", "Ping") => vec![],
        _ => return None,
    })
}

/// Joins the apps that screen readers know of, and answers them for ever.
pub(super) fn tell_about_scene(window: Rect, part: Rect) {
    let Some(mut bus) = Bus::accessibility() else { return };
    let me = bus.name.clone();
    bus.call_later(
        REGISTRY,
        ROOT,
        "org.a11y.atspi.Socket",
        "Embed",
        vec![Value::Struct(vec![me.as_str().into(), Value::Path(ROOT.into())])],
    );
    bus.serve(|m| answer_about_scene(m, &me, window, part));
}
