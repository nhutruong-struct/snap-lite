//! What is in the settings window, and where: in 96-dpi pixels, the same on every system. A page is one or two cards; every row of a
//! card has its text on the left and what can be changed on the right, so all pages line up.

use super::hotkey::Hotkey;
use super::settings::{ImageFormat, Settings};
use super::theme::ThemeChoice;
use super::update::Update;
use crate::geometry::Rect;
use crate::icons::Glyph;
use crate::recording::setup::COUNTDOWNS;
use crate::stamp::StampPlace;
use crate::strings::{self, Language};
use crate::text::{self, Font};

/// A page of the settings, in the order of the list on the left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Pictures,
    Recording,
    Shortcuts,
    General,
    About,
    /// Shown alone, in a window of its own.
    Start,
}

impl Page {
    pub const LISTED: [Page; 5] = [Page::Pictures, Page::Recording, Page::Shortcuts, Page::General, Page::About];
}

/// What becomes of the shortcuts that are set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keys {
    Work,
    /// Another app has taken these.
    Taken(String),
    /// The desktop has a list of its own, where they are or are not.
    Listed(bool),
    /// The desktop has none for apps. It can start this command when a key is pressed.
    Refused(String),
}

/// What the user has to allow on some systems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    Screen,
    /// To see what is inside the windows of apps.
    Parts,
}

/// What the system does for apps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Desktop {
    /// What the user has not allowed yet.
    pub missing: Vec<Permission>,
    pub keys: Keys,
    /// Whether it has a place for the icon.
    pub shows_icons: bool,
    /// Whether it says nothing of clicks in other windows, so that there is nothing to choose about them.
    pub clicks_unknown: bool,
    /// Whether its pictures of the screen never show the mouse pointer, so that there is nothing to choose about it.
    pub pointer_unknown: bool,
    /// Whether there is a shortcut to SnapLite on the desktop; `None` where there cannot be one.
    pub shortcut: Option<bool>,
    /// What is known about a newer version.
    pub update: Update,
}

impl Desktop {
    /// `taken` names the shortcuts that another app has taken, or is empty.
    pub fn usual(taken: String) -> Self {
        Self {
            keys: if taken.is_empty() { Keys::Work } else { Keys::Taken(taken) },
            shows_icons: true,
            clicks_unknown: false,
            pointer_unknown: false,
            missing: Vec::new(),
            shortcut: None,
            update: Update::Unknown,
        }
    }
}

/// The numbers of the controls. The first two are what Windows sends for Enter and Esc.
pub mod id {
    pub const OK: i32 = 1;
    pub const CANCEL: i32 = 2;
    pub const REGION: i32 = 100;
    pub const SCREEN: i32 = 101;
    pub const RECORD: i32 = 102;
    pub const PAUSE: i32 = 103;
    pub const FOLDER: i32 = 104;
    pub const BROWSE: i32 = 105;
    pub const VIDEO_FOLDER: i32 = 106;
    pub const BROWSE_VIDEOS: i32 = 107;
    pub const PNG: i32 = 108;
    pub const JPG: i32 = 109;
    pub const QUALITY: i32 = 110;
    pub const ASK: i32 = 111;
    pub const CURSOR: i32 = 112;
    pub const NOTIFY: i32 = 113;
    pub const TASKBAR: i32 = 114;
    pub const MAGNIFIER: i32 = 115;
    pub const AUTOSTART: i32 = 116;
    pub const FPS_30: i32 = 117;
    pub const FPS_60: i32 = 118;
    pub const MP4: i32 = 119;
    pub const GIF: i32 = 120;
    pub const SYSTEM_SOUND: i32 = 121;
    pub const MICROPHONE: i32 = 122;
    pub const POINTER: i32 = 123;
    pub const CLICK_MARK: i32 = 124;
    pub const CLICK_SOUND: i32 = 125;
    pub const SHOW_VIDEO: i32 = 126;
    pub const WEBSITE: i32 = 127;
    pub const UPDATE: i32 = 128;
    pub const SHOW_START: i32 = 129;
    pub const SHOW_FILE: i32 = 130;
    pub const CUSTOMIZE: i32 = 131;
    pub const CHANGE_SHORTCUT: i32 = 132;
    pub const LIST_KEYS: i32 = 133;
    pub const ALLOW_SCREEN: i32 = 134;
    pub const ALLOW_PARTS: i32 = 135;
    pub const WATERMARK: i32 = 136;
    pub const WATERMARK_TEXT: i32 = 137;
    pub const SHORTCUT: i32 = 138;
    pub const CAPTURE_SOUND: i32 = 139;
    // Each of these is followed by one for every choice.
    pub const COUNTDOWN: i32 = 200;
    pub const THEME: i32 = 210;
    pub const LANGUAGE: i32 = 220;
    pub const NAV: i32 = 230;
    pub const IMAGE_STAMP: i32 = 240;
    pub const VIDEO_STAMP: i32 = 250;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Header,
    Label,
    Hint,
    Title,
    Paragraph,
    /// A box to type into.
    Field,
    /// A box that records a shortcut.
    Shortcut,
    /// A shortcut that is only shown.
    Key,
    Button,
    Primary,
    Switch,
    Segment,
    Nav,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shortened {
    #[default]
    Never,
    AtEnd,
    /// Folders in the middle of a path.
    InPath,
}

#[derive(Clone, Debug)]
pub struct Control {
    pub kind: Kind,
    pub id: i32,
    pub text: String,
    /// Whether the arrow keys, which go from one choice to the next, begin here.
    pub group: bool,
    /// What is left out of a text that is too long.
    pub shortened: Shortened,
    pub rect: Rect,
    /// `None` when it is on every page.
    pub page: Option<Page>,
    pub icon: Option<Glyph>,
    /// Whether it is the first or the last of the choices beside each other.
    pub first: bool,
    pub last: bool,
    /// In the font of its own language, not in that of the window.
    pub own_font: bool,
    /// The place it stands for, shown as a small picture instead of its text.
    pub place: StampPlace,
    pub on: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Card {
    pub rect: Rect,
    pub page: Page,
    /// The height of its rows.
    pub row: i32,
}

pub struct Layout {
    pub controls: Vec<Control>,
    pub cards: Vec<Card>,
    /// Only in the start window.
    pub icons: Vec<(Glyph, Rect)>,
    pub width: i32,
    pub height: i32,
    /// Of what is on a page.
    pub left: i32,
    page: Option<Page>,
}

pub const NAV_WIDTH: i32 = 184;
const MARGIN: i32 = 20;
const CARD_WIDTH: i32 = 508;
const PAD: i32 = 16;
const ROW: i32 = 38;
pub const LINE: i32 = 30;
const CAPTION: i32 = 22;
const TOP: i32 = 12;
const CARD_GAP: i32 = 10;
const BROWSE_WIDTH: i32 = 84;
const BUTTON_WIDTH: i32 = 96;
const BUTTON_HEIGHT: i32 = 32;
const PLACE_WIDTH: i32 = 38;
const TALL_ROW: i32 = 52;
/// Of the icon in the start window and on the page about SnapLite.
pub const START_ICON: (i32, i32) = (16, 44);
pub const ABOUT_ICON: (i32, i32) = (28, 64);
const START_BUTTON_WIDTH: i32 = 112;
const BESIDE_ICON: i32 = 34;

/// Whether the app is in an Applications folder, where macOS asks for apps to be kept; `exe` is the app bundle.
fn kept_in_applications(exe: &str) -> bool {
    std::path::Path::new(exe)
        .parent()
        .and_then(std::path::Path::file_name)
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("Applications"))
}

/// A choice: its number, its text and whether it is on.
type Choice = (i32, String, bool);

impl Layout {
    fn new(is_start: bool) -> Self {
        let left = if is_start { MARGIN } else { NAV_WIDTH + MARGIN };
        Self { controls: Vec::new(), cards: Vec::new(), icons: Vec::new(), width: left + CARD_WIDTH + MARGIN, height: 0, left, page: None }
    }

    /// `autostart` is whether SnapLite starts with the system, `version` what the page about SnapLite says.
    pub fn settings(s: &Settings, autostart: bool, version: &str, desktop: &Desktop) -> Self {
        let mut l = Self::new(false);
        let pages = [
            (strings::saving_images(), Glyph::Image),
            (strings::recording(), Glyph::Video),
            (strings::shortcuts(), Glyph::Keyboard),
            (strings::general(), Glyph::Sliders),
            (strings::about(), Glyph::Info),
        ];
        for (i, (text, icon)) in (0..).zip(pages) {
            let entry = l.add(Kind::Nav, id::NAV + i, text, Rect::from_size(8, TOP + i * 40, NAV_WIDTH - 16, 36));
            (entry.icon, entry.group) = (Some(icon), i == 0);
        }
        l.pictures(s, desktop.pointer_unknown);
        l.recording(s, desktop.clicks_unknown);
        l.shortcuts(s, &desktop.keys);
        l.general(s, autostart, desktop.shortcut);
        l.about(version, &desktop.update);

        l.page = None;
        let (top, right) = (TOP + 2 * CAPTION + 11 * ROW + CARD_GAP + 14, l.left + CARD_WIDTH); // below the tallest page
        let button = |left| Rect::from_size(left, top, BUTTON_WIDTH, BUTTON_HEIGHT);
        l.add(Kind::Primary, id::OK, strings::save_short(), button(right - 2 * BUTTON_WIDTH - 8)).group = true;
        l.add(Kind::Button, id::CANCEL, strings::cancel(), button(right - BUTTON_WIDTH));
        l.height = top + BUTTON_HEIGHT + 16;
        l
    }

    /// `exe` is where this program is.
    pub fn start(s: &Settings, autostart: bool, desktop: &Desktop, exe: &str) -> Self {
        let mut l = Self::new(true);
        l.page = Some(Page::Start);
        let (icon_top, icon_size) = START_ICON;
        let (title, right) = (l.left + icon_size + 16, l.left + CARD_WIDTH);
        let beside_button = l.inner_right() - START_BUTTON_WIDTH - 8;
        l.add(Kind::Title, 0, strings::start_title(), Rect::new(title, icon_top - 4, right, icon_top + 26));
        l.add(Kind::Hint, 0, strings::start_keeps_running(), Rect::from_size(title, icon_top + 27, right - title, 20));

        // What is in the way of capturing, and what the user can do about it.
        let missing = desktop.missing.iter().map(|m| match m {
            Permission::Screen => (strings::screen_not_allowed().to_owned(), Some((id::ALLOW_SCREEN, strings::allow()))),
            Permission::Parts => (strings::parts_not_allowed().to_owned(), Some((id::ALLOW_PARTS, strings::allow()))),
        });
        let keys = match &desktop.keys {
            Keys::Work | Keys::Listed(true) => None,
            Keys::Taken(taken) => Some((strings::taken_by_other(taken), Some((id::CHANGE_SHORTCUT, strings::change_shortcut())))),
            Keys::Listed(false) => Some((strings::keys_not_listed().to_owned(), Some((id::LIST_KEYS, strings::list_keys())))),
            Keys::Refused(command) => Some((strings::keys_refused(command), None)),
        };
        let trouble: Vec<_> = missing.chain(keys).collect();
        let shown = |key| if matches!(desktop.keys, Keys::Refused(_)) { Hotkey::default() } else { key };
        l.card(None, 2 + trouble.len() as i32, ROW);
        l.shown_shortcut(0, Glyph::Region, strings::capture_region(), shown(s.region_hotkey));
        l.shown_shortcut(1, Glyph::Video, strings::record_screen(), shown(s.record_hotkey));
        for (row, (text, button)) in (2..).zip(trouble) {
            l.icon(row, Glyph::Info);
            let area = l.in_row(row, l.inner() + BESIDE_ICON, if button.is_some() { beside_button } else { l.inner_right() }, LINE);
            l.add(Kind::Label, 0, &text, area).shortened = Shortened::AtEnd;
            if let Some((id, text)) = button {
                l.start_button(row, id, text);
            }
        }
        // Already in Applications, where macOS asks for apps to be: no note says to move it there.
        let belongs = strings::MAC && kept_in_applications(exe);
        l.card(None, if belongs { 1 } else { 2 }, TALL_ROW);
        let (text, hint) = match desktop.shows_icons {
            true => (strings::where_icon(), strings::where_icon_hint()),
            false => (strings::no_icon(), strings::no_icon_hint()),
        };
        l.two_lines(0, Glyph::Pin, text, hint, l.inner_right(), Shortened::Never);
        if !belongs {
            let hint = strings::this_file(exe);
            l.two_lines(1, Glyph::Folder, strings::nothing_installed(), &hint, beside_button, Shortened::InPath);
            l.start_button(1, id::SHOW_FILE, strings::show_file());
        }
        l.card(None, 3, ROW);
        l.languages(0, s.language, 92);
        l.switch(1, id::AUTOSTART, strings::start_with_windows(), autostart);
        l.switch(2, id::SHOW_START, strings::show_this_window(), s.show_start_window);

        let top = l.last_card().rect.b + 14;
        let button = |left| Rect::from_size(left, top, START_BUTTON_WIDTH, BUTTON_HEIGHT);
        l.add(Kind::Button, id::CUSTOMIZE, strings::customize(), button(right - 2 * START_BUTTON_WIDTH - 8)).group = true;
        l.add(Kind::Primary, id::OK, strings::try_capture(), button(right - START_BUTTON_WIDTH));
        l.height = top + BUTTON_HEIGHT + 16;
        l
    }

    pub fn inner(&self) -> i32 {
        self.left + PAD
    }

    pub fn inner_right(&self) -> i32 {
        self.left + CARD_WIDTH - PAD
    }

    // ---- the pages

    fn pictures(&mut self, s: &Settings, pointer_unknown: bool) {
        self.page = Some(Page::Pictures);
        self.card(Some(strings::when_saving()), 5, ROW);
        self.folder(0, id::FOLDER, id::BROWSE, &s.save_folder.to_string_lossy());
        let is_jpg = s.format == ImageFormat::Jpg;
        self.choices(1, strings::format(), 64, vec![(id::PNG, "PNG".into(), !is_jpg), (id::JPG, "JPG".into(), is_jpg)]);
        let right = self.inner_right();
        self.label(2, strings::jpeg_quality(), right - 64);
        self.field(2, Kind::Field, id::QUALITY, &s.jpeg_quality.to_string(), right - 64, right);
        self.switch(3, id::ASK, strings::ask_where_to_save(), s.ask_where_to_save);
        self.switch(4, id::NOTIFY, strings::notify_after_save(), s.notify_after_save);
        let first = i32::from(!pointer_unknown);
        self.card(Some(strings::when_capturing()), first + 4, ROW);
        if !pointer_unknown {
            self.switch(0, id::CURSOR, strings::capture_cursor(), s.capture_cursor);
        }
        self.switch(first, id::TASKBAR, strings::include_taskbar(), s.include_taskbar);
        self.switch(first + 1, id::CAPTURE_SOUND, strings::capture_sound(), s.capture_sound);
        self.switch(first + 2, id::MAGNIFIER, strings::show_magnifier(), s.magnifier);
        self.places(first + 3, id::IMAGE_STAMP, s.image_stamp);
    }

    fn recording(&mut self, s: &Settings, clicks_unknown: bool) {
        self.page = Some(Page::Recording);
        let setup = &s.recording;
        self.card(Some(strings::video_file()), 6, ROW);
        self.folder(0, id::VIDEO_FOLDER, id::BROWSE_VIDEOS, &s.video_folder.to_string_lossy());
        self.choices(1, strings::format(), 64, vec![(id::MP4, "MP4".into(), !setup.gif), (id::GIF, "GIF".into(), setup.gif)]);
        let is_60 = setup.fps == 60;
        self.choices(2, strings::frame_rate(), 64, vec![(id::FPS_30, "30 fps".into(), !is_60), (id::FPS_60, "60 fps".into(), is_60)]);
        let countdowns = (id::COUNTDOWN..).zip(COUNTDOWNS).map(|(id, seconds)| {
            let text = if seconds == 0 { strings::off().to_owned() } else { strings::seconds(seconds) };
            (id, text, setup.countdown == seconds)
        });
        self.choices(3, strings::countdown(), 64, countdowns.collect());
        self.places(4, id::VIDEO_STAMP, setup.stamp);
        self.switch(5, id::SHOW_VIDEO, strings::show_video_in_folder(), s.show_video_in_folder);
        self.card(Some(strings::sound_and_mouse()), if clicks_unknown { 3 } else { 5 }, ROW);
        self.switch(0, id::SYSTEM_SOUND, strings::system_sound_tip(), setup.system_sound);
        self.switch(1, id::MICROPHONE, strings::microphone_tip(), setup.microphone);
        self.switch(2, id::POINTER, strings::pointer_tip(), setup.pointer);
        if !clicks_unknown {
            self.switch(3, id::CLICK_MARK, strings::click_mark_tip(), setup.click_mark);
            self.switch(4, id::CLICK_SOUND, strings::click_sound_tip(), setup.click_sound);
        }
    }

    fn shortcuts(&mut self, s: &Settings, keys: &Keys) {
        self.page = Some(Page::Shortcuts);
        let listed = if let Keys::Listed(on) = keys { Some(*on) } else { None };
        self.card(Some(strings::shortcuts()), if listed.is_some() { 5 } else { 4 }, ROW);
        self.shortcut(0, id::REGION, strings::capture_region(), s.region_hotkey);
        self.shortcut(1, id::SCREEN, strings::capture_screen(), s.screen_hotkey);
        self.shortcut(2, id::RECORD, strings::record_screen(), s.record_hotkey);
        self.shortcut(3, id::PAUSE, strings::pause_or_resume(), s.pause_hotkey);
        if let Some(on) = listed {
            self.switch(4, id::LIST_KEYS, strings::use_listed_keys(), on);
        }
        let below = self.last_card().rect.b + 8;
        self.add(Kind::Hint, 0, strings::shortcut_hint(), Rect::from_size(self.left + 2, below, CARD_WIDTH - 4, 20));
    }

    fn general(&mut self, s: &Settings, autostart: bool, shortcut: Option<bool>) {
        self.page = Some(Page::General);
        self.card(Some(strings::general()), 3 + shortcut.is_some() as i32, ROW);
        self.languages(0, s.language, 112);
        let names = [strings::theme_system(), strings::theme_light(), strings::theme_dark()];
        let themes = (id::THEME..).zip(ThemeChoice::ALL).zip(names).map(|((id, theme), name)| (id, name.to_owned(), s.theme == theme));
        self.choices(1, strings::theme(), 112, themes.collect());
        self.switch(2, id::AUTOSTART, strings::start_with_windows(), autostart);
        if let Some(on) = shortcut {
            self.switch(3, id::SHORTCUT, strings::shortcut_on_desktop(), on);
        }
        self.card(Some(strings::watermark()), 2, ROW);
        self.switch(0, id::WATERMARK, strings::use_watermark(), s.watermark);
        let left = self.inner() + 104;
        self.label(1, strings::watermark_text(), left);
        self.field(1, Kind::Field, id::WATERMARK_TEXT, &s.watermark_text, left, self.inner_right());
    }

    fn about(&mut self, version: &str, update: &Update) {
        self.page = Some(Page::About);
        let (left, beside, (top, _)) = (self.left, self.left + 84, ABOUT_ICON);
        self.add(Kind::Title, 0, &format!("SnapLite {version}"), Rect::from_size(beside, top, 300, 34));
        self.add(Kind::Hint, 0, strings::about_text(), Rect::from_size(beside, top + 36, 300, 20));
        self.add(Kind::Paragraph, 0, strings::privacy(), Rect::from_size(left, top + 84, CARD_WIDTH, 48));
        // It says something else at each step, but stays where it is and as wide as it is.
        let button = |left, width| Rect::from_size(left, top + 142, width, BUTTON_HEIGHT);
        self.add(Kind::Button, id::UPDATE, &strings::update_button(update), button(left, 200)).group = true;
        self.add(Kind::Button, id::WEBSITE, strings::website(), button(left + 208, 128));
        self.add(Kind::Hint, 0, &strings::update_state(update), Rect::from_size(left, top + 142 + BUTTON_HEIGHT + 10, CARD_WIDTH, 20));
    }

    // ---- what pages are made of

    fn add(&mut self, kind: Kind, id: i32, text: &str, rect: Rect) -> &mut Control {
        self.controls.push(Control {
            kind,
            id,
            text: text.to_owned(),
            group: false,
            shortened: Shortened::Never,
            rect,
            page: self.page,
            icon: None,
            first: false,
            last: false,
            own_font: false,
            place: StampPlace::None,
            on: false,
        });
        self.controls.last_mut().expect("it was just added")
    }

    fn last_card(&self) -> Card {
        *self.cards.last().expect("a page begins with a card")
    }

    /// Starts a card, under the last one of the page. What is added to a row goes on it.
    fn card(&mut self, title: Option<&str>, rows: i32, row: i32) {
        let page = self.page.expect("cards are on pages");
        let mut top = match self.cards.last() {
            Some(last) if last.page == page => last.rect.b + CARD_GAP,
            _ if page == Page::Start => START_ICON.0 + START_ICON.1 + 16,
            _ => TOP,
        };
        if let Some(title) = title {
            self.add(Kind::Header, 0, title, Rect::new(self.left + 2, top, self.left + CARD_WIDTH, top + CAPTION));
            top += CAPTION;
        }
        self.cards.push(Card { rect: Rect::from_size(self.left, top, CARD_WIDTH, rows * row), page, row });
    }

    /// The place for a control in a row of the current card.
    fn in_row(&self, row: i32, left: i32, right: i32, height: i32) -> Rect {
        let card = self.last_card();
        let middle = card.rect.t + row * card.row + card.row / 2;
        Rect::new(left, middle - height / 2, right, middle + height / 2)
    }

    /// It ends before what it belongs to, or it would be painted over that.
    fn label(&mut self, row: i32, text: &str, right: i32) {
        self.add(Kind::Label, 0, text, self.in_row(row, self.inner(), right - 8, LINE));
    }

    fn field(&mut self, row: i32, kind: Kind, id: i32, text: &str, left: i32, right: i32) {
        self.add(kind, id, text, self.in_row(row, left, right, LINE)).group = true;
    }

    fn switch(&mut self, row: i32, id: i32, text: &str, on: bool) {
        let area = self.in_row(row, self.inner(), self.inner_right(), ROW - 4);
        let control = self.add(Kind::Switch, id, text, area);
        (control.group, control.on) = (true, on);
    }

    /// Choices beside each other, `width` wide each.
    fn choices(&mut self, row: i32, label: &str, width: i32, choices: Vec<Choice>) {
        let (count, right) = (choices.len() as i32, self.inner_right());
        self.label(row, label, right - count * width);
        for (i, (id, text, on)) in (0..).zip(choices) {
            let left = right - (count - i) * width;
            let area = self.in_row(row, left, left + width, LINE);
            let control = self.add(Kind::Segment, id, &text, area);
            (control.group, control.first, control.last, control.on) = (i == 0, i == 0, i == count - 1, on);
        }
    }

    fn languages(&mut self, row: i32, chosen: Language, width: i32) {
        let languages = (id::LANGUAGE..).zip(Language::ALL).map(|(id, l)| (id, l.name().to_owned(), l == chosen));
        self.choices(row, strings::language_label(), width, languages.collect());
        let from = self.controls.len() - Language::ALL.len();
        self.controls[from..].iter_mut().for_each(|c| c.own_font = true);
    }

    /// Where the date and time go in a picture.
    fn places(&mut self, row: i32, id: i32, chosen: StampPlace) {
        const OFF_WIDTH: i32 = 64;
        let names = [
            strings::off(),
            strings::top_left(),
            strings::top_middle(),
            strings::top_right(),
            strings::bottom_left(),
            strings::bottom_middle(),
            strings::bottom_right(),
        ];
        let mut left = self.inner_right() - OFF_WIDTH - (names.len() as i32 - 1) * PLACE_WIDTH;
        self.label(row, strings::add_date_and_time(), left);
        for (i, (name, place)) in (0..).zip(names.into_iter().zip(StampPlace::ALL)) {
            let width = if i == 0 { OFF_WIDTH } else { PLACE_WIDTH };
            let area = self.in_row(row, left, left + width, LINE);
            let control = self.add(Kind::Segment, id + i, name, area);
            (control.group, control.first, control.last) = (i == 0, i == 0, i as usize == names.len() - 1);
            (control.place, control.on) = (place, place == chosen);
            left += width;
        }
    }

    fn folder(&mut self, row: i32, id: i32, browse: i32, folder: &str) {
        let (left, right) = (self.inner() + 104, self.inner_right());
        self.label(row, strings::folder(), left);
        self.field(row, Kind::Field, id, folder, left, right - BROWSE_WIDTH - 8);
        self.add(Kind::Button, browse, strings::browse(), self.in_row(row, right - BROWSE_WIDTH, right, LINE));
    }

    fn shortcut(&mut self, row: i32, id: i32, label: &str, value: Hotkey) {
        let right = self.inner_right();
        self.label(row, label, right - 196);
        self.field(row, Kind::Shortcut, id, &value.to_string(), right - 196, right);
    }

    // ---- only in the start window

    fn icon(&mut self, row: i32, glyph: Glyph) {
        self.icons.push((glyph, self.in_row(row, self.inner() - 4, self.inner() + 20, 24)));
    }

    fn start_button(&mut self, row: i32, id: i32, text: &str) {
        let right = self.inner_right();
        self.add(Kind::Button, id, text, self.in_row(row, right - START_BUTTON_WIDTH, right, LINE)).group = true;
    }

    fn shown_shortcut(&mut self, row: i32, glyph: Glyph, text: &str, key: Hotkey) {
        let keys = if key.is_set() { key.shown() } else { strings::no_shortcut().to_owned() };
        let right = self.inner_right();
        let left = right - text::width(&keys, Font::label(14)) - 22;
        self.icon(row, glyph);
        self.add(Kind::Label, 0, text, self.in_row(row, self.inner() + BESIDE_ICON, left - 8, LINE));
        self.add(Kind::Key, 0, &keys, self.in_row(row, left, right, 26));
    }

    fn two_lines(&mut self, row: i32, glyph: Glyph, text: &str, hint: &str, right: i32, shortened: Shortened) {
        let r = self.in_row(row, self.inner() + BESIDE_ICON, right, 40);
        self.icon(row, glyph);
        self.add(Kind::Label, 0, text, Rect { b: r.t + 21, ..r });
        self.add(Kind::Hint, 0, hint, Rect { t: r.t + 22, ..r }).shortened = shortened;
    }
}
