//! Every text the user can see, in all supported languages. To add one, add a parameter to [`t`] and `tf!`.

use crate::app::update::Update;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    Vietnamese,
    English,
    Japanese,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Vietnamese, Language::English, Language::Japanese];

    /// Languages are listed under their own names, so that everyone can find theirs.
    pub fn name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Japanese => "日本語",
            Language::Vietnamese => "Tiếng Việt",
        }
    }
}

#[cfg(not(test))]
mod chosen {
    use super::Language;
    use std::sync::atomic::{AtomicU8, Ordering};

    static LANGUAGE: AtomicU8 = AtomicU8::new(Language::Vietnamese as u8);

    pub fn language() -> Language {
        Language::ALL[LANGUAGE.load(Ordering::Relaxed) as usize]
    }

    pub fn set_language(language: Language) {
        LANGUAGE.store(language as u8, Ordering::Relaxed);
    }
}

pub use chosen::{language, set_language};

fn t(en: &'static str, vi: &'static str, ja: &'static str) -> &'static str {
    match language() {
        Language::English => en,
        Language::Japanese => ja,
        Language::Vietnamese => vi,
    }
}

/// Whether the texts are about Windows. The demo video has them too, wherever it is made: `--cfg windows_words` does that.
const WINDOWS: bool = cfg!(any(windows, windows_words));
pub(crate) const MAC: bool = cfg!(target_os = "macos") && !WINDOWS;

/// The same for a text with values in it.
macro_rules! tf {
    ($en:literal, $vi:literal, $ja:literal) => {
        match language() {
            Language::English => format!($en),
            Language::Japanese => format!($ja),
            Language::Vietnamese => format!($vi),
        }
    };
}

// ---- commands, used in the tray menu and in the settings
pub fn capture_region() -> &'static str {
    t("Capture region or window", "Chụp vùng hoặc ứng dụng", "範囲やウィンドウをキャプチャ")
}
pub fn capture_later(seconds: i32) -> String {
    tf!("Capture in {seconds} seconds", "Chụp sau {seconds} giây", "{seconds} 秒後にキャプチャ")
}
pub fn capture_screen() -> &'static str {
    t("Capture full screen", "Chụp toàn màn hình", "全画面をキャプチャ")
}
pub fn capture_screen_no_taskbar() -> &'static str {
    if WINDOWS {
        t("Capture full screen without taskbar", "Chụp toàn màn hình, không TaskBar", "タスク バーを除いて全画面をキャプチャ")
    } else if MAC {
        t(
            "Capture full screen without menu bar and Dock",
            "Chụp toàn màn hình, không menu bar và Dock",
            "メニューバーと Dock を除いて全画面をキャプチャ",
        )
    } else {
        t("Capture full screen without panels", "Chụp toàn màn hình, không thanh tác vụ", "パネルを除いて全画面をキャプチャ")
    }
}
pub fn record_screen() -> &'static str {
    t("Record the screen", "Quay video màn hình", "画面を録画")
}
pub fn stop_recording() -> &'static str {
    t("Stop recording", "Dừng quay", "録画を停止")
}
pub fn pause_recording() -> &'static str {
    t("Pause recording", "Tạm dừng quay", "録画を一時停止")
}
pub fn resume_recording() -> &'static str {
    t("Resume recording", "Quay tiếp", "録画を再開")
}
pub fn open_folder() -> &'static str {
    t("Open image folder", "Mở thư mục ảnh", "画像フォルダーを開く")
}
pub fn open_video_folder() -> &'static str {
    t("Open video folder", "Mở thư mục video", "動画フォルダーを開く")
}
// Only on macOS, where the user has to allow both of these.
pub fn recognize_parts() -> &'static str {
    t("Allow recognizing parts of windows…", "Cho phép nhận diện vùng trong cửa sổ…", "ウィンドウ内の領域の認識を許可…")
}
/// Shown while System Settings opens at the list where it is allowed. Since macOS 27.3 (`by_app`) asking no longer puts SnapLite in
/// that list, and an app in it may control the whole Mac or only the apps that were chosen. The names are those of that page.
pub fn parts_how_to_allow(by_app: bool) -> &'static str {
    if by_app {
        return t(
            "Recognize the parts of windows\nIn System Settings, click SnapLite and turn on “Control Your Entire Mac and All Apps”. Not in the list? Click +, add SnapLite and choose “Override System Protections”.",
            "Nhận diện vùng trong cửa sổ\nTrong System Settings, bấm vào SnapLite rồi bật “Control Your Entire Mac and All Apps”. Chưa có trong danh sách? Bấm +, thêm SnapLite rồi chọn “Override System Protections”.",
            "ウィンドウ内の領域の認識\nシステム設定で SnapLite をクリックし、「このMac全体とすべてのアプリを制御」をオンにしてください。一覧にない場合は + で SnapLite を追加し、「システム保護を上書き」を選んでください。",
        );
    }
    t(
        "Recognize the parts of windows\nTurn on SnapLite on the page that System Settings shows now. If it is not in the list, add it with +.",
        "Nhận diện vùng trong cửa sổ\nHãy bật SnapLite ở trang System Settings vừa mở. Nếu SnapLite chưa có trong danh sách, bấm + để thêm.",
        "ウィンドウ内の領域の認識\nいま開いたシステム設定のページで SnapLite をオンにしてください。一覧にない場合は + で追加してください。",
    )
}
pub fn parts_not_allowed() -> &'static str {
    t("Parts of windows are not recognized yet", "Chưa nhận diện được vùng trong cửa sổ", "ウィンドウ内の領域はまだ認識できません")
}
pub fn screen_not_allowed() -> &'static str {
    t("SnapLite may not see the screen yet", "SnapLite chưa được phép chụp màn hình", "画面の収録がまだ許可されていません")
}
pub fn allow() -> &'static str {
    t("Allow…", "Cho phép…", "許可する…")
}
pub fn settings_menu() -> &'static str {
    t("Settings…", "Cài đặt…", "設定…")
}
pub fn about() -> &'static str {
    t("About", "Giới thiệu", "バージョン情報")
}
pub fn about_text() -> &'static str {
    t("Fast, lightweight screen capture and recording", "Chụp và quay màn hình nhanh, nhẹ", "高速で軽量な画面キャプチャと録画")
}
pub fn privacy() -> &'static str {
    if MAC {
        t(
            "Your pictures and videos stay on this Mac and are never sent anywhere. SnapLite uses the network only when you check for updates or get one here.",
            "Ảnh và video chỉ nằm trên máy Mac của bạn, không gửi đi đâu. SnapLite chỉ dùng mạng khi bạn kiểm tra hoặc tải bản mới ở đây.",
            "画像と動画はこの Mac にのみ保存され、外部に送信されることはありません。ネットワークは、ここで更新を確認または取得するときだけ使います。",
        )
    } else {
        t(
            "Your pictures and videos stay on this computer and are never sent anywhere. SnapLite uses the network only when you check for updates or get one here.",
            "Ảnh và video chỉ nằm trên máy bạn, không gửi đi đâu. SnapLite chỉ dùng mạng khi bạn kiểm tra hoặc tải bản mới ở đây.",
            "画像と動画はこのコンピューターにのみ保存され、外部に送信されることはありません。ネットワークは、ここで更新を確認または取得するときだけ使います。",
        )
    }
}
pub fn website() -> &'static str {
    t("Website", "Trang web", "Web サイト")
}
/// What the button for updates does now.
pub fn update_button(update: &Update) -> String {
    match update {
        Update::Unknown | Update::Newest | Update::Handed(_) => t("Check for updates", "Kiểm tra bản mới", "更新を確認").to_owned(),
        Update::Offline => t("Try again", "Thử lại", "もう一度試す").to_owned(),
        Update::Checking => t("Checking…", "Đang kiểm tra…", "確認中…").to_owned(),
        Update::Loading(_) => t("Downloading…", "Đang tải…", "ダウンロード中…").to_owned(),
        Update::Found(version) | Update::Busy(version) => {
            tf!("Update to {version}", "Cập nhật lên {version}", "{version} に更新")
        }
        Update::ByHand(_) | Update::Damaged => t("Open the download page", "Mở trang tải về", "ダウンロードページを開く").to_owned(),
    }
}
/// What there is to say about it, in one line.
pub fn update_state(update: &Update) -> String {
    match update {
        Update::Unknown | Update::Checking => String::new(),
        Update::Newest => t("You have the latest version.", "Bạn đang dùng bản mới nhất.", "最新バージョンをお使いです。").to_owned(),
        Update::Found(version) => tf!(
            "SnapLite {version} is out. SnapLite will close and open again; your settings stay.",
            "Đã có SnapLite {version}. Ứng dụng sẽ đóng rồi mở lại, cài đặt được giữ nguyên.",
            "SnapLite {version} が公開されました。一度終了して開き直します。設定は残ります。"
        ),
        Update::Busy(_) => t(
            "Finish the recording or the capture first, then click again.",
            "Hãy quay hoặc chụp xong đã, rồi bấm lại.",
            "録画またはキャプチャを終えてから、もう一度クリックしてください。",
        )
        .to_owned(),
        Update::Loading(version) => {
            tf!(
                "Getting SnapLite {version} from GitHub.",
                "Đang tải SnapLite {version} từ GitHub.",
                "GitHub から SnapLite {version} を取得しています。"
            )
        }
        Update::Handed(version) => tf!(
            "Install the {version} package in your Downloads folder, then open SnapLite again.",
            "Cài gói {version} trong thư mục Tải về, rồi mở lại SnapLite.",
            "ダウンロード フォルダーの {version} をインストールし、SnapLite を開き直してください。"
        ),
        Update::Offline => t(
            "GitHub cannot be reached. Check the connection to the internet.",
            "Không kết nối được tới GitHub. Hãy kiểm tra mạng.",
            "GitHub に接続できません。インターネット接続を確認してください。",
        )
        .to_owned(),
        Update::ByHand(version) => tf!(
            "SnapLite {version} is out, but this copy cannot replace itself.",
            "Đã có SnapLite {version}, nhưng bản này không tự thay được.",
            "SnapLite {version} が公開されましたが、自動では置き換えられません。"
        ),
        Update::Damaged => t(
            "The file could not be verified, so nothing was changed.",
            "Tệp tải về không qua được kiểm tra, nên chưa thay đổi gì.",
            "ファイルを検証できなかったため、何も変更していません。",
        )
        .to_owned(),
    }
}
pub fn exit() -> &'static str {
    t("Exit", "Thoát", "終了")
}

// ---- overlay
/// What stands between two things that a hint says.
pub const BETWEEN_HINTS: &str = "  ·  ";
pub fn start_hint() -> &'static str {
    t(
        "Click the lit area or drag  ·  Wheel: resize  ·  A: whole window",
        "Bấm vùng sáng hoặc kéo để chọn  ·  Lăn chuột: đổi cỡ  ·  A: cả ứng dụng",
        "クリックまたはドラッグで選択  ·  ホイール: 大きさ  ·  A: ウィンドウ全体",
    )
}
pub fn record_hint() -> &'static str {
    t(
        "Click the lit area or drag to record  ·  Wheel: resize  ·  A: whole window",
        "Bấm vùng sáng hoặc kéo để quay  ·  Lăn chuột: đổi cỡ  ·  A: cả ứng dụng",
        "クリックまたはドラッグで録画  ·  ホイール: 大きさ  ·  A: ウィンドウ全体",
    )
}
// where the desktop tells nobody about its windows, only dragging does something
pub fn drag_hint() -> &'static str {
    t("Drag to choose an area", "Kéo để chọn vùng", "ドラッグで範囲を選択")
}
pub fn drag_record_hint() -> &'static str {
    t("Drag over what to record", "Kéo để chọn vùng cần quay", "ドラッグで録画する範囲を選択")
}
pub fn screen_hint() -> &'static str {
    t(
        "Click to capture this screen  ·  Esc: cancel",
        "Bấm để chụp màn hình này  ·  Esc: hủy",
        "クリックでこの画面をキャプチャ  ·  Esc: キャンセル",
    )
}
// the bar at the area to record: what is said about the icon under the mouse
pub fn record_tip() -> &'static str {
    t("Start recording (Enter)", "Bắt đầu quay (Enter)", "録画を開始 (Enter)")
}
pub fn system_sound_tip() -> &'static str {
    t("Record the sound of the computer", "Ghi âm thanh của máy tính", "パソコンの音を録音する")
}
pub fn microphone_tip() -> &'static str {
    t("Record the microphone", "Ghi âm từ micro", "マイクの音を録音する")
}
pub fn pointer_tip() -> &'static str {
    t("Show the mouse pointer in the video", "Hiện con trỏ chuột trong video", "動画にマウス ポインターを表示する")
}
pub fn click_mark_tip() -> &'static str {
    t("Show a ring at every mouse click", "Hiện vòng tròn ở mỗi chỗ click chuột", "クリックした場所に円を表示する")
}
pub fn click_sound_tip() -> &'static str {
    t("Hear every mouse click in the video", "Thêm tiếng click chuột vào video", "動画にクリック音を入れる")
}
pub fn switched_on() -> &'static str {
    t("on", "đang bật", "オン")
}
pub fn switched_off() -> &'static str {
    t("off", "đang tắt", "オフ")
}
pub fn no_countdown() -> &'static str {
    t("Start at once, without a countdown", "Quay ngay, không đếm ngược", "カウントダウンなしですぐに録画")
}
pub fn countdown_seconds(seconds: i32) -> String {
    tf!(
        "Count down {seconds} seconds before recording",
        "Đếm ngược {seconds} giây trước khi quay",
        "{seconds} 秒カウントダウンしてから録画"
    )
}
pub fn frames_per_second(frames: i32) -> String {
    tf!("{frames} frames per second", "{frames} khung hình mỗi giây", "1 秒あたり {frames} フレーム")
}
pub fn format_mp4() -> &'static str {
    t("MP4 video, click for an animated GIF", "Video MP4, bấm để đổi sang ảnh động GIF", "MP4 動画。クリックで GIF に切り替え")
}
pub fn format_gif() -> &'static str {
    t(
        "Animated GIF without sound, click for an MP4 video",
        "Ảnh động GIF không có tiếng, bấm để đổi sang video MP4",
        "音のない GIF 画像。クリックで MP4 に切り替え",
    )
}
pub fn no_sound_in_gif() -> &'static str {
    t("A GIF has no sound", "Ảnh GIF không có tiếng", "GIF には音が入りません")
}
pub fn full_screen() -> &'static str {
    t("Full screen", "Toàn màn hình", "全画面")
}
pub fn no_taskbar() -> &'static str {
    if WINDOWS {
        t("Without taskbar", "Không TaskBar", "タスク バーなし")
    } else if MAC {
        t("Without Dock", "Không Dock", "Dock なし")
    } else {
        t("Without panels", "Không thanh tác vụ", "パネルなし")
    }
}
pub fn last_area() -> &'static str {
    t("Last area", "Vùng trước", "前回の範囲")
}
pub fn copy_color_hint() -> &'static str {
    t("C: copy the color", "C: copy mã màu", "C: 色をコピー")
}
pub fn color_copied() -> &'static str {
    t("Copied", "Đã copy", "コピーしました")
}
pub fn line_width(width: i32) -> String {
    tf!("width {width}", "nét {width}", "太さ {width}")
}
pub fn pen() -> &'static str {
    t("Pen (P)", "Bút vẽ (P)", "ペン (P)")
}
pub fn line() -> &'static str {
    t("Line (L)", "Đường thẳng (L)", "直線 (L)")
}
pub fn arrow() -> &'static str {
    t("Arrow (A)", "Mũi tên (A)", "矢印 (A)")
}
pub fn rectangle() -> &'static str {
    t("Rectangle (R)", "Khung chữ nhật (R)", "四角形 (R)")
}
pub fn ellipse() -> &'static str {
    t("Ellipse (E)", "Khung tròn (E)", "円 (E)")
}
pub fn marker() -> &'static str {
    t("Highlighter (H)", "Tô sáng (H)", "蛍光ペン (H)")
}
pub fn text_tool() -> &'static str {
    t("Text (T)", "Chữ (T)", "テキスト (T)")
}
pub fn step() -> &'static str {
    t("Numbers 1, 2, 3 (N)", "Đánh số 1, 2, 3 (N)", "番号 1、2、3 (N)")
}
pub fn pixelate() -> &'static str {
    t("Pixelate (B)", "Làm mờ (B)", "モザイク (B)")
}
pub fn tick() -> &'static str {
    t("Check mark (V)", "Dấu đúng (V)", "チェック印 (V)")
}
pub fn cross() -> &'static str {
    t("Cross (X)", "Dấu sai (X)", "バツ印 (X)")
}
pub fn more_tools() -> &'static str {
    t("More tools", "Công cụ khác", "その他のツール")
}
pub fn color_and_width() -> &'static str {
    t("Color and line width", "Màu và độ dày nét", "色と線の太さ")
}
pub fn undo() -> &'static str {
    if MAC {
        t("Undo (⌘Z)", "Hoàn tác (⌘Z)", "元に戻す (⌘Z)")
    } else {
        t("Undo (Ctrl+Z)", "Hoàn tác (Ctrl+Z)", "元に戻す (Ctrl+Z)")
    }
}
pub fn delete_mark() -> &'static str {
    if MAC { t("Delete (⌫)", "Xóa (⌫)", "削除 (⌫)") } else { t("Delete (Del)", "Xóa (Del)", "削除 (Del)") }
}
pub fn redo() -> &'static str {
    if MAC {
        t("Redo (⇧⌘Z)", "Làm lại (⇧⌘Z)", "やり直し (⇧⌘Z)")
    } else {
        t("Redo (Ctrl+Y)", "Làm lại (Ctrl+Y)", "やり直し (Ctrl+Y)")
    }
}
pub fn pin() -> &'static str {
    if MAC {
        t("Pin to the screen (⌘P)", "Ghim lên màn hình (⌘P)", "画面にピン留め (⌘P)")
    } else {
        t("Pin to the screen (Ctrl+P)", "Ghim lên màn hình (Ctrl+P)", "画面にピン留め (Ctrl+P)")
    }
}
pub fn copy() -> &'static str {
    if MAC { t("Copy (⌘C)", "Copy (⌘C)", "コピー (⌘C)") } else { t("Copy (Ctrl+C)", "Copy (Ctrl+C)", "コピー (Ctrl+C)") }
}
pub fn copy_short() -> &'static str {
    t("Copy", "Copy", "コピー")
}
pub fn scroll_capture() -> &'static str {
    t(
        "Long screenshot: scroll and it grows (S)",
        "Chụp ảnh dài: cuộn đến đâu chụp đến đó (S)",
        "ロングスクリーンショット: スクロールした分だけ伸びます (S)",
    )
}
pub fn scroll_now() -> &'static str {
    t("Scroll slowly to capture more", "Cuộn từ từ để chụp tiếp", "ゆっくりスクロールしてください")
}
pub fn scrolled_too_far() -> &'static str {
    t("Too fast: scroll back a little", "Cuộn nhanh quá, cuộn ngược lại một chút", "速すぎます。少し戻してください")
}
pub fn scrolled_so_far(rows: i32) -> String {
    tf!("Captured: {rows} px", "Đã chụp: {rows} px", "キャプチャ済み: {rows} px")
}
pub fn scrolled_to_the_limit(rows: i32) -> String {
    tf!("As long as possible: {rows} px", "Đã dài tối đa: {rows} px", "最大の長さです: {rows} px")
}
pub fn save() -> &'static str {
    if MAC { t("Save (⌘S)", "Lưu (⌘S)", "保存 (⌘S)") } else { t("Save (Ctrl+S)", "Lưu (Ctrl+S)", "保存 (Ctrl+S)") }
}
pub fn save_short() -> &'static str {
    t("Save", "Lưu", "保存")
}
pub fn close() -> &'static str {
    t("Close (Esc)", "Đóng (Esc)", "閉じる (Esc)")
}

// ---- a picture pinned to the screen
pub fn pin_full_size() -> &'static str {
    t("Actual size", "Cỡ gốc", "実際のサイズ")
}
pub fn pin_opaque() -> &'static str {
    t("Solid", "Không trong suốt", "不透明")
}
pub fn pin_see_through() -> &'static str {
    t("See-through", "Trong suốt một nửa", "半透明")
}
pub fn pin_close() -> &'static str {
    t("Close", "Đóng", "閉じる")
}
pub fn pin_close_all() -> &'static str {
    t("Close all pinned pictures", "Đóng mọi ảnh đã ghim", "ピン留めした画像をすべて閉じる")
}

// ---- settings window
pub fn settings_title() -> &'static str {
    t("SnapLite settings", "Cài đặt SnapLite", "SnapLite の設定")
}
pub fn shortcuts() -> &'static str {
    t("Shortcuts", "Phím tắt", "ショートカット キー")
}
pub fn shortcut_hint() -> &'static str {
    t(
        "Click a box, then press the new shortcut. Backspace clears it.",
        "Bấm vào ô rồi nhấn tổ hợp phím mới. Backspace để bỏ trống.",
        "欄をクリックして新しいキーを押します。Backspace で解除。",
    )
}
pub fn pause_or_resume() -> &'static str {
    t("Pause / resume recording", "Tạm dừng / quay tiếp", "録画の一時停止 / 再開")
}
pub fn saving_images() -> &'static str {
    t("Images", "Chụp ảnh", "画像")
}
pub fn folder() -> &'static str {
    t("Folder", "Thư mục", "フォルダー")
}
pub fn browse() -> &'static str {
    t("Browse…", "Chọn…", "参照…")
}
pub fn format() -> &'static str {
    t("Format", "Định dạng", "形式")
}
pub fn jpeg_quality() -> &'static str {
    t("JPG quality", "Chất lượng JPG", "JPG の画質")
}
pub fn when_saving() -> &'static str {
    t("Saving", "Lưu ảnh", "保存")
}
pub fn ask_where_to_save() -> &'static str {
    t("Ask where to save each image", "Hỏi nơi lưu khi bấm Lưu", "保存するときに場所を確認する")
}
pub fn notify_after_save() -> &'static str {
    t("Notify me after saving", "Thông báo sau khi lưu ảnh", "保存後に通知する")
}
pub fn add_date_and_time() -> &'static str {
    t("Add date and time", "Thêm ngày giờ", "日時を入れる")
}
pub fn top_left() -> &'static str {
    t("Top left", "Trên, bên trái", "左上")
}
pub fn top_middle() -> &'static str {
    t("Top middle", "Trên, ở giữa", "中央上")
}
pub fn top_right() -> &'static str {
    t("Top right", "Trên, bên phải", "右上")
}
pub fn bottom_left() -> &'static str {
    t("Bottom left", "Dưới, bên trái", "左下")
}
pub fn bottom_middle() -> &'static str {
    t("Bottom middle", "Dưới, ở giữa", "中央下")
}
pub fn bottom_right() -> &'static str {
    t("Bottom right", "Dưới, bên phải", "右下")
}
pub fn when_capturing() -> &'static str {
    t("While capturing", "Khi chụp", "撮影時")
}
pub fn general() -> &'static str {
    t("General", "Chung", "全般")
}
pub fn language_label() -> &'static str {
    t("Language", "Ngôn ngữ", "言語")
}
pub fn theme() -> &'static str {
    t("Appearance", "Giao diện", "外観")
}
pub fn theme_system() -> &'static str {
    if WINDOWS {
        t("As Windows", "Theo Windows", "Windows と同じ")
    } else if MAC {
        t("As macOS", "Theo macOS", "macOS と同じ")
    } else {
        t("As the system", "Theo hệ thống", "システムと同じ")
    }
}
pub fn theme_light() -> &'static str {
    t("Light", "Sáng", "ライト")
}
pub fn theme_dark() -> &'static str {
    t("Dark", "Tối", "ダーク")
}
pub fn capture_cursor() -> &'static str {
    t("Include the mouse pointer", "Chụp cả con trỏ chuột", "マウス ポインターも含める")
}
pub fn include_taskbar() -> &'static str {
    if WINDOWS {
        t(
            "Include the taskbar when capturing the full screen",
            "Chụp toàn màn hình gồm cả TaskBar",
            "全画面のキャプチャにタスク バーを含める",
        )
    } else if MAC {
        t(
            "Include menu bar and Dock when capturing the full screen",
            "Chụp toàn màn hình gồm cả menu bar và Dock",
            "全画面のキャプチャにメニューバーと Dock を含める",
        )
    } else {
        t("Include panels when capturing the full screen", "Chụp toàn màn hình gồm cả thanh tác vụ", "全画面のキャプチャにパネルを含める")
    }
}
pub fn capture_sound() -> &'static str {
    t("Play a sound when a picture is taken", "Phát âm thanh khi chụp ảnh", "撮影時に音を鳴らす")
}
pub fn show_magnifier() -> &'static str {
    t("Magnify the pixels under the mouse", "Phóng to điểm ảnh dưới con trỏ khi chọn vùng", "選択中にマウスの位置を拡大表示する")
}
pub fn start_with_windows() -> &'static str {
    if WINDOWS {
        t("Start with Windows", "Mở cùng Windows", "Windows の起動時に開始する")
    } else {
        t("Start when I log in", "Mở khi đăng nhập", "ログイン時に開始する")
    }
}
pub fn shortcut_on_desktop() -> &'static str {
    t("Shortcut on the desktop", "Lối tắt trên màn hình desktop", "デスクトップにショートカットを置く")
}
pub fn watermark() -> &'static str {
    t("Watermark", "Watermark (chữ chìm)", "ウォーターマーク")
}
pub fn use_watermark() -> &'static str {
    t("Put it on pictures and videos", "Thêm vào ảnh và video", "画像と動画に入れる")
}
pub fn watermark_text() -> &'static str {
    t("Text", "Nội dung", "文字")
}
pub fn watermark_needs_text(most: usize) -> String {
    tf!(
        "The watermark needs a text of up to {most} characters.",
        "Watermark cần có nội dung, dài tối đa {most} ký tự.",
        "ウォーターマークの文字を {most} 文字以内で入力してください。"
    )
}
pub fn recording() -> &'static str {
    t("Screen recording", "Quay video", "画面の録画")
}
pub fn video_file() -> &'static str {
    t("Video file", "Tệp video", "動画ファイル")
}
pub fn sound_and_mouse() -> &'static str {
    t("Sound and mouse", "Âm thanh và chuột", "音とマウス")
}
pub fn frame_rate() -> &'static str {
    t("Frame rate", "Khung hình", "フレーム レート")
}
pub fn countdown() -> &'static str {
    t("Countdown", "Đếm ngược", "カウントダウン")
}
pub fn off() -> &'static str {
    t("Off", "Không", "なし")
}
pub fn seconds(seconds: i32) -> String {
    tf!("{seconds} s", "{seconds} giây", "{seconds} 秒")
}
pub fn show_video_in_folder() -> &'static str {
    t("Show the video in its folder when done", "Quay xong thì mở thư mục chứa video", "録画後に保存先のフォルダーを開く")
}
pub fn cancel() -> &'static str {
    t("Cancel", "Hủy", "キャンセル")
}

pub fn shortcuts_must_differ() -> &'static str {
    t("Each shortcut must be different.", "Các phím tắt phải khác nhau.", "ショートカット キーはそれぞれ別のものにしてください。")
}
pub fn folder_must_be_full_path() -> &'static str {
    if WINDOWS {
        t(
            "The folder must be a full path, for example D:\\Images.",
            "Thư mục lưu phải là đường dẫn đầy đủ, ví dụ D:\\Images.",
            "フォルダーは完全なパスで指定してください (例: D:\\Images)。",
        )
    } else if MAC {
        t(
            "The folder must be a full path, for example /Users/me/Pictures.",
            "Thư mục lưu phải là đường dẫn đầy đủ, ví dụ /Users/toi/Pictures.",
            "フォルダーは完全なパスで指定してください (例: /Users/me/Pictures)。",
        )
    } else {
        t(
            "The folder must be a full path, for example /home/me/Pictures.",
            "Thư mục lưu phải là đường dẫn đầy đủ, ví dụ /home/toi/Pictures.",
            "フォルダーは完全なパスで指定してください (例: /home/me/Pictures)。",
        )
    }
}
pub fn folder_unusable(reason: &str) -> String {
    tf!("This folder cannot be used:\n{reason}", "Không dùng được thư mục này:\n{reason}", "このフォルダーは使用できません:\n{reason}")
}
pub fn quality_out_of_range() -> &'static str {
    t("JPG quality must be between 10 and 100.", "Chất lượng JPG phải từ 10 đến 100.", "JPG の画質は 10 から 100 の間で指定してください。")
}

// ---- start window, shown when the exe is opened
pub fn start_title() -> &'static str {
    t("SnapLite is running", "SnapLite đang chạy", "SnapLite は起動しています")
}
pub fn start_keeps_running() -> &'static str {
    t(
        "You can close this window: SnapLite keeps running.",
        "Đóng cửa sổ này, SnapLite vẫn chạy.",
        "このウィンドウを閉じても SnapLite は動き続けます。",
    )
}
pub fn no_shortcut() -> &'static str {
    t("not set", "chưa đặt", "未設定")
}
/// The keys come last: with several of them the end is cut off.
pub fn taken_by_other(shortcuts: &str) -> String {
    tf!("Another app uses {shortcuts}", "Ứng dụng khác đang giữ {shortcuts}", "他のアプリが使用中: {shortcuts}")
}
pub fn change_shortcut() -> &'static str {
    t("Change…", "Đổi phím…", "変更…")
}
/// Where the desktop has a list of shortcuts, and SnapLite is not in it.
pub fn keys_not_listed() -> &'static str {
    t("GNOME does not know these keys yet", "GNOME chưa nhận các phím này", "GNOME にまだ登録されていません")
}
pub fn list_keys() -> &'static str {
    t("Add keys", "Thêm phím", "登録する")
}
pub fn use_listed_keys() -> &'static str {
    t("Use these keys in GNOME, instead of its own", "Dùng các phím này trong GNOME, thay phím có sẵn", "GNOME の既定のキーの代わりに使う")
}
pub fn keys_refused(command: &str) -> String {
    tf!(
        "Give “{command}” a key in the system settings",
        "Hãy gán phím cho lệnh “{command}” trong cài đặt hệ thống",
        "システム設定で「{command}」にキーを割り当てます"
    )
}
pub fn no_icon() -> &'static str {
    t("This desktop has no place for its icon", "Desktop này không có chỗ cho biểu tượng", "このデスクトップにはアイコンの場所がありません")
}
pub fn no_icon_hint() -> &'static str {
    t("Open SnapLite again to see this window.", "Mở lại SnapLite để hiện lại cửa sổ này.", "SnapLite をもう一度開くとこの画面が出ます。")
}
pub fn where_icon() -> &'static str {
    if WINDOWS {
        t("Its icon is next to the clock", "Biểu tượng nằm cạnh đồng hồ", "アイコンは時計の横にあります")
    } else if MAC {
        t(
            "Its icon is in the menu bar, at the top right",
            "Biểu tượng nằm trên menu bar, góc trên bên phải",
            "アイコンは右上のメニューバーにあります",
        )
    } else {
        t(
            "Its icon is in the panel, next to the clock",
            "Biểu tượng nằm trên thanh hệ thống, cạnh đồng hồ",
            "アイコンはパネルの時計の近くにあります",
        )
    }
}
pub fn where_icon_hint() -> &'static str {
    if WINDOWS {
        t(
            "Not there? Click the ^ arrow near the clock.",
            "Không thấy thì bấm dấu ^ gần đồng hồ.",
            "見つからないときは、時計の近くの ^ をクリックします。",
        )
    } else {
        t(
            "Not there? Open SnapLite again to see this window.",
            "Không thấy thì mở lại SnapLite, cửa sổ này sẽ hiện ra.",
            "見つからないときは、SnapLite をもう一度開くとこの画面が出ます。",
        )
    }
}
pub fn nothing_installed() -> &'static str {
    if WINDOWS {
        t(
            "Nothing to install: opening the file is enough",
            "Không phải cài vào máy, mở tệp là chạy",
            "インストール不要。ファイルを開くだけです",
        )
    } else if MAC {
        t(
            "Best kept in the Applications folder",
            "Nên để SnapLite trong thư mục Applications",
            "「アプリケーション」フォルダーに置いてください",
        )
    } else {
        t("SnapLite is a single file", "SnapLite chỉ gồm một tệp", "SnapLite は 1 つのファイルだけです")
    }
}
pub fn this_file(path: &str) -> String {
    if MAC {
        tf!("Now in: {path}", "Đang nằm ở: {path}", "現在の場所: {path}")
    } else {
        tf!("This file: {path}", "Tệp đang dùng: {path}", "使用中のファイル: {path}")
    }
}
pub fn show_file() -> &'static str {
    if MAC { t("Show", "Xem", "表示") } else { t("Show file", "Mở thư mục", "場所を開く") }
}
pub fn show_this_window() -> &'static str {
    t(
        "Show this window when I start SnapLite myself",
        "Hiện cửa sổ này khi tôi tự khởi động SnapLite",
        "手動で起動したときにこのウィンドウを表示する",
    )
}
/// Not "Cài đặt…" as in the menu: that also means to install, which this window says is not needed.
pub fn customize() -> &'static str {
    t("Settings…", "Tùy chỉnh…", "設定…")
}
pub fn try_capture() -> &'static str {
    t("Try a capture", "Chụp thử", "撮ってみる")
}

// ---- the exe was opened while SnapLite runs
pub fn replace_older(version: &str) -> String {
    tf!(
        "You opened SnapLite {version}, but an older version is still running.\n\nClose the old one and use {version}?",
        "Bạn vừa mở SnapLite {version}, nhưng một bản cũ hơn vẫn đang chạy.\n\nTắt bản cũ và dùng bản {version}?",
        "SnapLite {version} を開きましたが、古いバージョンがまだ動いています。\n\n古いほうを終了して {version} を使いますか?"
    )
}
pub fn replace_stops_recording() -> &'static str {
    t(
        "It is recording: the video will be stopped and saved.",
        "Bản cũ đang quay video: video sẽ được dừng và lưu lại.",
        "録画中です。録画は停止され、動画は保存されます。",
    )
}
pub fn older_still_runs() -> &'static str {
    if WINDOWS {
        t(
            "The old version could not be closed. Right-click its icon next to the clock (perhaps behind the ^ arrow), choose Exit, then open this file again.",
            "Không tắt được bản cũ. Bấm chuột phải vào biểu tượng SnapLite cạnh đồng hồ (có thể nằm sau dấu ^), chọn Thoát, rồi mở lại tệp này.",
            "古いバージョンを終了できませんでした。時計の横 (^ の中にあることもあります) のアイコンを右クリックして [終了] を選び、このファイルをもう一度開いてください。",
        )
    } else {
        t(
            "The old version could not be closed. Choose Exit in the menu of its icon, then open this one again.",
            "Không tắt được bản cũ. Hãy chọn Thoát trong menu của biểu tượng SnapLite, rồi mở lại bản này.",
            "古いバージョンを終了できませんでした。アイコンのメニューで [終了] を選び、もう一度開いてください。",
        )
    }
}
pub fn running_out_of_reach() -> &'static str {
    if WINDOWS {
        t(
            "SnapLite is already running, but its window could not be opened. Its icon is next to the clock, perhaps behind the ^ arrow.",
            "SnapLite đang chạy nhưng không mở được cửa sổ. Biểu tượng nằm cạnh đồng hồ, có thể sau dấu ^.",
            "SnapLite はすでに起動していますが、ウィンドウを開けませんでした。アイコンは時計の横か、^ の中にあります。",
        )
    } else {
        t(
            "SnapLite is already running, but its window could not be opened.",
            "SnapLite đang chạy nhưng không mở được cửa sổ.",
            "SnapLite はすでに起動していますが、ウィンドウを開けませんでした。",
        )
    }
}
pub fn still_closing() -> &'static str {
    t(
        "Another SnapLite is still closing. Please open this file again in a moment.",
        "Một bản SnapLite khác đang tắt dở. Bạn chờ giây lát rồi mở lại tệp này.",
        "別の SnapLite が終了処理中です。少し待ってから、このファイルをもう一度開いてください。",
    )
}

// ---- dialogs
pub fn yes() -> &'static str {
    t("Yes", "Có", "はい")
}
pub fn no() -> &'static str {
    t("No", "Không", "いいえ")
}
pub fn close_dialog() -> &'static str {
    t("Close", "Đóng", "閉じる")
}
pub fn save_title() -> &'static str {
    t("Save the image", "Lưu ảnh", "画像を保存")
}
pub fn png_files() -> &'static str {
    t("PNG image", "Ảnh PNG", "PNG 画像")
}
pub fn jpg_files() -> &'static str {
    t("JPG image", "Ảnh JPG", "JPG 画像")
}

// ---- tray icon and notifications
pub fn tray_tip(shortcut: &str) -> String {
    if shortcut.is_empty() {
        t("click to capture", "bấm để chụp", "クリックしてキャプチャ").to_owned()
    } else {
        tf!("press {shortcut} to capture", "bấm {shortcut} để chụp", "{shortcut} でキャプチャ")
    }
}
pub fn ready_title() -> &'static str {
    t("SnapLite is ready", "SnapLite đã sẵn sàng", "SnapLite の準備ができました")
}
pub fn ready_text(shortcut: &str) -> String {
    if shortcut.is_empty() && MAC {
        t(
            "Click its icon in the menu bar to capture.",
            "Bấm vào biểu tượng trên menu bar để chụp.",
            "メニューバーのアイコンからキャプチャできます。",
        )
        .to_owned()
    } else if shortcut.is_empty() {
        t(
            "Click its icon next to the clock (perhaps behind the ^ arrow) to capture.",
            "Bấm vào biểu tượng cạnh đồng hồ (có thể sau dấu ^) để chụp.",
            "時計の横 (または ^ の中) のアイコンをクリックするとキャプチャできます。",
        )
        .to_owned()
    } else if !WINDOWS {
        tf!(
            "Press {shortcut} to capture. Open SnapLite again to see its window.",
            "Bấm {shortcut} để chụp. Mở lại SnapLite để hiện cửa sổ của nó.",
            "{shortcut} でキャプチャできます。もう一度開くとウィンドウが表示されます。"
        )
    } else {
        tf!(
            "Press {shortcut} to capture. The icon is next to the clock, perhaps behind the ^ arrow.",
            "Bấm {shortcut} để chụp. Biểu tượng nằm cạnh đồng hồ, có thể sau dấu ^.",
            "{shortcut} でキャプチャできます。アイコンは時計の横か、^ の中にあります。"
        )
    }
}
pub fn tray_tip_paused() -> &'static str {
    t("recording paused, click to stop", "đang tạm dừng quay, bấm để dừng hẳn", "録画を一時停止中、クリックで停止")
}
pub fn tray_tip_recording() -> &'static str {
    t("recording, click to stop", "đang quay, bấm để dừng", "録画中、クリックで停止")
}
pub fn saved_title() -> &'static str {
    t("Image saved", "Đã lưu ảnh", "画像を保存しました")
}
pub fn saved_and_copied_title() -> &'static str {
    t("Image saved and copied", "Đã lưu và copy ảnh", "画像を保存してコピーしました")
}
pub fn video_saved_title() -> &'static str {
    t("Video saved", "Đã lưu video", "動画を保存しました")
}
pub fn display_changed_title() -> &'static str {
    t("Recording stopped: the screen changed", "Đã dừng quay vì màn hình thay đổi", "画面が変わったため録画を停止しました")
}
pub fn disk_full_title() -> &'static str {
    t("Recording stopped: the disk is almost full", "Đã dừng quay vì ổ đĩa sắp đầy", "ディスクの空きが少ないため録画を停止しました")
}
pub fn encoder_busy_title() -> &'static str {
    t(
        "Recording stopped: another app is recording too",
        "Đã dừng quay vì ứng dụng khác cũng đang quay",
        "ほかのアプリも録画中のため録画を停止しました",
    )
}
pub fn encoder_busy_text() -> &'static str {
    t(
        "The other app has the video encoder of this computer for itself. Stop it there, then record again.",
        "Ứng dụng kia đang chiếm bộ mã hóa video của máy. Hãy dừng quay ở đó rồi quay lại.",
        "そのアプリが動画エンコーダーを占有しています。そちらを停止してから、もう一度録画してください。",
    )
}
pub fn recording_failed_title() -> &'static str {
    t("The recording failed", "Không quay được video", "録画できませんでした")
}
pub fn recording_failed_text() -> &'static str {
    t(
        "Details are in error.log in the settings folder.",
        "Chi tiết nằm trong error.log ở thư mục cài đặt.",
        "詳細は設定フォルダーの error.log にあります。",
    )
}
pub fn recorder_lost(path: &str) -> String {
    tf!(
        "The recorder closed unexpectedly. What was recorded so far is in:\n{path}",
        "Trình quay bị tắt đột ngột. Phần đã quay được lưu ở:\n{path}",
        "録画が予期せず終了しました。録画できた部分は次の場所にあります:\n{path}"
    )
}
pub fn recording_cut_short(path: &str) -> String {
    tf!(
        "An error stopped the recording; details are in error.log. What was recorded so far is in:\n{path}",
        "Có lỗi nên đã dừng quay, chi tiết trong error.log. Phần đã quay được lưu ở:\n{path}",
        "エラーのため録画を停止しました。詳細は error.log にあります。録画できた部分は次の場所にあります:\n{path}"
    )
}
pub fn no_media_foundation_title() -> &'static str {
    if WINDOWS {
        t("Recording needs the Media Feature Pack", "Cần Media Feature Pack để quay video", "録画には Media Feature Pack が必要です")
    } else {
        t("Recording needs GStreamer", "Cần GStreamer để quay video", "録画には GStreamer が必要です")
    }
}
pub fn no_media_foundation_text() -> &'static str {
    if WINDOWS {
        t(
            "This edition of Windows comes without Media Foundation. Add Media Feature Pack under Settings > Apps > Optional features, then restart the computer.",
            "Phiên bản Windows này không có Media Foundation. Hãy thêm Media Feature Pack trong Cài đặt > Ứng dụng > Tính năng tùy chọn, rồi khởi động lại máy.",
            "この Windows には Media Foundation が含まれていません。[設定] > [アプリ] > [オプション機能] で Media Feature Pack を追加し、PC を再起動してください。",
        )
    } else {
        t(
            "Install GStreamer with its base and good plugins, then try again.",
            "Hãy cài GStreamer cùng bộ plugin base và good, rồi thử lại.",
            "GStreamer と base・good プラグインをインストールしてから、もう一度お試しください。",
        )
    }
}
pub fn recorder_failed(code: i32) -> String {
    tf!(
        "The recorder could not be started (code {code}).",
        "Không mở được trình quay (mã {code}).",
        "録画を開始できませんでした (コード {code})。"
    )
}

pub fn video_folder_unusable(folder: &str) -> String {
    tf!(
        "The video folder cannot be used; choose another one in the settings:\n{folder}",
        "Không dùng được thư mục lưu video, hãy chọn thư mục khác trong Cài đặt:\n{folder}",
        "動画フォルダーを使用できません。設定で別のフォルダーを選んでください:\n{folder}"
    )
}

// ---- recording bar and sound problems
pub fn move_bar() -> &'static str {
    t("Hold and drag to move this bar", "Giữ chuột và kéo để dời thanh này", "ドラッグしてこのバーを移動")
}
pub fn stop_and_save() -> &'static str {
    t("Stop and save the video", "Dừng và lưu video", "停止して動画を保存")
}
pub fn cancel_recording() -> &'static str {
    t("Cancel the recording", "Hủy, không quay nữa", "録画をキャンセル")
}
pub fn discard_video() -> &'static str {
    t("Discard the video", "Bỏ video", "動画を破棄")
}
pub fn discard_question() -> &'static str {
    t("Discard this video?", "Bỏ video này?", "この動画を破棄しますか?")
}
pub fn discard_detail(length: &str) -> String {
    tf!(
        "What was recorded so far ({length}) will be deleted for good.\nThe recording is paused while you decide.",
        "Phần đã quay ({length}) sẽ bị xóa hẳn, không lấy lại được.\nVideo đang tạm dừng trong lúc bạn chọn.",
        "ここまでの録画 ({length}) は完全に削除されます。\n選択するまで録画は一時停止しています。"
    )
}
pub fn keep_video() -> &'static str {
    t("Keep it", "Giữ lại", "残す")
}
pub fn pause() -> &'static str {
    t("Pause", "Tạm dừng", "一時停止")
}
pub fn resume() -> &'static str {
    t("Resume", "Quay tiếp", "再開")
}
pub fn saving_video() -> &'static str {
    t("Saving…", "Đang lưu…", "保存中…")
}
/// Where the bar would be in the video itself.
pub fn bar_hides(stop_key: &str) -> String {
    if stop_key.is_empty() {
        t(
            "This bar hides while recording. Stop with the SnapLite icon",
            "Thanh này ẩn trong lúc quay. Dừng bằng biểu tượng SnapLite",
            "このバーは録画中は隠れます。停止は SnapLite のアイコンから",
        )
        .into()
    } else {
        tf!(
            "This bar hides while recording. Stop with {stop_key}",
            "Thanh này ẩn trong lúc quay. Dừng bằng {stop_key}",
            "このバーは録画中は隠れます。停止: {stop_key}"
        )
    }
}
pub fn preparing_video() -> &'static str {
    t("Preparing…", "Đang chuẩn bị…", "準備中…")
}
pub fn no_speakers() -> &'static str {
    t("no computer sound", "không có âm thanh máy", "パソコンの音なし")
}
pub fn no_microphone() -> &'static str {
    t("no microphone", "không có micro", "マイクなし")
}
pub fn microphone_blocked() -> &'static str {
    t("microphone blocked", "micro bị chặn", "マイクがブロックされています")
}
pub fn audio_failed() -> &'static str {
    t("sound error", "lỗi âm thanh", "音声エラー")
}
pub fn no_speakers_text() -> &'static str {
    t(
        "No speakers or headphones were found, so the sound of the computer was not recorded.",
        "Không tìm thấy loa hay tai nghe nên không ghi được âm thanh của máy tính.",
        "スピーカーやヘッドホンが見つからないため、パソコンの音は録音されていません。",
    )
}
pub fn no_microphone_text() -> &'static str {
    t(
        "No microphone was found, so it was not recorded.",
        "Không tìm thấy micro nên không ghi âm từ micro.",
        "マイクが見つからないため、マイクの音は録音されていません。",
    )
}
pub fn microphone_blocked_text() -> &'static str {
    if WINDOWS {
        t(
            "Windows does not let apps use the microphone. Allow it under Settings > Privacy & security > Microphone.",
            "Windows đang chặn ứng dụng dùng micro. Hãy cho phép trong Cài đặt > Quyền riêng tư và bảo mật > Micrô.",
            "Windows がアプリのマイク使用を許可していません。[設定] > [プライバシーとセキュリティ] > [マイク] で許可してください。",
        )
    } else if MAC {
        t(
            "macOS does not let SnapLite use the microphone. Allow it in System Settings > Privacy & Security.",
            "macOS chưa cho SnapLite dùng micro. Hãy bật trong System Settings > Privacy & Security.",
            "macOS がマイクの使用を許可していません。システム設定の [プライバシーとセキュリティ] で許可してください。",
        )
    } else {
        t(
            "The system does not let SnapLite use the microphone. Check its sound settings.",
            "Hệ thống không cho SnapLite dùng micro. Hãy kiểm tra cài đặt âm thanh.",
            "システムが SnapLite のマイク使用を許可していません。サウンド設定を確認してください。",
        )
    }
}
pub fn audio_failed_text() -> &'static str {
    t("The sound could not be recorded.", "Không ghi được âm thanh.", "音を録音できませんでした。")
}
pub fn reduced() -> &'static str {
    t("reduced to 4K", "thu về 4K", "4K に縮小")
}
pub fn reduced_text() -> &'static str {
    t(
        "The area is larger than video encoders accept, so the video was reduced to 4K.",
        "Vùng lớn hơn mức bộ mã hoá video nhận được nên video đã được thu về 4K.",
        "範囲が動画エンコーダーの上限を超えるため、動画は 4K に縮小されました。",
    )
}
pub fn saved_text(path: &str) -> String {
    tf!("{path}\nClick to open the folder.", "{path}\nBấm để mở thư mục.", "{path}\nクリックするとフォルダーを開きます。")
}
pub fn shortcut_taken_title(shortcuts: &str) -> String {
    tf!("{shortcuts} is used by another app", "Phím {shortcuts} đang bị ứng dụng khác dùng", "{shortcuts} は他のアプリが使用中です")
}
pub fn shortcut_taken_text() -> &'static str {
    t(
        "Click here to change the shortcut, or close the other app and restart SnapLite.",
        "Bấm vào đây để đổi phím, hoặc tắt ứng dụng kia rồi mở lại SnapLite.",
        "ここをクリックしてキーを変更するか、他のアプリを終了して SnapLite を再起動してください。",
    )
}

// ---- errors
pub fn error_title() -> &'static str {
    t("SnapLite ran into a problem", "SnapLite gặp lỗi", "SnapLite で問題が発生しました")
}
pub fn save_failed_title() -> &'static str {
    t("The image was not saved", "Không lưu được ảnh", "画像を保存できませんでした")
}
/// The app ends after this.
pub fn crashed(file: &str) -> String {
    tf!(
        "SnapLite ran into a problem and has to close. What happened is in this file:\n{file}",
        "SnapLite gặp lỗi và phải đóng lại. Chi tiết nằm trong file:\n{file}",
        "問題が発生したため、SnapLite を終了します。詳細は次のファイルにあります:\n{file}"
    )
}
pub fn start_failed(reason: &str) -> String {
    tf!("SnapLite could not start:\n{reason}", "SnapLite không khởi động được:\n{reason}", "SnapLite を起動できませんでした:\n{reason}")
}
pub fn clipboard_busy() -> &'static str {
    t(
        "The image was not copied because another app is using the clipboard. Please try again.",
        "Không copy được ảnh vì một ứng dụng khác đang giữ clipboard. Hãy thử lại.",
        "他のアプリがクリップボードを使用しているため、コピーできませんでした。もう一度お試しください。",
    )
}
pub fn screen_unreadable() -> &'static str {
    if WINDOWS {
        t(
            "Windows does not allow the screen to be captured right now.",
            "Windows không cho chụp màn hình lúc này.",
            "現在、Windows により画面のキャプチャが許可されていません。",
        )
    } else if MAC {
        t(
            "macOS does not let SnapLite see the screen. Allow it under System Settings > Privacy & Security > Screen & System Audio Recording, then open SnapLite again.",
            "macOS chưa cho SnapLite chụp màn hình. Hãy bật SnapLite trong System Settings > Privacy & Security > Screen & System Audio Recording, rồi mở lại SnapLite.",
            "macOS が SnapLite に画面の収録を許可していません。[システム設定] > [プライバシーとセキュリティ] > [画面収録とシステムオーディオ録音] で許可してから、SnapLite を開き直してください。",
        )
    } else {
        t(
            "The desktop does not allow the screen to be captured right now.",
            "Hệ thống không cho chụp màn hình lúc này.",
            "現在、デスクトップにより画面のキャプチャが許可されていません。",
        )
    }
}
pub fn window_failed(code: i32) -> String {
    tf!(
        "The capture window could not be opened (code {code}).",
        "Không mở được màn hình chụp (mã {code}).",
        "キャプチャ画面を開けませんでした (コード {code})。"
    )
}
pub fn bitmap_failed(width: i32, height: i32) -> String {
    tf!(
        "Could not create a {width}×{height} image.",
        "Không tạo được ảnh {width}×{height}.",
        "{width}×{height} の画像を作成できませんでした。"
    )
}

/// Tests run side by side, so each has a language of its own.
#[cfg(test)]
mod chosen {
    use super::Language;
    use std::cell::Cell;

    thread_local!(static LANGUAGE: Cell<Language> = const { Cell::new(Language::Vietnamese) });

    pub fn language() -> Language {
        LANGUAGE.get()
    }

    pub fn set_language(language: Language) {
        LANGUAGE.set(language);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The languages stand side by side, so that a missing text does not compile. One that was copied but not translated does, and so
    /// does one that lost a value on the way.
    #[test]
    fn every_text_differs_in_every_language_and_keeps_its_values() {
        let source = include_str!("strings.rs").split("#[cfg(test)]").next().unwrap();
        let calls = source.split(" t(").skip(1).filter(|call| !call.starts_with("en:")).chain(source.split("tf!(").skip(1));
        let mut count = 0;
        for call in calls {
            let texts: Vec<&str> = call.split('"').skip(1).step_by(2).take(3).collect();
            let [en, vi, ja] = texts[..] else { panic!("not three texts: {texts:?}") };
            assert!(texts.iter().all(|t| !t.trim().is_empty()), "{texts:?}");
            assert!(en != ja && vi != ja && (en != vi || en.starts_with("Copy")), "not translated: {texts:?}");
            let values = |text: &str| {
                let mut names: Vec<String> = text.split('{').skip(1).map(|t| t.split('}').next().unwrap().into()).collect();
                names.sort();
                names
            };
            assert!(values(en) == values(vi) && values(en) == values(ja), "a value is missing: {texts:?}");
            count += 1;
        }
        assert!(count > 100, "only {count} texts found");
    }

    /// Windows has room for 63 letters in the title of a notification, for 255 in its text and for 127 beside the tray icon.
    #[test]
    fn notifications_are_shown_whole() {
        let length = |text: &str| text.encode_utf16().count();
        for language in Language::ALL {
            set_language(language);
            let longest = "Ctrl+Shift+Alt+PrtSc";
            for title in [
                ready_title(),
                saved_title(),
                error_title(),
                save_failed_title(),
                video_saved_title(),
                display_changed_title(),
                disk_full_title(),
                recording_failed_title(),
                no_media_foundation_title(),
                &shortcut_taken_title(longest),
            ] {
                assert!(length(title) < 64, "{title}");
            }
            for text in [&ready_text(longest), &ready_text(""), no_media_foundation_text(), shortcut_taken_text(), clipboard_busy()] {
                assert!(length(text) < 256, "{text}");
            }
            // These leave room for the path of the video.
            for text in [no_speakers_text(), no_microphone_text(), microphone_blocked_text(), tray_tip_recording(), tray_tip_paused()] {
                assert!(length(text) < 116, "{text}");
            }
        }
    }
}
