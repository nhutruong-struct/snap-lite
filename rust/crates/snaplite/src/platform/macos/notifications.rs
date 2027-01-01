//! Messages of macOS that come and go by themselves.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, ProtocolObject};
use objc2::{MainThreadOnly, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSObjectProtocol, NSString};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification, UNNotificationPresentationOptions, UNNotificationRequest,
    UNNotificationResponse, UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::{app, dialog, event_loop, files, main_thread, toast};
use crate::error_log;
use crate::settings_layout::Page;

/// All have the same name, so that a new one takes the place of the last.
const NAME: &str = "last";

/// What a click on the last notification does.
#[derive(Default)]
pub enum Opens {
    #[default]
    Nothing,
    File(PathBuf),
    Shortcuts,
}

define_class!(
    /// Hears about clicks.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "SnapLiteNotified"]
    struct Notified;

    unsafe impl NSObjectProtocol for Notified {}

    unsafe impl UNUserNotificationCenterDelegate for Notified {
        /// Also while a window of SnapLite is in front, or macOS would keep it quiet.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(
            &self,
            _: &UNUserNotificationCenter,
            _: &UNNotification,
            how: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            how.call((UNNotificationPresentationOptions::Banner | UNNotificationPresentationOptions::List,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn was_clicked(&self, _: &UNUserNotificationCenter, _: &UNNotificationResponse, done: &DynBlock<dyn Fn()>) {
            event_loop::post(|| match OPENS.take() {
                Opens::Shortcuts => app::open_settings(Page::Shortcuts),
                Opens::File(file) if file.exists() => files::show(&file),
                _ => {}
            });
            done.call(());
        }
    }
);

thread_local! {
    static OPENS: RefCell<Opens> = const { RefCell::new(Opens::Nothing) };
    /// The center does not keep it alive.
    static NOTIFIED: RefCell<Option<Retained<Notified>>> = const { RefCell::new(None) };
    static WAS_USED: Cell<bool> = const { Cell::new(false) };
}

/// `None` when this is not running as an app: asking for the center would end the program then.
fn center() -> Option<Retained<UNUserNotificationCenter>> {
    NSBundle::mainBundle().bundleIdentifier()?;
    Some(UNUserNotificationCenter::currentNotificationCenter())
}

/// Has to be called once, to hear about clicks.
pub fn listen() {
    let Some(center) = center() else { return };
    // SAFETY: that is how an object is made.
    let notified: Retained<Notified> = unsafe { msg_send![Notified::alloc(main_thread()), init] };
    center.setDelegate(Some(ProtocolObject::from_ref(&*notified)));
    NOTIFIED.set(Some(notified));
}

/// What is shown when macOS shows no messages of SnapLite.
#[derive(Clone)]
enum Instead {
    Nothing,
    /// A window, for warnings.
    Dialog(String),
    /// Else a saved file would go without a word, as if nothing had been saved.
    Toast(String, String, PathBuf),
}

/// macOS asks the user with the first one.
pub fn show(title: &str, text: &str, is_warning: bool, opens: Opens) {
    let instead = match &opens {
        _ if is_warning => Instead::Dialog(format!("{title}\n{text}")),
        Opens::File(file) => Instead::Toast(title.to_owned(), text.to_owned(), file.clone()),
        _ => Instead::Nothing,
    };
    let Some(center) = center() else { return show_instead(instead) };
    OPENS.set(opens);
    WAS_USED.set(true);
    let (title, text) = (title.to_owned(), text.to_owned());
    let answer = RcBlock::new(move |is_allowed: Bool, _: *mut NSError| {
        // On a thread of macOS.
        if is_allowed.as_bool() { add(&title, &text) } else { show_instead(instead.clone()) }
    });
    center.requestAuthorizationWithOptions_completionHandler(UNAuthorizationOptions::Alert, &answer);
}

fn show_instead(instead: Instead) {
    match instead {
        Instead::Nothing => {}
        Instead::Dialog(warning) => event_loop::post(move || dialog::message(&warning)),
        Instead::Toast(title, text, file) => event_loop::post(move || toast::show(title, text, file)),
    }
}

fn add(title: &str, text: &str) {
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    content.setBody(&NSString::from_str(text));
    let request = UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(NAME), &content, None);
    let done = RcBlock::new(|error: *mut NSError| {
        // SAFETY: it is null or lives as long as this call.
        if let Some(error) = unsafe { error.as_ref() } {
            error_log::log(&format!("notification: {}", error.localizedDescription()));
        }
    });
    UNUserNotificationCenter::currentNotificationCenter().addNotificationRequest_withCompletionHandler(&request, Some(&done));
}

/// Without the program, a click would only start it again.
pub fn clear() {
    if WAS_USED.get()
        && let Some(center) = center()
    {
        center.removeAllDeliveredNotifications();
    }
}
