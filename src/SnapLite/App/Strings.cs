namespace SnapLite.App;

internal enum Language { Vietnamese, English, Japanese }

/// <summary>Every text the user can see, in all supported languages. To add one, add a parameter to <see cref="T"/>.</summary>
internal static class Strings
{
    public static Language Language { get; set; } = Language.Vietnamese;

    /// <summary>
    /// Font for the texts below. Segoe UI has no Japanese glyphs, and the fallback Windows picks can be a bitmap font.
    /// </summary>
    public static string LabelFace => Language == Language.Japanese ? "Yu Gothic UI" : TextFace;

    /// <summary>
    /// Font for text in any language, such as what the user types. Yu Gothic UI is no good for that: it lacks some
    /// Vietnamese letters, and Windows then cuts off the end of the text.
    /// </summary>
    public const string TextFace = "Segoe UI";

    /// <summary>Languages are listed under their own names, so that everyone can find theirs.</summary>
    public static string NameOf(Language language) => language switch
    {
        Language.English => "English",
        Language.Japanese => "日本語",
        _ => "Tiếng Việt",
    };

    private static string T(string en, string vi, string ja) => Language switch
    {
        Language.English => en,
        Language.Japanese => ja,
        _ => vi,
    };

    // ---- commands, used in the tray menu and in the settings
    public static string CaptureRegion => T("Capture region or window", "Chụp vùng hoặc ứng dụng", "範囲やウィンドウをキャプチャ");
    public static string SaveScreen => T("Save full screen", "Lưu toàn màn hình", "全画面を保存");
    public static string SaveScreenNoTaskbar => T("Save full screen without taskbar", "Lưu toàn màn hình, không TaskBar", "タスク バーを除いて全画面を保存");
    public static string OpenFolder => T("Open image folder", "Mở thư mục ảnh", "保存フォルダーを開く");
    public static string SettingsMenu => T("Settings…", "Cài đặt…", "設定…");
    public static string About => T("About", "Giới thiệu", "バージョン情報");
    public static string Exit => T("Exit", "Thoát", "終了");

    // ---- overlay
    public static string StartHint => T(
        "Click the lit area (wheel: resize, A: whole window) or drag your own",
        "Bấm để chọn vùng đang sáng (lăn chuột: đổi cỡ, A: cả ứng dụng), hoặc kéo để tự chọn",
        "明るい範囲をクリック (ホイール: 大きさ、A: ウィンドウ全体)、またはドラッグで選択");
    public static string FullScreen => T("Full screen (F)", "Toàn màn hình (F)", "全画面 (F)");
    public static string NoTaskbar => T("Without taskbar (W)", "Không TaskBar (W)", "タスク バーなし (W)");
    public static string LineWidth(int width) => T($"width {width}", $"nét {width}", $"太さ {width}");
    public static string Pen => T("Pen (P)", "Bút vẽ (P)", "ペン (P)");
    public static string Line => T("Line (L)", "Đường thẳng (L)", "直線 (L)");
    public static string Arrow => T("Arrow (A)", "Mũi tên (A)", "矢印 (A)");
    public static string Box => T("Rectangle (R)", "Khung chữ nhật (R)", "四角形 (R)");
    public static string Marker => T("Highlighter (H)", "Tô sáng (H)", "蛍光ペン (H)");
    public static string TextTool => T("Text (T)", "Chữ (T)", "テキスト (T)");
    public static string Pixelate => T("Pixelate (B)", "Làm mờ (B)", "モザイク (B)");
    public static string ColorAndWidth => T("Color and line width", "Màu và độ dày nét", "色と線の太さ");
    public static string Undo => T("Undo (Ctrl+Z)", "Hoàn tác (Ctrl+Z)", "元に戻す (Ctrl+Z)");
    public static string Copy => T("Copy (Ctrl+C)", "Copy (Ctrl+C)", "コピー (Ctrl+C)");
    public static string Save => T("Save (Ctrl+S)", "Lưu (Ctrl+S)", "保存 (Ctrl+S)");
    public static string Close => T("Close (Esc)", "Đóng (Esc)", "閉じる (Esc)");

    // ---- settings window
    public static string SettingsTitle => T("SnapLite settings", "Cài đặt SnapLite", "SnapLite の設定");
    public static string Shortcuts => T("Shortcuts", "Phím tắt", "ショートカット キー");
    public static string ShortcutHint => T(
        "Click a box, then press the new shortcut. Backspace clears it.",
        "Bấm vào ô rồi nhấn tổ hợp phím mới. Backspace để bỏ trống.",
        "欄をクリックして新しいキーを押します。Backspace で解除。");
    public static string SavingImages => T("Saving", "Lưu ảnh", "保存");
    public static string Folder => T("Folder", "Thư mục", "フォルダー");
    public static string Browse => T("Browse…", "Chọn…", "参照…");
    public static string Format => T("Format", "Định dạng", "形式");
    public static string JpegQuality => T("JPG quality", "Chất lượng JPG", "JPG の画質");
    public static string AskWhereToSave => T("Ask where to save each image", "Hỏi nơi lưu khi bấm Lưu", "保存するときに場所を確認する");
    public static string NotifyAfterSave => T("Notify me after saving", "Thông báo sau khi lưu ảnh", "保存後に通知する");
    public static string General => T("General", "Khác", "全般");
    public static string LanguageLabel => T("Language", "Ngôn ngữ", "言語");
    public static string CaptureCursor => T("Include the mouse pointer", "Chụp cả con trỏ chuột", "マウス ポインターも含める");
    public static string IncludeTaskbar => T("Include the taskbar when saving the full screen", "Lưu toàn màn hình gồm cả TaskBar", "全画面の保存にタスク バーを含める");
    public static string StartWithWindows => T("Start with Windows", "Khởi động cùng Windows", "Windows の起動時に開始する");
    public static string Cancel => T("Cancel", "Hủy", "キャンセル");

    public static string ShortcutsMustDiffer => T("The two shortcuts must be different.", "Hai phím tắt phải khác nhau.", "2 つのショートカット キーは別のものにしてください。");
    public static string FolderMustBeFullPath => T(
        "The folder must be a full path, for example D:\\Images.",
        "Thư mục lưu phải là đường dẫn đầy đủ, ví dụ D:\\Images.",
        "フォルダーは完全なパスで指定してください (例: D:\\Images)。");
    public static string FolderUnusable(string reason) => T($"This folder cannot be used:\n{reason}", $"Không dùng được thư mục này:\n{reason}", $"このフォルダーは使用できません:\n{reason}");
    public static string QualityOutOfRange => T("JPG quality must be between 10 and 100.", "Chất lượng JPG phải từ 10 đến 100.", "JPG の画質は 10 から 100 の間で指定してください。");

    // ---- save dialog
    public static string PngFiles => T("PNG image", "Ảnh PNG", "PNG 画像");
    public static string JpgFiles => T("JPG image", "Ảnh JPG", "JPG 画像");

    // ---- tray icon and notifications
    public static string TrayTip(string shortcut) => shortcut == ""
        ? T("click to capture", "bấm để chụp", "クリックしてキャプチャ")
        : T($"press {shortcut} to capture", $"bấm {shortcut} để chụp", $"{shortcut} でキャプチャ");
    public static string ReadyTitle => T("SnapLite is ready", "SnapLite đã sẵn sàng", "SnapLite の準備ができました");
    public static string ReadyText(string shortcut) => T(
        $"Press {shortcut} or click this icon to capture.",
        $"Bấm {shortcut} hoặc bấm vào biểu tượng này để chụp.",
        $"{shortcut} を押すか、このアイコンをクリックするとキャプチャできます。");
    public static string SavedTitle => T("Image saved", "Đã lưu ảnh", "画像を保存しました");
    public static string SavedText(string path) => T($"{path}\nClick to open the folder.", $"{path}\nBấm để mở thư mục.", $"{path}\nクリックするとフォルダーを開きます。");
    public static string ShortcutTakenTitle(string shortcuts) => T($"{shortcuts} is used by another app", $"Phím {shortcuts} đang bị ứng dụng khác dùng", $"{shortcuts} は他のアプリが使用中です");
    public static string ShortcutTakenText => T(
        "Click here to change the shortcut, or close the other app and restart SnapLite.",
        "Bấm vào đây để đổi phím, hoặc tắt ứng dụng kia rồi mở lại SnapLite.",
        "ここをクリックしてキーを変更するか、他のアプリを終了して SnapLite を再起動してください。");
    public static string AboutTitle => T("About SnapLite", "Giới thiệu SnapLite", "SnapLite のバージョン情報");
    public static string AboutText(string version) => $"SnapLite {version}\n\n" + T(
        "Fast, lightweight screen capture.\nYour images stay on this computer and are never sent anywhere.",
        "Chụp màn hình nhanh và nhẹ.\nẢnh chỉ nằm trên máy bạn, không gửi đi đâu.",
        "高速で軽量な画面キャプチャ ツールです。\n画像はこのパソコンにのみ保存され、外部に送信されることはありません。");

    // ---- errors
    public static string ErrorTitle => T("SnapLite ran into a problem", "SnapLite gặp lỗi", "SnapLite で問題が発生しました");
    public static string SaveFailedTitle => T("The image was not saved", "Không lưu được ảnh", "画像を保存できませんでした");
    public static string StartFailed(string reason) => T($"SnapLite could not start:\n{reason}", $"SnapLite không khởi động được:\n{reason}", $"SnapLite を起動できませんでした:\n{reason}");
    public static string CaptureFailed(string reason) => T($"The capture failed:\n{reason}", $"SnapLite gặp lỗi khi chụp:\n{reason}", $"キャプチャに失敗しました:\n{reason}");
    public static string ClipboardBusy => T(
        "The image was not copied because another app is using the clipboard. Please try again.",
        "Không copy được ảnh vì một ứng dụng khác đang giữ clipboard. Hãy thử lại.",
        "他のアプリがクリップボードを使用しているため、コピーできませんでした。もう一度お試しください。");
    public static string ScreenUnreadable => T("Windows does not allow the screen to be captured right now.", "Windows không cho chụp màn hình lúc này.", "現在、Windows により画面のキャプチャが許可されていません。");
    public static string WindowFailed(int code) => T($"The capture window could not be opened (code {code}).", $"Không mở được màn hình chụp (mã {code}).", $"キャプチャ画面を開けませんでした (コード {code})。");
    public static string BitmapFailed(int width, int height) => T($"Could not create a {width}×{height} image.", $"Không tạo được ảnh {width}×{height}.", $"{width}×{height} の画像を作成できませんでした。");
    public static string GdiPlusFailed(int code) => T($"GDI+ could not start (code {code}).", $"GDI+ không khởi động được (mã {code}).", $"GDI+ を開始できませんでした (コード {code})。");
    public static string EncodeFailed(int code) => T($"The image file could not be written (GDI+ code {code}).", $"Không ghi được ảnh (mã GDI+ {code}).", $"画像ファイルを書き込めませんでした (GDI+ コード {code})。");
}
