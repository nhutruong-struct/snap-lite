//! Asks whether to throw the video away, with the sound that Windows has for warnings. It is left out of the video like the bar. The
//! recorder pauses meanwhile, so neither the time nor the sound gets into the video either.

use std::cell::{Cell, RefCell};

use snaplite_core::bar;
use snaplite_core::geometry::{Point, Rect};
use snaplite_core::overlay::Monitor;
use snaplite_core::recording::discard::{Answer, DiscardLayout};
use snaplite_core::strings;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FLAGS, SND_NODEFAULT, SND_SYSTEM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

use super::super::dib::Dib;
use super::super::{crash, create_window, front, mouse, point_in, register_class};
use super::{is_over, keep_out_of_captures, place_in};

const CLASS: PCWSTR = w!("SnapLite.Discard");
const HOVER_TIMER: usize = 1;
/// Clicks that come sooner were meant for what was there before: the second half of a double-click on the bar.
pub const DOUBLE_CLICK_TIME: u64 = 500;

struct Question {
    layout: DiscardLayout,
    answered: fn(Answer),
    /// The window that was in front.
    before: HWND,
    shown_at: u64,
}

thread_local! {
    static HANDLE: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static QUESTION: RefCell<Option<Question>> = const { RefCell::new(None) };
    /// The button that Enter presses, the one under the mouse and the one being pressed.
    static FOCUS: Cell<Answer> = const { Cell::new(Answer::Keep) };
    static HOVER: Cell<Option<Answer>> = const { Cell::new(None) };
    static PRESSED: Cell<Option<Answer>> = const { Cell::new(None) };
}

pub fn is_open() -> bool {
    !HANDLE.get().is_invalid()
}

/// `length` is how long the video is so far, as the bar shows it. `answered` is told once the question is gone.
pub fn ask(area: Rect, monitor: &Monitor, length: &str, was_paused: bool, answered: fn(Answer)) {
    close();
    register_class(CLASS, window_proc, HICON::default());
    let layout = DiscardLayout::new(length, was_paused, monitor.scale);
    let place = Rect::in_middle(area, monitor.work, layout.panel.width(), layout.panel.height());
    let (before, shown_at) = unsafe { (GetForegroundWindow(), GetTickCount64()) };
    FOCUS.set(Answer::Keep); // Enter must not cost a video
    HOVER.set(None);
    PRESSED.set(None);
    let Ok(hwnd) = create_window(CLASS, strings::discard_question(), WS_EX_TOPMOST | WS_EX_TOOLWINDOW, place) else {
        return answered(Answer::Keep);
    };
    QUESTION.set(Some(Question { layout, answered, before, shown_at }));
    HANDLE.set(hwnd);
    keep_out_of_captures(hwnd);
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    front::bring(hwnd);
    unsafe {
        SetTimer(Some(hwnd), HOVER_TIMER, 100, None);
        let _ = PlaySoundW(w!("SystemExclamation"), None, SND_ASYNC | SND_NODEFAULT | SND_ALIAS | SND_SYSTEM);
    }
}

pub fn answer(answer: Answer) {
    if let Some(question) = close() {
        (question.answered)(answer);
    }
}

/// Takes the question back without an answer.
pub fn take_back() {
    close();
}

fn close() -> Option<Question> {
    let hwnd = HANDLE.replace(HWND::default());
    if hwnd.is_invalid() {
        return None;
    }
    let question = QUESTION.take();
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)); // what is left of the sound would be in the video when it goes on
        if let Some(question) = &question
            && GetForegroundWindow() == hwnd
        {
            let _ = SetForegroundWindow(question.before);
        }
        let _ = DestroyWindow(hwnd);
    }
    question
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let handled = if crash::is_broken() || hwnd != HANDLE.get() { None } else { handle(hwnd, msg, wp, lp) };
    handled.map_or_else(|| unsafe { DefWindowProcW(hwnd, msg, wp, lp) }, LRESULT)
}

fn button_at(p: Point) -> Option<Answer> {
    QUESTION.with_borrow(|q| q.as_ref()?.layout.button_at(p))
}

fn change(hwnd: HWND, focus: Answer, hover: Option<Answer>) {
    if (FOCUS.replace(focus), HOVER.replace(hover)) != (focus, hover) {
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<isize> {
    match msg {
        WM_ERASEBKGND => return Some(1),
        WM_PAINT => paint(hwnd),
        // Everything but the buttons moves it when dragged, as the title of a window does.
        WM_NCHITTEST => {
            let is_button = button_at(place_in(hwnd, point_in(lp))).is_some();
            return Some(if is_button { HTCLIENT } else { HTCAPTION } as isize);
        }
        WM_SETCURSOR => {
            let shape = if HOVER.get().is_some() { IDC_HAND } else { IDC_ARROW };
            unsafe { SetCursor(LoadCursorW(None, shape).ok()) };
            return Some(1);
        }
        WM_MOUSEMOVE | WM_NCMOUSEMOVE | WM_TIMER => {
            let at = mouse();
            change(hwnd, FOCUS.get(), is_over(hwnd, at).then(|| button_at(place_in(hwnd, at))).flatten());
        }
        WM_LBUTTONDOWN => {
            let shown_at = QUESTION.with_borrow(|q| q.as_ref().map_or(0, |q| q.shown_at));
            let is_late = unsafe { GetTickCount64() } - shown_at >= DOUBLE_CLICK_TIME;
            let pressed = is_late.then(|| button_at(point_in(lp))).flatten();
            PRESSED.set(pressed);
            if let Some(pressed) = pressed {
                change(hwnd, pressed, HOVER.get());
            }
        }
        WM_LBUTTONUP => {
            if let Some(pressed) = PRESSED.take()
                && button_at(point_in(lp)) == Some(pressed)
            {
                answer(pressed);
            }
        }
        WM_KEYDOWN if lp.0 & 0x4000_0000 == 0 => match VIRTUAL_KEY(wp.0 as u16) {
            // Not one that is held down.
            VK_ESCAPE => answer(Answer::Keep),
            VK_RETURN | VK_SPACE => answer(FOCUS.get()),
            VK_TAB | VK_LEFT | VK_RIGHT => change(hwnd, FOCUS.get().other(), HOVER.get()),
            _ => {}
        },
        WM_CLOSE => answer(Answer::Keep),
        _ => return None,
    }
    Some(0)
}

fn paint(hwnd: HWND) {
    let mut about = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut about) };
    QUESTION.with_borrow(|question| {
        let Some(Question { layout, .. }) = question else { return };
        let Some(mut picture) = Dib::new(layout.panel.width(), layout.panel.height()) else { return };
        let s = &mut picture.bitmap.surface();
        s.fill(layout.panel, bar::FILL);
        layout.paint(s, FOCUS.get(), HOVER.get());
        picture.copy_to(dc, layout.panel);
    });
    let _ = unsafe { EndPaint(hwnd, &about) };
}
