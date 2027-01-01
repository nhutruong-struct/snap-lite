//! The settings: a list of pages on the left, one page at a time on the right. Everything that can be operated is a standard Windows
//! control, so the keyboard and screen readers work as everywhere; only their looks are drawn here. The start window, which tells
//! that SnapLite runs and where to find it, is one more page, shown alone in a window of its own. At most one of the two is open.
//!
//! Almost every call of Windows sends messages back to the window before it returns. What the window knows is therefore only looked
//! at in short: nothing of it is borrowed while Windows is called.

mod painting;

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;

use snaplite_core::app::hotkey::{Hotkey, Modifiers};
use snaplite_core::app::settings::ImageFormat;
use snaplite_core::app::theme::ThemeChoice;
use snaplite_core::geometry::Rect;
use snaplite_core::input::Key;
use snaplite_core::recording::setup::{COUNTDOWNS, RecordingSetup};
use snaplite_core::stamp::StampPlace;
use snaplite_core::strings::{self, Language};
use snaplite_core::text::{self, Font};
use snaplite_core::watermark;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DWMWA_TRANSITIONS_FORCEDISABLED;
use windows::Win32::Graphics::Gdi::{HDC, InvalidateRect};
use windows::Win32::UI::Controls::{
    EM_SETMARGINS, ICC_STANDARD_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, SetFocus, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_ESCAPE, VK_LWIN, VK_MENU, VK_RETURN, VK_RWIN, VK_SHIFT,
    VK_SNAPSHOT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use painting::{Brushes, Fonts};

use super::{
    app_icon, appearance, crash, desktop_shortcut, dialogs, explorer, from_win, front, is_down, keys, main_window, message, module, mouse,
    point_in, register_class, registry, screen, single_instance, to_win, trim_memory, warn, window_text,
};
pub use crate::settings_layout::Page;
use crate::settings_layout::{Card, Control, Desktop, Kind, LINE, Layout, Shortened, id};
use crate::state::{self, settings};
use crate::update;

const CLASS: PCWSTR = w!("SnapLite.Settings");
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);
const REBUILD: u32 = WM_APP + 1;
const TEXT_INSET: i32 = 9;

// Of the state of the keyboard frames: hide them, show them, and which it is.
const HIDE_FOCUS: usize = 1 | 1 << 16;
const SHOW_FOCUS: usize = 2 | 1 << 16;

struct Item {
    hwnd: HWND,
    control: Control,
}

struct State {
    hwnd: Cell<HWND>,
    dpi: Cell<i32>,
    page: Cell<Page>,
    /// Its size and the edges of what is on a page, in 96-dpi pixels.
    width: Cell<i32>,
    height: Cell<i32>,
    left: Cell<i32>,
    lines: Cell<(i32, i32)>,
    items: RefCell<Vec<Item>>,
    cards: RefCell<Vec<Card>>,
    icons: RefCell<Vec<(snaplite_core::icons::Glyph, Rect)>>,
    /// What is in the boxes for shortcuts.
    hotkeys: RefCell<Vec<(HWND, Hotkey)>>,
    fonts: Cell<Fonts>,
    brushes: Cell<Brushes>,
    /// The shortcuts that another app has taken, or an empty text.
    taken: RefCell<String>,
    /// The setup for recordings that the window opened with.
    shown_setup: Cell<RecordingSetup>,
    /// What Windows does with boxes to type into.
    edit_proc: Cell<WNDPROC>,
}

thread_local!(static STATE: State = State {
    hwnd: Cell::default(),
    dpi: Cell::new(96),
    page: Cell::new(Page::Pictures),
    width: Cell::new(0),
    height: Cell::new(0),
    left: Cell::new(0),
    lines: Cell::new((0, 0)),
    items: RefCell::default(),
    cards: RefCell::default(),
    icons: RefCell::default(),
    hotkeys: RefCell::default(),
    fonts: Cell::default(),
    brushes: Cell::default(),
    taken: RefCell::default(),
    shown_setup: Cell::default(),
    edit_proc: Cell::new(None),
});

fn window() -> HWND {
    STATE.with(|s| s.hwnd.get())
}

fn is_shown() -> bool {
    !window().is_invalid()
}

fn page() -> Page {
    STATE.with(|s| s.page.get())
}

fn is_start() -> bool {
    page() == Page::Start
}

/// Whether the settings are open. The start window does not count: it changes no shortcuts.
pub fn is_open() -> bool {
    is_shown() && !is_start()
}

/// A length in 96-dpi pixels as it is on this monitor.
fn px(length: i32) -> i32 {
    length * STATE.with(|s| s.dpi.get()) / 96
}

fn px_rect(r: Rect) -> Rect {
    Rect::new(px(r.l), px(r.t), px(r.r), px(r.b))
}

/// A copy of what is known about a control.
fn control_of(hwnd: HWND) -> Option<Control> {
    STATE.with(|s| s.items.borrow().iter().find(|i| i.hwnd == hwnd).map(|i| i.control.clone()))
}

fn items() -> Vec<(HWND, Control)> {
    STATE.with(|s| s.items.borrow().iter().map(|i| (i.hwnd, i.control.clone())).collect())
}

/// The control with a number, or nothing that Windows would know.
fn item(id: i32) -> HWND {
    STATE.with(|s| s.items.borrow().iter().find(|i| i.control.id == id).map_or(HWND::default(), |i| i.hwnd))
}

fn send(hwnd: HWND, message: u32, wp: usize, lp: isize) -> isize {
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wp)), Some(LPARAM(lp))) }.0
}

fn focus(hwnd: HWND) {
    let _ = unsafe { SetFocus(Some(hwnd)) };
}

fn set_text(hwnd: HWND, text: &str) {
    let _ = unsafe { SetWindowTextW(hwnd, &HSTRING::from(text)) };
}

/// To be asked for every message before it is handled. Returns whether that is done with this.
pub fn handle_dialog_message(msg: &MSG) -> bool {
    let hwnd = window();
    if hwnd.is_invalid() {
        return false;
    }
    // Enter that is still held down, from opening the exe or from a button here, is no answer to the window that just appeared.
    let is_held_enter = msg.message == WM_KEYDOWN && msg.wParam.0 == VK_RETURN.0 as usize && msg.lParam.0 & 0x4000_0000 != 0;
    unsafe { (is_held_enter && (msg.hwnd == hwnd || IsChild(hwnd, msg.hwnd).as_bool())) || IsDialogMessageW(hwnd, msg).as_bool() }
}

pub fn open(page: Page) {
    if is_open() {
        front::bring(window());
        if page != Page::Pictures {
            show_page(page);
        }
        return;
    }
    close_start(false);
    STATE.with(|s| s.page.set(page));
    create(strings::settings_title());
    focus(item(id::NAV + page as i32));
}

/// Tells that SnapLite runs, what to press and where to find it. Settings that are open come to the front instead. `taken` names the
/// shortcuts that another app has taken, or is empty.
pub fn open_start(taken: &str) {
    STATE.with(|s| s.taken.replace(taken.to_owned()));
    if is_shown() {
        if is_start() {
            rebuild();
        }
        front::bring(window());
    } else {
        STATE.with(|s| s.page.set(Page::Start));
        create("SnapLite");
    }
    if is_start() {
        focus(item(id::OK));
    }
}

/// `at_once` means without fading out, so that it is not in a picture taken right after.
pub fn close_start(at_once: bool) {
    if !is_shown() || !is_start() {
        return;
    }
    if at_once {
        appearance::set_attribute(window(), DWMWA_TRANSITIONS_FORCEDISABLED, BOOL::from(true));
    }
    let _ = unsafe { DestroyWindow(window()) };
}

fn create(title: &str) {
    let classes = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_STANDARD_CLASSES };
    let _ = unsafe { InitCommonControlsEx(&classes) };
    register_class(CLASS, window_proc, app_icon(32));

    // Created on the monitor under the mouse, then sized for that monitor's scale.
    let work = screen::monitor_at(Rect::at(mouse())).work;
    let title = HSTRING::from(title);
    // SAFETY: the texts live until the call returns.
    let created =
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), CLASS, &title, STYLE, work.l, work.t, 100, 100, None, None, Some(module()), None) };
    let hwnd = match created {
        Ok(hwnd) => hwnd,
        Err(e) => return crash::log(&strings::window_failed(e.code().0)),
    };
    STATE.with(|s| s.hwnd.set(hwnd));
    apply_theme();
    create_controls();
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    let frame = frame(dpi);
    let (x, y) = ((work.l + work.r - frame.width()) / 2, work.t.max((work.t + work.b - frame.height()) / 2));
    let _ = unsafe { SetWindowPos(hwnd, None, x, y, frame.width(), frame.height(), SWP_NOZORDER) };
    apply_dpi(dpi);
    show_page(page());
    send(hwnd, WM_CHANGEUISTATE, HIDE_FOCUS, 0); // no focus frame until the keyboard is used
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    front::bring(hwnd);
}

/// The size of the window with its title bar.
fn frame(dpi: i32) -> Rect {
    let (width, height) = STATE.with(|s| (s.width.get(), s.height.get()));
    let mut r = RECT { right: width * dpi / 96, bottom: height * dpi / 96, ..Default::default() };
    let _ = unsafe { AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE(0), dpi as u32) };
    from_win(r)
}

fn create_controls() {
    let autostart = registry::starts_with_windows();
    let layout = if is_start() {
        let exe = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
        let taken = STATE.with(|s| s.taken.borrow().clone());
        settings(|s| Layout::start(s, autostart, &Desktop::usual(taken), &exe))
    } else {
        settings(|s| {
            Layout::settings(
                s,
                autostart,
                &single_instance::version(),
                &Desktop { shortcut: Some(desktop_shortcut::exists()), update: update::state(), ..Desktop::usual(String::new()) },
            )
        })
    };
    let (parent, lines, controls) = (window(), (layout.inner(), layout.inner_right()), layout.controls);
    STATE.with(|s| {
        s.width.set(layout.width);
        s.height.set(layout.height);
        s.left.set(layout.left);
        s.lines.set(lines);
        s.cards.replace(layout.cards);
        s.icons.replace(layout.icons);
        s.items.borrow_mut().clear();
        s.hotkeys.borrow_mut().clear();
        s.shown_setup.set(settings(|s| s.recording));
    });
    for control in controls {
        let class = match control.kind {
            Kind::Field | Kind::Shortcut => w!("EDIT"),
            Kind::Button | Kind::Primary | Kind::Switch | Kind::Segment | Kind::Nav => w!("BUTTON"),
            _ => w!("STATIC"),
        };
        let visible = if control.page.is_none() { WS_VISIBLE.0 } else { 0 };
        let style = WINDOW_STYLE(WS_CHILD.0 | visible | style_of(&control));
        let (text, menu) = (HSTRING::from(&control.text), HMENU(control.id as *mut _));
        // SAFETY: the texts live until the call returns.
        let created =
            unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), class, &text, style, 0, 0, 0, 0, Some(parent), Some(menu), Some(module()), None) };
        let Ok(hwnd) = created else { continue };
        let is_on = if control.kind == Kind::Nav { control.id == id::NAV + page() as i32 } else { control.on };
        if is_on {
            send(hwnd, BM_SETCHECK, 1, 0);
        }
        if control.kind == Kind::Shortcut {
            let value = Hotkey::parse(&control.text).unwrap_or_default();
            // SAFETY: what is replaced is called by the new procedure.
            let before = unsafe { SetWindowLongPtrW(hwnd, GWLP_WNDPROC, shortcut_proc as *const () as isize) };
            STATE.with(|s| {
                s.hotkeys.borrow_mut().push((hwnd, value));
                s.edit_proc.set(unsafe { std::mem::transmute::<isize, WNDPROC>(before) });
            });
        }
        STATE.with(|s| s.items.borrow_mut().push(Item { hwnd, control }));
    }
    if !is_start() {
        enable_for_format();
    }
}

/// What Windows calls the style of a control, besides what all of them have.
fn style_of(control: &Control) -> u32 {
    // Of texts: SS_CENTER, SS_CENTERIMAGE, SS_NOPREFIX, SS_ENDELLIPSIS, SS_PATHELLIPSIS.
    const CENTRED: u32 = 0x1;
    const LINE_IN_MIDDLE: u32 = 0x200;
    const NO_PREFIX: u32 = 0x80;
    const END_ELLIPSIS: u32 = 0x4000;
    const PATH_ELLIPSIS: u32 = 0x8000;
    let shortened = match control.shortened {
        Shortened::Never => 0,
        Shortened::AtEnd => END_ELLIPSIS,
        Shortened::InPath => PATH_ELLIPSIS,
    };
    let tab = WS_TABSTOP.0 | if control.group { WS_GROUP.0 } else { 0 };
    match control.kind {
        Kind::Hint | Kind::Paragraph => NO_PREFIX | shortened,
        Kind::Header | Kind::Label | Kind::Title => LINE_IN_MIDDLE | shortened,
        Kind::Key => LINE_IN_MIDDLE | CENTRED,
        Kind::Field if control.id == id::QUALITY => tab | ES_NUMBER as u32,
        Kind::Field => tab | ES_AUTOHSCROLL as u32,
        Kind::Shortcut => tab | (ES_AUTOHSCROLL | ES_READONLY) as u32,
        Kind::Button => tab,
        Kind::Primary => tab | BS_DEFPUSHBUTTON as u32,
        Kind::Switch => tab | BS_AUTOCHECKBOX as u32,
        Kind::Segment | Kind::Nav => tab | BS_AUTORADIOBUTTON as u32,
    }
}

/// Makes the controls anew: in another language, or in the start window with other shortcuts. What was entered in the settings
/// stays.
fn rebuild() {
    let hwnd = window();
    let focused = control_of(unsafe { GetFocus() }).map_or(0, |c| c.id);
    let frame_hidden = send(hwnd, WM_QUERYUISTATE, 0, 0) & 1 != 0;
    let entered: Vec<(String, isize)> = items().iter().map(|(h, _)| (window_text(*h), send(*h, BM_GETCHECK, 0, 0))).collect();
    let (hotkeys, shown_setup) = STATE.with(|s| (s.hotkeys.borrow().clone(), s.shown_setup.get()));
    for (hwnd, _) in items() {
        let _ = unsafe { DestroyWindow(hwnd) };
    }
    create_controls();
    if !is_start() {
        set_text(hwnd, strings::settings_title());
        // The same ones in every language.
        for ((hwnd, control), (text, check)) in items().into_iter().zip(entered) {
            match control.kind {
                Kind::Switch | Kind::Segment => _ = send(hwnd, BM_SETCHECK, check as usize, 0),
                Kind::Field | Kind::Shortcut => set_text(hwnd, &text),
                _ => {}
            }
        }
        STATE.with(|s| {
            for (new, (_, key)) in s.hotkeys.borrow_mut().iter_mut().zip(hotkeys) {
                new.1 = key;
            }
            s.shown_setup.set(shown_setup);
        });
        enable_for_format();
    }
    let dpi = STATE.with(|s| s.dpi.get());
    let frame = frame(dpi);
    let _ = unsafe { SetWindowPos(hwnd, None, 0, 0, frame.width(), frame.height(), SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE) };
    apply_dpi(dpi);
    show_page(page());
    // New controls do not know whether the keyboard is used.
    send(hwnd, WM_UPDATEUISTATE, if frame_hidden { HIDE_FOCUS } else { SHOW_FOCUS }, 0);
    let again = if focused == 0 { HWND::default() } else { item(focused) }; // texts have the number 0
    focus(if again.is_invalid() { item(id::OK) } else { again });
}

fn show_page(page: Page) {
    STATE.with(|s| s.page.set(page));
    for (i, listed) in Page::LISTED.into_iter().enumerate() {
        let entry = item(id::NAV + i as i32);
        if !entry.is_invalid() {
            send(entry, BM_SETCHECK, (listed == page) as usize, 0);
        }
    }
    for (hwnd, control) in items() {
        if let Some(on) = control.page {
            let _ = unsafe { ShowWindow(hwnd, if on == page { SW_SHOWNA } else { SW_HIDE }) };
        }
    }
    repaint_all();
}

fn repaint_all() {
    let _ = unsafe { InvalidateRect(Some(window()), None, false) };
}

fn apply_theme() {
    let page_color = if is_start() { appearance::colors().page } else { appearance::colors().side };
    STATE.with(|s| s.brushes.replace(Brushes::new(appearance::colors()))).delete();
    appearance::apply_to_title_bar(window(), page_color);
    appearance::apply_to_menus();
    for (hwnd, _) in items() {
        let _ = unsafe { InvalidateRect(Some(hwnd), None, true) };
    }
    repaint_all();
}

fn apply_dpi(dpi: i32) {
    STATE.with(|s| s.dpi.set(dpi));
    let fonts = Fonts::new(px);
    let old = STATE.with(|s| s.fonts.replace(fonts));
    let (typed, label, height) = (Font::typed(px(14)), Font::label(px(14)), px(LINE));
    // Windows centres the box of a text, not its letters. Its texts go up to the line of those that are drawn here.
    let rise = (height - text::line_height(label)) / 2 - text::centre(0, height, label);
    for (hwnd, control) in items() {
        send(hwnd, WM_SETFONT, fonts.of(&control).0 as usize, 1);
        let mut r = px_rect(control.rect);
        match control.kind {
            Kind::Field | Kind::Shortcut => {
                // A single-line edit control puts its text at the top, so it is only as tall as that and sits in the middle of a
                // frame that the window paints.
                const BOTH_MARGINS: usize = 3;
                send(hwnd, EM_SETMARGINS, BOTH_MARGINS, 0);
                let inset = px(TEXT_INSET);
                let top = text::centre(r.t, r.height(), typed);
                r = Rect::from_size(r.l + inset, top, r.width() - 2 * inset, text::line_height(typed));
            }
            Kind::Key => r = r.inflate(-px(3)).offset(0, -rise), // in a frame too
            Kind::Label => r = r.offset(0, -rise),
            _ => {}
        }
        let _ = unsafe { MoveWindow(hwnd, r.l, r.t, r.width(), r.height(), true) };
    }
    old.delete();
    repaint_all();
}

// ---- behaviour

fn is_checked(id: i32) -> bool {
    send(item(id), BM_GETCHECK, 0, 0) == 1
}

/// The first of several choices that is on, whose numbers follow each other.
fn chosen<T: Copy>(first: i32, choices: &[T]) -> T {
    let on = (first..).zip(choices).find(|&(id, _)| is_checked(id));
    *on.map_or(&choices[0], |(_, choice)| choice)
}

/// A GIF has no sound and a frame rate of its own.
fn enable_for_format() {
    let is_video = !is_checked(id::GIF);
    for id in [id::FPS_30, id::FPS_60, id::SYSTEM_SOUND, id::MICROPHONE, id::CLICK_SOUND] {
        let _ = unsafe { EnableWindow(item(id), is_video) };
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = if crash::is_broken() || hwnd != window() { None } else { handle(hwnd, msg, wp, lp) };
    handled.map_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) }, LRESULT)
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<isize> {
    let sender = HWND(lp.0 as *mut _);
    match msg {
        WM_COMMAND => match (wp.0 >> 16) as u32 {
            EN_SETFOCUS | EN_KILLFOCUS => painting::repaint_field(sender),
            0 => on_command((wp.0 & 0xFFFF) as i32),
            _ => {}
        },
        WM_NOTIFY => {
            // SAFETY: this is what Windows hands over with this message and this code.
            let draws =
                unsafe { (*(lp.0 as *const NMHDR)).code == NM_CUSTOMDRAW && painting::draw_control(&*(lp.0 as *const NMCUSTOMDRAW)) };
            const SKIP_DEFAULT: isize = 4;
            return draws.then_some(SKIP_DEFAULT);
        }
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => painting::paint(hwnd),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            return Some(painting::background(HDC(wp.0 as *mut _), sender).0 as isize);
        }
        WM_LBUTTONDOWN => {
            let p = point_in(lp);
            let is_box = |c: &Control| matches!(c.kind, Kind::Field | Kind::Shortcut) && c.page == Some(page());
            // Clicked beside the text.
            if let Some((field, _)) = items().into_iter().find(|(_, c)| is_box(c) && px_rect(c.rect).contains(p)) {
                focus(field);
            }
        }
        WM_SETTINGCHANGE => {
            apply_theme();
            return None;
        }
        WM_DPICHANGED => {
            // SAFETY: this is what Windows hands over with this message.
            let r = from_win(unsafe { *(lp.0 as *const RECT) });
            let _ = unsafe { SetWindowPos(hwnd, None, r.l, r.t, r.width(), r.height(), SWP_NOZORDER | SWP_NOACTIVATE) };
            apply_dpi((wp.0 & 0xFFFF) as i32);
        }
        REBUILD => rebuild(),
        WM_CLOSE => _ = unsafe { DestroyWindow(hwnd) },
        WM_DESTROY => on_destroyed(),
        _ => return None,
    }
    Some(0)
}

fn on_destroyed() {
    let was_start = is_start();
    STATE.with(|s| {
        s.hwnd.set(HWND::default());
        s.items.borrow_mut().clear();
        s.hotkeys.borrow_mut().clear();
        s.fonts.take().delete();
        s.brushes.take().delete();
    });
    // Shown, but perhaps not saved.
    let (language, theme) = settings(|s| (s.language, s.theme));
    strings::set_language(language);
    if appearance::choice() != theme {
        appearance::choose(theme);
        appearance::apply_to_menus();
    }
    text::release();
    if !was_start {
        main_window::resume_hotkeys();
    }
    trim_memory();
}

/// What is chosen in the start window counts at once: there is nothing to save or cancel.
fn on_start_command(id: i32) {
    match id {
        id::OK => main_window::try_capture(),
        id::CANCEL => close_start(false),
        id::CUSTOMIZE => main_window::open_settings(Page::Pictures),
        id::CHANGE_SHORTCUT => main_window::open_settings(Page::Shortcuts),
        id::SHOW_FILE => {
            if let Ok(exe) = std::env::current_exe() {
                explorer::show_file(&exe);
            }
        }
        id::AUTOSTART => registry::start_with_windows(is_checked(id::AUTOSTART)),
        id::SHOW_START => {
            let on = is_checked(id::SHOW_START);
            settings(|s| s.show_start_window = on);
            main_window::save_settings();
        }
        _ => {
            let Some(&language) = Language::ALL.get((id - id::LANGUAGE) as usize) else { return };
            if language != settings(|s| s.language) {
                settings(|s| s.language = language);
                main_window::save_settings();
                speak(language);
                main_window::on_settings_saved();
            }
        }
    }
}

/// Changes the language of the window.
fn speak(language: Language) {
    strings::set_language(language);
    // Not now: this comes from a button that it replaces.
    let _ = unsafe { PostMessageW(Some(window()), REBUILD, WPARAM(0), LPARAM(0)) };
}

/// Something else is known about a newer version.
pub fn refresh() {
    if is_open() {
        rebuild();
    }
}

fn on_command(id: i32) {
    if is_start() {
        return on_start_command(id);
    }
    match id {
        id::OK => {
            if apply() {
                let _ = unsafe { DestroyWindow(window()) };
            }
        }
        id::CANCEL => _ = unsafe { DestroyWindow(window()) },
        id::BROWSE => browse(id::FOLDER),
        id::BROWSE_VIDEOS => browse(id::VIDEO_FOLDER),
        id::MP4 | id::GIF => enable_for_format(),
        // These two at once, so that the user sees what they choose. Closing the window without saving takes it back.
        id::THEME..id::LANGUAGE => {
            let theme = chosen(id::THEME, &ThemeChoice::ALL);
            if theme != appearance::choice() {
                appearance::choose(theme);
                apply_theme();
            }
        }
        id::LANGUAGE..id::NAV => {
            let language = chosen(id::LANGUAGE, &Language::ALL);
            if language != strings::language() {
                speak(language);
            }
        }
        id::WEBSITE => {
            let page = if strings::language() == Language::Vietnamese { "vi/" } else { "" };
            explorer::open_page(&format!("https://nhutruong-struct.github.io/snap-lite/{page}"));
        }
        id::UPDATE => update::press(),
        id::NAV..id::IMAGE_STAMP => {
            if let Some(&chosen) = Page::LISTED.get((id - id::NAV) as usize)
                && chosen != page()
            {
                show_page(chosen);
            }
        }
        _ => {}
    }
}

fn browse(field: i32) {
    if let Some(folder) = dialogs::pick_folder(window()) {
        set_text(item(field), &folder.to_string_lossy());
    }
}

/// Shows the page with a box, says what is wrong with what is in it, and returns false.
fn fail(id: i32, text: &str) -> bool {
    let the_box = item(id);
    if let Some(on) = control_of(the_box).and_then(|c| c.page)
        && on != page()
    {
        show_page(on);
    }
    warn(window(), text);
    focus(the_box);
    false
}

/// The folder in a box, or what is wrong with it. It is there afterwards.
fn usable_folder(id: i32) -> Result<PathBuf, String> {
    let folder = PathBuf::from(window_text(item(id)).trim());
    if !folder.is_absolute() {
        return Err(strings::folder_must_be_full_path().to_owned());
    }
    let folder = std::path::absolute(&folder).unwrap_or(folder);
    fs::create_dir_all(&folder).map(|()| folder).map_err(|e| strings::folder_unusable(&e.to_string()))
}

/// Checks the input and stores it. Returns false, after telling the user why, if something is wrong.
fn apply() -> bool {
    let boxes = [id::REGION, id::SCREEN, id::RECORD, id::PAUSE];
    let known = STATE.with(|s| s.hotkeys.borrow().clone());
    let keys = boxes.map(|id| known.iter().find(|k| k.0 == item(id)).map_or(Hotkey::default(), |k| k.1));
    for i in 1..keys.len() {
        if keys[i].is_set() && keys[..i].contains(&keys[i]) {
            return fail(boxes[i], strings::shortcuts_must_differ());
        }
    }
    let folder = match usable_folder(id::FOLDER) {
        Ok(folder) => folder,
        Err(reason) => return fail(id::FOLDER, &reason),
    };
    let video_folder = match usable_folder(id::VIDEO_FOLDER) {
        Ok(folder) => folder,
        Err(reason) => return fail(id::VIDEO_FOLDER, &reason),
    };
    let Some(quality) = window_text(item(id::QUALITY)).trim().parse().ok().filter(|q| (10..=100).contains(q)) else {
        return fail(id::QUALITY, strings::quality_out_of_range());
    };
    let (watermark, watermark_text) = (is_checked(id::WATERMARK), window_text(item(id::WATERMARK_TEXT)).trim().to_owned());
    if !watermark::is_usable(&watermark_text, watermark) {
        return fail(id::WATERMARK_TEXT, &strings::watermark_needs_text(watermark::MAX_LETTERS));
    }

    let setup = RecordingSetup {
        fps: if is_checked(id::FPS_60) { 60 } else { 30 },
        countdown: chosen(id::COUNTDOWN, &COUNTDOWNS),
        system_sound: is_checked(id::SYSTEM_SOUND),
        microphone: is_checked(id::MICROPHONE),
        pointer: is_checked(id::POINTER),
        click_mark: is_checked(id::CLICK_MARK),
        click_sound: is_checked(id::CLICK_SOUND),
        gif: is_checked(id::GIF),
        stamp: chosen(id::VIDEO_STAMP, &StampPlace::ALL),
    };
    let mut new = settings(|s| s.clone());
    [new.region_hotkey, new.screen_hotkey, new.record_hotkey, new.pause_hotkey] = keys;
    if setup != STATE.with(|s| s.shown_setup.get()) {
        new.recording = setup; // else keep what was chosen on the recording bar meanwhile
    }
    new.video_folder = video_folder;
    new.show_video_in_folder = is_checked(id::SHOW_VIDEO);
    new.save_folder = folder;
    new.format = if is_checked(id::JPG) { ImageFormat::Jpg } else { ImageFormat::Png };
    new.jpeg_quality = quality;
    new.ask_where_to_save = is_checked(id::ASK);
    new.notify_after_save = is_checked(id::NOTIFY);
    new.capture_cursor = is_checked(id::CURSOR);
    new.include_taskbar = is_checked(id::TASKBAR);
    new.capture_sound = is_checked(id::CAPTURE_SOUND);
    new.magnifier = is_checked(id::MAGNIFIER);
    new.image_stamp = chosen(id::IMAGE_STAMP, &StampPlace::ALL);
    (new.watermark, new.watermark_text) = (watermark, watermark_text);
    new.language = chosen(id::LANGUAGE, &Language::ALL);
    new.theme = chosen(id::THEME, &ThemeChoice::ALL);
    strings::set_language(new.language);
    appearance::choose(new.theme);
    settings(|s| *s = new);
    let autostart = is_checked(id::AUTOSTART);
    if autostart != registry::starts_with_windows() {
        registry::start_with_windows(autostart);
    }
    let shortcut = is_checked(id::SHORTCUT);
    if shortcut != desktop_shortcut::exists() {
        desktop_shortcut::set(shortcut);
    }
    if let Err(e) = state::save() {
        crash::log(&format!("settings: {e}"));
        message(Some(window()), &e.to_string(), MB_ICONERROR);
        return false;
    }
    main_window::on_settings_saved();
    true
}

/// Turns a read-only edit box into one that records the shortcut pressed in it.
unsafe extern "system" fn shortcut_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_SETFOCUS => main_window::record_hotkeys_in(hwnd),
        WM_KILLFOCUS => main_window::resume_hotkeys(),
        WM_CHAR => return LRESULT(0),
        _ => {}
    }
    let key = VIRTUAL_KEY(wp.0 as u16);
    // Windows reports PrtSc only when it is released.
    let pressed = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) || (matches!(msg, WM_KEYUP | WM_SYSKEYUP) && key == VK_SNAPSHOT);
    if pressed && !matches!(key, VK_TAB | VK_ESCAPE | VK_RETURN) {
        let modifiers = Modifiers {
            ctrl: is_down(VK_CONTROL),
            shift: is_down(VK_SHIFT),
            alt: is_down(VK_MENU),
            win: is_down(VK_LWIN) || is_down(VK_RWIN),
        };
        let hotkey = match keys::from_windows(key.0 as u32) {
            Some(Key::Backspace) if key == VK_BACK && modifiers == Modifiers::NONE => Some(Hotkey::default()),
            Some(key) => Some(Hotkey::new(modifiers, key)).filter(|h| h.is_usable()),
            None => None,
        };
        if let Some(hotkey) = hotkey {
            STATE.with(|s| s.hotkeys.borrow_mut().iter_mut().filter(|k| k.0 == hwnd).for_each(|k| k.1 = hotkey));
            set_text(hwnd, &hotkey.to_string());
        }
        return LRESULT(0);
    }
    unsafe { CallWindowProcW(STATE.with(|s| s.edit_proc.get()), hwnd, msg, wp, lp) }
}

/// What is painted has to know both, too.
fn is_field(kind: Kind) -> bool {
    matches!(kind, Kind::Field | Kind::Shortcut)
}

fn client(hwnd: HWND) -> Rect {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(hwnd, &mut r) };
    from_win(r)
}

fn invalidate(r: Rect) {
    let _ = unsafe { InvalidateRect(Some(window()), Some(&to_win(px_rect(r))), false) };
}
