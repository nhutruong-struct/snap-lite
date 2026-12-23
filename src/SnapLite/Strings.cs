namespace SnapLite;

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
    public static string RecordScreen => T("Record the screen", "Quay video màn hình", "画面を録画");
    public static string StopRecording => T("Stop recording", "Dừng quay", "録画を停止");
    public static string PauseRecording => T("Pause recording", "Tạm dừng quay", "録画を一時停止");
    public static string ResumeRecording => T("Resume recording", "Quay tiếp", "録画を再開");
    public static string OpenFolder => T("Open image folder", "Mở thư mục ảnh", "画像フォルダーを開く");
    public static string OpenVideoFolder => T("Open video folder", "Mở thư mục video", "動画フォルダーを開く");
    public static string SettingsMenu => T("Settings…", "Cài đặt…", "設定…");
    public static string About => T("About", "Giới thiệu", "バージョン情報");
    public static string Exit => T("Exit", "Thoát", "終了");

    // ---- overlay
    public static string StartHint => T(
        "Click the lit area (wheel: resize, A: whole window) or drag your own",
        "Bấm để chọn vùng đang sáng (lăn chuột: đổi cỡ, A: cả ứng dụng), hoặc kéo để tự chọn",
        "明るい範囲をクリック (ホイール: 大きさ、A: ウィンドウ全体)、またはドラッグで選択");
    public static string RecordHint => T(
        "Click the lit area to record it (wheel: resize, A: whole window) or drag your own",
        "Bấm vùng đang sáng để quay (lăn chuột: đổi cỡ, A: cả ứng dụng), hoặc kéo để tự chọn",
        "明るい範囲をクリックして録画 (ホイール: 大きさ、A: ウィンドウ全体)、またはドラッグで選択");
    // the bar at the area to record: a word under each icon, and what it means
    public static string Record => T("Record", "Quay", "録画");
    public static string RecordTip => T("Start recording (Enter)", "Bắt đầu quay (Enter)", "録画を開始 (Enter)");
    public static string ComputerSound => T("Computer", "Máy tính", "パソコン");
    public static string SystemSoundTip => T("Record the sound of the computer (S)", "Ghi âm thanh của máy tính (S)", "パソコンの音を録音する (S)");
    public static string Microphone => T("Microphone", "Micro", "マイク");
    public static string MicrophoneTip => T("Record the microphone (M)", "Ghi âm từ micro (M)", "マイクの音を録音する (M)");
    public static string Pointer => T("Pointer", "Con trỏ", "ポインター");
    public static string PointerTip => T("Show the mouse pointer in the video (P)", "Hiện con trỏ chuột trong video (P)", "動画にマウス ポインターを表示する (P)");
    public static string ClickSound => T("Click sound", "Tiếng click", "クリック音");
    public static string ClickSoundTip => T("Hear every mouse click in the video (C)", "Thêm tiếng click chuột vào video (C)", "動画にクリック音を入れる (C)");
    public static string NoCountdown => T("No wait", "Quay ngay", "すぐ開始");
    public static string WaitSeconds(int seconds) => T($"Wait {seconds} s", $"Đợi {seconds} giây", $"{seconds} 秒後");
    public static string CountdownTip => T("Count down before recording (T)", "Đếm ngược trước khi quay (T)", "録画前のカウントダウン (T)");
    public static string FrameRateTip => T("Frames per second (R)", "Số khung hình mỗi giây (R)", "1 秒あたりのフレーム数 (R)");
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
    public static string PauseOrResume => T("Pause / resume recording", "Tạm dừng / quay tiếp", "録画の一時停止 / 再開");
    public static string SavingImages => T("Images", "Chụp ảnh", "画像");
    public static string Folder => T("Folder", "Thư mục", "フォルダー");
    public static string Browse => T("Browse…", "Chọn…", "参照…");
    public static string Format => T("Format", "Định dạng", "形式");
    public static string JpegQuality => T("JPG quality", "Chất lượng JPG", "JPG の画質");
    public static string WhenSaving => T("Saving", "Khi lưu", "保存時");
    public static string AskWhereToSave => T("Ask where to save each image", "Hỏi nơi lưu khi bấm Lưu", "保存するときに場所を確認する");
    public static string NotifyAfterSave => T("Notify me after saving", "Thông báo sau khi lưu ảnh", "保存後に通知する");
    public static string WhenCapturing => T("Capturing", "Khi chụp", "撮影時");
    public static string General => T("General", "Khác", "全般");
    public static string LanguageLabel => T("Language", "Ngôn ngữ", "言語");
    public static string CaptureCursor => T("Include the mouse pointer", "Chụp cả con trỏ chuột", "マウス ポインターも含める");
    public static string IncludeTaskbar => T("Include the taskbar when saving the full screen", "Lưu toàn màn hình gồm cả TaskBar", "全画面の保存にタスク バーを含める");
    public static string StartWithWindows => T("Start with Windows", "Mở cùng Windows", "Windows の起動時に開始する");
    public static string StartUp => T("Start-up", "Khởi động", "起動");
    public static string Recording => T("Screen recording", "Quay video", "画面の録画");
    public static string FrameRate => T("Frame rate", "Khung hình", "フレーム レート");
    public static string Countdown => T("Countdown", "Đếm ngược", "カウントダウン");
    public static string Off => T("Off", "Không", "なし");
    public static string Seconds(int seconds) => T($"{seconds} s", $"{seconds} giây", $"{seconds} 秒");
    public static string Sound => T("Sound", "Ghi âm", "録音");
    public static string Mouse => T("Mouse", "Chuột", "マウス");
    public static string WhenRecorded => T("At the end", "Quay xong", "録画後");
    public static string ShowVideoInFolder => T("Show the video in its folder", "Mở thư mục chứa video", "保存先のフォルダーを開く");
    public static string Cancel => T("Cancel", "Hủy", "キャンセル");

    public static string ShortcutsMustDiffer => T("Each shortcut must be different.", "Các phím tắt phải khác nhau.", "ショートカット キーはそれぞれ別のものにしてください。");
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
    public static string TrayTipPaused => T("recording paused, click to stop", "đang tạm dừng quay, bấm để dừng hẳn", "録画を一時停止中、クリックで停止");
    public static string TrayTipRecording => T("recording, click to stop", "đang quay, bấm để dừng", "録画中、クリックで停止");
    public static string SavedTitle => T("Image saved", "Đã lưu ảnh", "画像を保存しました");
    public static string VideoSavedTitle => T("Video saved", "Đã lưu video", "動画を保存しました");
    public static string DisplayChangedTitle => T("Recording stopped: the screen changed", "Đã dừng quay vì màn hình thay đổi", "画面が変わったため録画を停止しました");
    public static string DiskFullTitle => T("Recording stopped: the disk is almost full", "Đã dừng quay vì ổ đĩa sắp đầy", "ディスクの空きが少ないため録画を停止しました");
    public static string RecordingFailedTitle => T("The recording failed", "Không quay được video", "録画できませんでした");
    public static string RecordingFailedText => T(
        "Details are in error.log in the settings folder.",
        "Chi tiết nằm trong error.log ở thư mục cài đặt.",
        "詳細は設定フォルダーの error.log にあります。");
    public static string RecorderLost(string path) => T(
        $"The recorder closed unexpectedly. What was recorded so far is in:\n{path}",
        $"Trình quay bị tắt đột ngột. Phần đã quay được lưu ở:\n{path}",
        $"録画が予期せず終了しました。録画できた部分は次の場所にあります:\n{path}");
    public static string RecordingCutShort(string path) => T(
        $"An error stopped the recording; details are in error.log. What was recorded so far is in:\n{path}",
        $"Có lỗi nên đã dừng quay, chi tiết trong error.log. Phần đã quay được lưu ở:\n{path}",
        $"エラーのため録画を停止しました。詳細は error.log にあります。録画できた部分は次の場所にあります:\n{path}");
    public static string NoMediaFoundationTitle => T("Recording needs the Media Feature Pack", "Cần Media Feature Pack để quay video", "録画には Media Feature Pack が必要です");
    public static string NoMediaFoundationText => T(
        "This edition of Windows comes without Media Foundation. Add Media Feature Pack under Settings > Apps > Optional features, then restart the computer.",
        "Phiên bản Windows này không có Media Foundation. Hãy thêm Media Feature Pack trong Cài đặt > Ứng dụng > Tính năng tùy chọn, rồi khởi động lại máy.",
        "この Windows には Media Foundation が含まれていません。[設定] > [アプリ] > [オプション機能] で Media Feature Pack を追加し、PC を再起動してください。");
    public static string RecorderFailed(int code) => T($"The recorder could not be started (code {code}).", $"Không mở được trình quay (mã {code}).", $"録画を開始できませんでした (コード {code})。");

    public static string VideoFolderUnusable(string folder) => T(
        $"The video folder cannot be used; choose another one in the settings:\n{folder}",
        $"Không dùng được thư mục lưu video, hãy chọn thư mục khác trong Cài đặt:\n{folder}",
        $"動画フォルダーを使用できません。設定で別のフォルダーを選んでください:\n{folder}");

    // ---- recording bar and sound problems
    public static string Stop => T("Stop", "Dừng", "停止");
    public static string Pause => T("Pause", "Tạm dừng", "一時停止");
    public static string Resume => T("Resume", "Quay tiếp", "再開");
    public static string SavingVideo => T("Saving…", "Đang lưu…", "保存中…");
    public static string PreparingVideo => T("Preparing…", "Đang chuẩn bị…", "準備中…");
    public static string NoSpeakers => T("no computer sound", "không có âm thanh máy", "パソコンの音なし");
    public static string NoMicrophone => T("no microphone", "không có micro", "マイクなし");
    public static string MicrophoneBlocked => T("microphone blocked", "micro bị chặn", "マイクがブロックされています");
    public static string AudioFailed => T("sound error", "lỗi âm thanh", "音声エラー");
    public static string NoSpeakersText => T(
        "No speakers or headphones were found, so the sound of the computer was not recorded.",
        "Không tìm thấy loa hay tai nghe nên không ghi được âm thanh của máy tính.",
        "スピーカーやヘッドホンが見つからないため、パソコンの音は録音されていません。");
    public static string NoMicrophoneText => T("No microphone was found, so it was not recorded.", "Không tìm thấy micro nên không ghi âm từ micro.", "マイクが見つからないため、マイクの音は録音されていません。");
    public static string MicrophoneBlockedText => T(
        "Windows does not let apps use the microphone. Allow it under Settings > Privacy & security > Microphone.",
        "Windows đang chặn ứng dụng dùng micro. Hãy cho phép trong Cài đặt > Quyền riêng tư và bảo mật > Micrô.",
        "Windows がアプリのマイク使用を許可していません。[設定] > [プライバシーとセキュリティ] > [マイク] で許可してください。");
    public static string AudioFailedText => T("The sound could not be recorded.", "Không ghi được âm thanh.", "音を録音できませんでした。");
    public static string Reduced => T("reduced to 4K", "thu về 4K", "4K に縮小");
    public static string ReducedText => T(
        "The area is larger than video encoders accept, so the video was reduced to 4K.",
        "Vùng lớn hơn mức bộ mã hoá video nhận được nên video đã được thu về 4K.",
        "範囲が動画エンコーダーの上限を超えるため、動画は 4K に縮小されました。");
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
