//! What apps tell about the parts of their windows, over the bus that desktops have for screen readers and the like. Apps made with
//! GTK do that at any time, and those made with Qt on X11. On Wayland Qt waits until the desktop says that such a program is in use,
//! which is up to the user. Browsers want to be told when they start.

use std::collections::HashMap;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::AppWindow;

use super::bus::value::Value;
use super::bus::{self, Message, question};
use super::screen::OpenWindow;
use crate::regions::{MAX_CHILDREN, PATIENCE, Parts};

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
const NOTHING: &str = "/org/a11y/atspi/null";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const APPLICATION: &str = "org.a11y.atspi.Application";
/// Whether a part is on the screen, among its states.
const SHOWING: i64 = 1 << 25;

/// What a position is relative to.
const TO_SCREEN: u32 = 0;
const TO_WINDOW: u32 = 1;

/// Something that an app tells about.
#[derive(Clone)]
struct Thing {
    app: String,
    path: String,
}

impl Thing {
    fn ask(&self, interface: &str, member: &str, body: Vec<Value>) -> Message {
        question(&self.app, &self.path, interface, member, body)
    }

    fn property(&self, of: &str, name: &str) -> Message {
        self.ask("org.freedesktop.DBus.Properties", "Get", vec![of.into(), name.into()])
    }

    fn extents(&self, to: u32) -> Message {
        self.ask(COMPONENT, "GetExtents", vec![to.into()])
    }

    fn children(&self) -> Message {
        self.ask(ACCESSIBLE, "GetChildren", vec![])
    }
}

/// What an answer to [`Thing::children`] names.
fn things(answer: &[Value]) -> impl Iterator<Item = Thing> {
    let named = answer.first().map_or(&[][..], Value::entries).iter().filter_map(|entry| match entry.entries() {
        [app, path] => Some(Thing { app: app.text()?.to_owned(), path: path.text()?.to_owned() }),
        _ => None,
    });
    named.filter(|t| t.path != NOTHING).take(MAX_CHILDREN)
}

fn text(answer: &[Value]) -> Option<&str> {
    answer.first()?.text()
}

/// Where something is, in the units of the app. Parts that are not shown have no size, or are far away.
fn extents(answer: &[Value]) -> Option<Rect> {
    let numbers: Vec<i32> = answer.first()?.entries().iter().filter_map(|v| i32::try_from(v.number()?).ok()).collect();
    let [l, t, width, height] = numbers[..] else { return None };
    let is_sound = numbers.iter().all(|n| n.unsigned_abs() < 1 << 20) && width > 1 && height > 1;
    is_sound.then(|| Rect::from_size(l, t, width, height))
}

/// Turns positions of an app into those on the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    /// The same corner of the window for both.
    theirs: Point,
    ours: Point,
    scale: f32,
}

impl Place {
    /// Apps say how large the whole window is, but not what they count as the window, nor by how much they are enlarged. Only one
    /// answer to both fits what the screen knows. Returns also by how much it does not fit.
    fn new(told: Rect, shapes: &[Rect; 2]) -> Option<(Self, f32)> {
        let fitted = shapes.iter().map(|shape| {
            let (width, height) = (told.width() as f32, told.height() as f32);
            let exact = shape.width() as f32 / width;
            // Sizes are rounded, and most scales are not that crooked.
            let usual = (exact * 4.0).round() / 4.0;
            let scale = if (usual - exact).abs() * width <= 3.0 { usual } else { exact };
            let off = (shape.width() as f32 - width * scale).abs() + (shape.height() as f32 - height * scale).abs();
            (Self { theirs: Point::new(told.l, told.t), ours: Point::new(shape.l, shape.t), scale }, off)
        });
        fitted.min_by(|a, b| a.1.total_cmp(&b.1)).filter(|(place, off)| (0.5..=8.0).contains(&place.scale) && *off <= 4.0 * place.scale)
    }

    fn on_screen(self, r: Rect) -> Rect {
        let x = |x: i32| self.ours.x + ((x - self.theirs.x) as f32 * self.scale).round() as i32;
        let y = |y: i32| self.ours.y + ((y - self.theirs.y) as f32 * self.scale).round() as i32;
        Rect::new(x(r.l), y(r.t), x(r.r), y(r.b))
    }
}

pub struct Part {
    thing: Thing,
    /// How many parts are in it.
    count: i64,
    relative_to: u32,
    place: Place,
}

pub struct Accessibility {
    windows: HashMap<isize, OpenWindow>,
}

impl Accessibility {
    /// On the thread of the search, which gets a connection of its own by this.
    pub fn new(windows: Vec<OpenWindow>) -> Option<Self> {
        connect()?;
        Some(Self { windows: windows.into_iter().map(|w| (w.window.handle, w)).collect() })
    }
}

/// The bus is another one than that of the session, which only knows where it is. Without it nothing would come of starting one:
/// apps look for it when they start.
fn connect() -> Option<()> {
    const LAUNCHER: &str = "org.a11y.Bus";
    bus::connect().ok()?;
    if !bus::is_there(LAUNCHER) {
        return None;
    }
    let answer = bus::call(LAUNCHER, "/org/a11y/bus", LAUNCHER, "GetAddress", vec![]).ok()?;
    let addresses: Vec<String> = answer.first()?.text()?.split(';').map(str::to_owned).collect();
    bus::connect_to(&addresses).ok()
}

/// The window among those of some apps, with how to read what they tell. Several can look the same; the closest one is it.
fn find(apps: &[Thing], wanted: &OpenWindow, only_by_title: bool) -> Option<Part> {
    let about: Vec<Message> = apps.iter().flat_map(|app| [app.children(), app.property(APPLICATION, "ToolkitName")]).collect();
    let answers = bus::call_all(&about, PATIENCE);
    let of_app = |[windows, toolkit]: &[Vec<Value>; 2]| {
        let is_qt = text(toolkit) == Some("Qt");
        things(windows).map(|w| (w, is_qt)).collect::<Vec<_>>()
    };
    let windows: Vec<(Thing, bool)> = answers.as_chunks::<2>().0.iter().flat_map(of_app).collect();
    let about = windows.iter().flat_map(|(w, _)| [w.property(ACCESSIBLE, "Name"), w.extents(TO_SCREEN), w.extents(TO_WINDOW)]);
    let answers = bus::call_all(&about.collect::<Vec<_>>(), PATIENCE);
    let candidates = windows.into_iter().zip(answers.as_chunks::<3>().0).filter_map(|((thing, is_qt), [name, on_screen, in_window])| {
        let has_title = !wanted.title.is_empty() && text(name) == Some(&wanted.title);
        // GTK 4 does not know where it is on the screen. Qt is wrong about where its parts are in the window, even about their size,
        // which does not show in the window itself when that is in the corner of the screen, as Wayland tells every app.
        let (on_screen, in_window) = (extents(on_screen)?, extents(in_window)?);
        let (told, relative_to) = if is_qt { (on_screen, TO_SCREEN) } else { (in_window, TO_WINDOW) };
        let (place, _) = Place::new(told, &wanted.shapes)?;
        let away = |theirs: i32, ours: i32| (theirs as f32 * place.scale - ours as f32).abs() as i64;
        let distance = away(on_screen.l, place.ours.x) + away(on_screen.t, place.ours.y);
        let part = Part { thing, count: MAX_CHILDREN as i64, relative_to, place };
        (has_title || !only_by_title).then_some((!has_title, distance, part))
    });
    candidates.min_by_key(|c| (c.0, c.1)).map(|c| c.2)
}

impl Parts for Accessibility {
    type Part = Part;

    fn of_window(&mut self, window: AppWindow) -> Option<Part> {
        let wanted = self.windows.get(&window.handle)?;
        let root = Thing { app: REGISTRY.into(), path: ROOT.into() };
        let apps: Vec<Thing> = things(bus::call_all(&[root.children()], PATIENCE).first()?).collect();
        let who = |app: &Thing| question(bus::BUS, bus::BUS_PATH, bus::BUS, "GetConnectionUnixProcessID", vec![app.app.as_str().into()]);
        let processes = bus::call_all(&apps.iter().map(who).collect::<Vec<_>>(), PATIENCE);
        let is_its = |answer: &Vec<Value>| answer.first().and_then(Value::number) == Some(wanted.process.into());
        let (its, others): (Vec<_>, Vec<_>) = apps.into_iter().zip(&processes).partition(|(_, answer)| is_its(answer));
        let only = |all: Vec<(Thing, _)>| all.into_iter().map(|(app, _)| app).collect::<Vec<_>>();
        // An app in a box of its own, such as a Flatpak, does not know what the system calls its process.
        find(&only(its), wanted, false).or_else(|| find(&only(others), wanted, true))
    }

    fn inside(&mut self, part: &Part) -> Vec<(Part, Rect)> {
        // Only making such a list would keep the app busy.
        if !(1..=MAX_CHILDREN as i64).contains(&part.count) {
            return Vec::new();
        }
        let named = bus::call_all(&[part.thing.children()], PATIENCE);
        let all: Vec<Thing> = named.iter().flat_map(|answer| things(answer)).collect();
        let places = bus::call_all(&all.iter().map(|t| t.extents(part.relative_to)).collect::<Vec<_>>(), PATIENCE);
        let placed: Vec<(Thing, Rect)> = all.into_iter().zip(&places).filter_map(|(t, answer)| Some((t, extents(answer)?))).collect();
        let more: Vec<Message> =
            placed.iter().flat_map(|(t, _)| [t.ask(ACCESSIBLE, "GetState", vec![]), t.property(ACCESSIBLE, "ChildCount")]).collect();
        let more = bus::call_all(&more, PATIENCE);
        let shown = placed.into_iter().zip(more.as_chunks::<2>().0).filter(|(_, [states, _])| is_showing(states));
        shown
            .map(|((thing, at), [_, count])| {
                let count = count.first().and_then(Value::number).unwrap_or(0);
                (Part { thing, count, ..*part }, part.place.on_screen(at))
            })
            .collect()
    }
}

/// The pages behind the one in front have places too.
fn is_showing(states: &[Value]) -> bool {
    states.first().and_then(|all| all.entries().first()?.number()).is_some_and(|bits| bits & SHOWING != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What real apps told, and where they were.
    #[test]
    fn positions_of_every_toolkit_are_found_on_the_screen() {
        let place = |told: Rect, shapes: [Rect; 2]| Place::new(told, &shapes).unwrap().0;

        // GTK 3 with a title bar around it counts that as its own.
        let shapes = [Rect::from_size(958, 0, 642, 505), Rect::from_size(959, 20, 640, 480)];
        let gtk = place(Rect::from_size(-1, -20, 642, 505), shapes);
        assert_eq!(gtk.on_screen(Rect::from_size(0, 27, 640, 451)), Rect::from_size(959, 47, 640, 451));

        // With a shadow of its own, that is inside its window.
        let shapes = [Rect::from_size(746, 253, 800, 647), Rect::from_size(720, 230, 852, 699)];
        let gtk = place(Rect::from_size(0, 0, 852, 699), shapes);
        assert_eq!(gtk.on_screen(Rect::from_size(26, 70, 800, 600)), Rect::from_size(746, 300, 800, 600));

        // GTK 4 leaves the shadow out. Here it is twice as large.
        let shapes = [Rect::from_size(684, 274, 916, 606), Rect::from_size(656, 250, 972, 664)];
        let gtk = place(Rect::from_size(0, 0, 458, 303), shapes);
        assert_eq!(gtk.scale, 2.0);
        assert_eq!(gtk.on_screen(Rect::from_size(0, 47, 458, 256)), Rect::from_size(684, 368, 916, 512));

        // Qt at 150 %, whose positions are those on the screen in units of its own.
        let shapes = [Rect::from_size(209, 110, 1052, 775), Rect::from_size(210, 130, 1050, 750)];
        let qt = place(Rect::from_size(140, 87, 700, 500), shapes);
        assert_eq!(qt.on_screen(Rect::from_size(140, 149, 700, 410)), Rect::from_size(210, 223, 1050, 615));

        // Rounded sizes, and another window of the same app.
        let shapes = [Rect::from_size(320, 38, 1280, 899), Rect::from_size(320, 75, 1280, 862)];
        assert_eq!(place(Rect::from_size(0, -19, 640, 450), shapes).scale, 2.0);
        assert_eq!(Place::new(Rect::from_size(0, 0, 610, 450), &shapes), None);
    }

    #[test]
    fn answers_of_other_programs_are_not_trusted() {
        let at = |numbers: [i32; 4]| vec![Value::Struct(numbers.map(Value::I32).to_vec())];
        assert_eq!(extents(&at([5, -6, 70, 80])), Some(Rect::new(5, -6, 75, 74)));
        assert_eq!(extents(&at([i32::MIN, i32::MIN, 1, 1])), None);
        assert_eq!(extents(&at([i32::MAX, 0, i32::MAX, 10])), None);
        assert_eq!(extents(&at([0, 0, 0, 0])), None);
        assert_eq!(extents(&[]), None);
        assert_eq!(extents(&["no place".into()]), None);

        let thing = |path: &str| Value::Struct(vec![":1.5".into(), Value::Path(path.into())]);
        let all = [Value::List("(so)".into(), vec![thing("/a/1"), thing(NOTHING), "x".into(), thing("/a/2")])];
        assert_eq!(things(&all).map(|t| t.path).collect::<Vec<_>>(), ["/a/1", "/a/2"]);
        assert_eq!(things(&[]).count(), 0);

        let states = |numbers: &[u32]| [Value::List("u".into(), numbers.iter().map(|&n| n.into()).collect())];
        assert!(is_showing(&states(&[1 << 25 | 1 << 30, 0])));
        assert!(!is_showing(&states(&[1 << 30, 1 << 25])));
        assert!(!is_showing(&states(&[])));
    }
}
