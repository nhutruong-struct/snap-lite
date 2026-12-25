//! What UI Automation tells about the parts of an app's window.

use snaplite_core::geometry::Rect;
use snaplite_core::overlay::AppWindow;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationCondition, IUIAutomationElement, TreeScope_Children,
    UIA_BoundingRectanglePropertyId,
};

use super::from_win;
use crate::regions::{MAX_CHILDREN, PATIENCE, Parts};

/// Keeps COM ready on a thread. Everything made with it has to be gone before.
struct Com;

impl Com {
    /// Not the thread type of the main thread: UI Automation asks for one without a message loop.
    fn new() -> Option<Self> {
        // SAFETY: undone when it is dropped, on the same thread.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok().then_some(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: it was initialized on this thread.
        unsafe { CoUninitialize() };
    }
}

pub struct Automation {
    screen: Rect,
    automation: IUIAutomation2,
    request: IUIAutomationCacheRequest,
    everything: IUIAutomationCondition,
    /// The last one, so that it goes last.
    _com: Com,
}

impl Automation {
    /// `screen` is the captured area.
    pub fn new(screen: Rect) -> Option<Self> {
        let com = Com::new()?;
        // SAFETY: COM is ready on this thread.
        let made = unsafe {
            || -> windows::core::Result<_> {
                let automation: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
                automation.SetConnectionTimeout(PATIENCE.as_millis() as u32)?;
                automation.SetTransactionTimeout(PATIENCE.as_millis() as u32)?;
                let request = automation.CreateCacheRequest()?;
                request.AddProperty(UIA_BoundingRectanglePropertyId)?;
                let everything = automation.CreateTrueCondition()?;
                Ok((automation, request, everything))
            }()
        };
        let (automation, request, everything) = made.ok()?;
        Some(Self { screen, automation, request, everything, _com: com })
    }

    /// Asks the app for all children and their positions in one go.
    fn children_of(&self, parent: &IUIAutomationElement) -> windows::core::Result<Vec<(IUIAutomationElement, Rect)>> {
        // SAFETY: calls of COM objects that live on this thread.
        unsafe {
            let all = parent.FindAllBuildCache(TreeScope_Children, &self.everything, &self.request)?;
            let mut found = Vec::new();
            for i in 0..all.Length()?.min(MAX_CHILDREN as i32) {
                let Ok(element) = all.GetElement(i) else { continue };
                let Ok(r) = element.CachedBoundingRectangle() else { continue };
                found.push((element, from_win(r).offset(-self.screen.l, -self.screen.t)));
            }
            Ok(found)
        }
    }
}

impl Parts for Automation {
    type Part = IUIAutomationElement;

    fn of_window(&mut self, window: AppWindow) -> Option<IUIAutomationElement> {
        // SAFETY: a window that is gone is refused.
        unsafe { self.automation.ElementFromHandle(HWND(window.handle as *mut _)) }.ok()
    }

    fn inside(&mut self, part: &IUIAutomationElement) -> Vec<(IUIAutomationElement, Rect)> {
        self.children_of(part).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};
    use std::time::{Duration, Instant};

    use snaplite_core::geometry::Point;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, SW_SHOWNOACTIVATE, ShowWindow, WINDOW_EX_STYLE,
        WS_CHILD, WS_EX_TOOLWINDOW, WS_VISIBLE,
    };
    use windows::core::w;

    use super::super::create_window;
    use super::*;
    use crate::regions::RegionFinder;

    /// The window has to answer meanwhile.
    fn wait_for(answers: &Receiver<(isize, Vec<Rect>)>) -> Option<(isize, Vec<Rect>)> {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            let mut msg = MSG::default();
            // SAFETY: the usual message loop.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            if let Ok(answer) = answers.recv_timeout(Duration::from_millis(5)) {
                return Some(answer);
            }
        }
        None
    }

    #[test]
    fn the_parts_of_a_window_are_found_from_outside_to_inside() {
        // Where nobody sees it.
        let screen = Rect::from_size(-30_000, -30_000, 1000, 800);
        let window = create_window(w!("STATIC"), "parts", WS_EX_TOOLWINDOW, screen).unwrap();
        let part = |parent: HWND, l, t, w, h| unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_CHILD | WS_VISIBLE, l, t, w, h, Some(parent), None, None, None)
                .unwrap()
        };
        let side = part(window, 0, 100, 200, 700);
        part(side, 20, 50, 100, 40);
        part(window, 200, 100, 800, 700);
        let _ = unsafe { ShowWindow(window, SW_SHOWNOACTIVATE) };

        let (tell, answers) = channel();
        let finder = RegionFinder::new(move || Automation::new(screen), move |window, regions| _ = tell.send((window, regions)));
        let app = AppWindow { handle: window.0 as isize, bounds: Rect::from_size(0, 0, 1000, 800) };
        let side = Rect::from_size(0, 100, 200, 700);
        for (p, regions) in [
            (Point::new(30, 160), vec![side, Rect::from_size(20, 150, 100, 40)]),
            (Point::new(150, 600), vec![side]),
            (Point::new(500, 500), vec![Rect::from_size(200, 100, 800, 700)]),
            (Point::new(500, 50), vec![]),
        ] {
            finder.request(app, p);
            assert_eq!(wait_for(&answers), Some((app.handle, regions)), "at {p:?}");
        }
        drop(finder);
        unsafe { DestroyWindow(window) }.unwrap();
    }
}
