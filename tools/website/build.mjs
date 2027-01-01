// Writes the website: docs/index.html in English and docs/vi/index.html in Vietnamese. Needs Node 22+.
//
//   node tools/website/build.mjs
//
// The page is written once, with every text in both languages side by side. The videos and pictures in docs/media/ come
// from tools/intro-video/render.mjs, which also writes the times of the chapters.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const docs = resolve(fileURLToPath(new URL('.', import.meta.url)), '../../docs');
const REPO = 'https://github.com/nhutruong-struct/snap-lite', SITE = 'https://nhutruong-struct.github.io/snap-lite/';
// The names of the files have the version in them, so there is no address of a file that stays the same.
const LATEST = `${REPO}/releases/latest`;
// How often the files of all releases were downloaded, from the service that also draws the label in the READMEs.
const TAP = 'https://nhutruong-struct.github.io/homebrew-tap/';
const DOWNLOADS = `https://img.shields.io/github/downloads/${REPO.split('/').slice(-2).join('/')}/total.json`;
const CHAPTERS = JSON.parse(readFileSync(join(docs, 'media/chapters.json'), 'utf8'));
// In the page itself, so that it also shows in previews that load nothing from the folder above.
const LOGO = 'data:image/svg+xml,' + encodeURIComponent(readFileSync(join(docs, 'icon.svg'), 'utf8').replace(/\s*\n\s*/g, ''));

// ---- icons, from icons.rs
const line = (d, more = '') => `<svg viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d.startsWith('<') ? d : `<path d="${d}"/>`}${more}</svg>`;
const ICON = {
  pen: line('M3.5 16.5L4.4 12.6L13.1 3.9L16.1 6.9L7.4 15.6zM11 6L14 9'),
  line: line('M4 16L16 4'),
  arrow: line('M3.8 16.2L10.8 9.2', '<path d="M16.8 3.2L7.9 8.3L11.7 12.1z" fill="currentColor" stroke="none"/>'),
  box: line('<rect x="3" y="4.5" width="14" height="11" rx="2"/>'),
  ellipse: line('<ellipse cx="10" cy="10" rx="7.2" ry="5.8"/>'),
  marker: line('M7 9.5L12.5 3.2L16.6 6.8L11 13z', '<path d="M7 9.5L11 13L8.6 14.2H5.2z" fill="currentColor" stroke="none"/><path d="M4 17.3H16" stroke="#ffd60a" stroke-width="2.2"/>'),
  text: line('M4.5 6.5V4H15.5V6.5M10 4V16M7.8 16H12.2'),
  step: line('<circle cx="10" cy="10" r="7"/>', '<path d="M8.5 7.9L10.4 6.5V13.5"/>'),
  pixelate: line('<path fill="currentColor" stroke="none" d="M4 4h3v3H4zM10 4h3v3h-3zM7 7h3v3H7zM13 7h3v3h-3zM4 10h3v3H4zM10 10h3v3h-3zM7 13h3v3H7zM13 13h3v3h-3z"/>', '<path fill="currentColor" stroke="none" d="M7 4h3v3H7zM13 4h3v3h-3zM4 7h3v3H4zM10 7h3v3h-3zM7 10h3v3H7zM13 10h3v3h-3zM4 13h3v3H4zM10 13h3v3h-3z" opacity=".45"/>'),
  tick: line('<path d="M4 10.6L8.2 14.8L16 5.6" stroke="#34c759" stroke-width="2.2"/>'),
  cross: line('<path d="M5 5L15 15M15 5L5 15" stroke="#ff5a50" stroke-width="2.2"/>'),
  download: line('M10 3V12.2M6.2 8.6L10 12.4L13.8 8.6M3.5 13.5V16.7H16.5V13.5'),
  undo: line('M4 7.5H12A4 4 0 0 1 12 15.5H7.5M7.3 4.2L4 7.5L7.3 10.8'),
  redo: line('M16 7.5H8A4 4 0 0 0 8 15.5H12.5M12.7 4.2L16 7.5L12.7 10.8'),
  scroll: line('M4 16.8V3.2H12.2V16.8M6.6 6.6H9.6M6.6 9.8H9.6M6.6 13H9.6M16.2 5V15.6M14.4 13.6L16.2 15.8L18 13.6'),
  pin: line('M6.6 3.2H13.4M8 3.2V8.2L5.4 11.6H14.6L12 8.2V3.2M10 11.6V17'),
  copy: line('<rect x="7" y="7" width="10" height="10" rx="2"/>', '<path d="M4.6 13H4L3 12V4L4 3H12L13 4V4.6"/>'),
  close: line('M5 5L15 15M15 5L5 15'),
  color: line('<circle cx="10" cy="10" r="6.4" fill="#0a84ff"/>'),
  pause: line('<path d="M7 5.5V14.5M13 5.5V14.5" stroke-width="2.4"/>'),
  play: line('<path d="M7 5L15 10L7 15z" fill="currentColor"/>'),
};
const kbd = keys => keys.split(' ').map(k => `<kbd>${k.replaceAll('_', ' ')}</kbd>`).join(' ');

// The wallpaper of the demo video, after sunset.
const LAND = `<svg class="land" viewBox="0 0 1920 1080" preserveAspectRatio="xMidYMax slice" aria-hidden="true">
  <defs><linearGradient id="sky" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#0e3a48"/><stop offset=".62" stop-color="#2c7a80"/></linearGradient><linearGradient id="far" x1="0" y1="0" x2="0" y2="1"><stop stop-color="#2a6d78"/><stop offset="1" stop-color="#1c5162"/></linearGradient></defs>
  <rect width="1920" height="1080" fill="url(#sky)"/><circle cx="1500" cy="330" r="128" fill="#f2c98f"/>
  <path d="M0 560C300 420 560 470 860 600S1500 640 1920 470V1080H0z" fill="url(#far)"/>
  <path d="M0 800C380 600 700 740 1040 830S1640 760 1920 680V1080H0z" fill="#174556"/>
  <path d="M0 950C460 820 900 980 1300 950S1760 880 1920 870V1080H0z" fill="#0d2d3a"/></svg>`;

function page(lang) {
  const vi = lang === 'vi', base = vi ? '../' : '', t = (en, vn) => vi ? vn : en;
  const url = SITE + (vi ? 'vi/' : ''), clock = s => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
  const title = t('SnapLite: capture, mark up and record your screen on Windows, macOS and Linux', 'SnapLite: chụp, vẽ chú thích và quay màn hình trên Windows, macOS và Linux');
  const description = t(
    'Capture any part of the screen, draw on it, copy, save or pin it, or record it to MP4 or GIF. A 1.3 MB exe for Windows, an app for macOS, packages for Linux. Your pictures never leave your computer. Free and open source.',
    'Chụp bất kỳ phần nào của màn hình, vẽ lên ảnh, copy, lưu hoặc ghim, hay quay thành MP4 hoặc GIF. Tệp exe 1,3 MB cho Windows, ứng dụng cho macOS, gói cài cho Linux. Ảnh không rời khỏi máy bạn. Miễn phí, mã nguồn mở.');

  /** A short silent clip that plays while it can be seen. */
  const clip = (name, label) => `<figure class="clip"><video muted loop playsinline preload="none" width="1280" height="720" poster="${base}media/${name}-${lang}.webp" aria-label="${label}"><source src="${base}media/${name}-${lang}.mp4" type="video/mp4"></video><button type="button" aria-label="${t('Pause the clip', 'Dừng đoạn phim')}">${ICON.pause}${ICON.play}</button></figure>`;

  const tools = [
    ['pen', t('Pen', 'Bút vẽ'), 'P'], ['line', t('Line', 'Đường thẳng'), 'L'], ['arrow', t('Arrow', 'Mũi tên'), 'A'],
    ['box', t('Rectangle', 'Khung chữ nhật'), 'R'], ['ellipse', t('Ellipse', 'Khung tròn'), 'E'], ['marker', t('Highlighter', 'Tô sáng'), 'H'],
    ['text', t('Text', 'Chữ'), 'T'], ['step', t('Numbers', 'Đánh số'), 'N'], ['pixelate', t('Pixelate', 'Làm mờ'), 'B'],
    ['tick', t('Green tick', 'Dấu tick xanh'), 'V'], ['cross', t('Red cross', 'Dấu X đỏ'), 'X'],
  ];
  const ways = [
    [t('A part of an app', 'Một phần của ứng dụng'), t('Point until it lights up, then click. Turn the wheel for a larger or smaller part.', 'Trỏ chuột vào, đợi phần đó sáng lên rồi bấm. Lăn chuột để lấy phần lớn hơn hoặc nhỏ hơn.')],
    [t('Any area', 'Vùng bất kỳ'), t('Drag it. A magnifier shows the exact pixels, and dashed lines across the screen help you line it up.', 'Kéo chuột để chọn. Kính lúp cho thấy chính xác từng pixel, đường nét đứt chạy hết màn hình giúp bạn gióng cho thẳng.')],
    [t('A whole window', 'Cả cửa sổ'), t('Point at it.', 'Trỏ vào cửa sổ.'), 'A'],
    [t('The full screen', 'Toàn màn hình'), t('With the taskbar, or without it.', 'Có hoặc không có thanh tác vụ.'), 'F W'],
    [t('A page longer than the screen', 'Trang dài hơn màn hình'), t('Select the part that scrolls, press the key and scroll. SnapLite joins it into one picture, in any app.', 'Chọn phần cuộn được, nhấn phím rồi cuộn. SnapLite ghép thành một ảnh, dùng được với mọi ứng dụng.'), 'S'],
    [t('The same area again', 'Lại đúng vùng cũ'), t('The one you chose last time, also after a restart.', 'Vùng bạn đã chọn ở lần trước, kể cả sau khi mở lại ứng dụng.'), 'R'],
    [t('With the date and time', 'Kèm ngày giờ'), t('In one of six places in every picture. Turn it on in the settings.', 'Ở một trong sáu vị trí trên mỗi ảnh. Bật trong Cài đặt.')],
    [t('With your watermark', 'Kèm watermark của bạn'), t('Your own text, faint and slanted all over every picture and video. Turn it on in the settings.', 'Dòng chữ của bạn, mờ và nằm chéo khắp mỗi ảnh và video. Bật trong Cài đặt.')],
    [t('A color', 'Mã màu'), t('Copies the code of the pixel under the mouse.', 'Copy mã màu của điểm ảnh dưới con trỏ.'), 'C'],
    [t('An open menu', 'Menu đang mở'), t('<i>Capture in 5 seconds</i> in the tray menu gives you time to open it.', 'Bấm chuột phải vào biểu tượng SnapLite cạnh đồng hồ, chọn <i>Chụp sau 5 giây</i>, rồi mở menu cần chụp.')],
  ];
  const recording = [
    [t('MP4 or GIF', 'MP4 hoặc GIF'), t('MP4 at 30 or 60 frames per second, or a GIF that plays by itself in a chat or on a web page.', 'MP4 ở 30 hoặc 60 khung hình mỗi giây, hoặc ảnh động GIF tự chạy trong khung chat hay trang web.')],
    [t('Sound', 'Âm thanh'), t('The sound of the computer, your microphone, or both.', 'Tiếng của máy tính, micro của bạn, hoặc cả hai.')],
    [t('Clicks people can follow', 'Người xem theo kịp từng cú bấm'), t('The pointer moves evenly. Turn on a ring around every click, a sound, or both. A clock can show the date and time.', 'Con trỏ di chuyển đều. Bật vòng tròn quanh mỗi cú bấm chuột, tiếng bấm, hoặc cả hai. Có thể thêm đồng hồ ngày giờ.')],
    [t('Pause, or start over', 'Tạm dừng, hoặc quay lại từ đầu'), t('Pauses are left out of the video. SnapLite asks before it discards one, and leaves no file behind.', 'Đoạn tạm dừng không có trong video. SnapLite hỏi lại trước khi bỏ video, và không để lại tệp nào.')],
    [t('Sharp text', 'Chữ sắc nét'), t('Every frame has the same quality, also while you scroll. MP4 is at least Full HD on macOS, and on Windows where the computer has a hardware encoder.', 'Khung hình nào cũng giữ nguyên chất lượng, kể cả khi cuộn trang. MP4 ít nhất Full HD trên macOS, và trên Windows khi máy có bộ mã hóa phần cứng.')],
    [t('Ready when you stop', 'Dừng là có ngay'), t('It is encoded while you record. The folder opens with the new file selected.', 'Video được mã hóa ngay trong lúc quay. Thư mục mở ra với tệp mới được chọn sẵn.')],
  ];
  const figures = [
    [t('1.3 MB', '1,3 MB'), t('Size of the exe', 'Dung lượng tệp exe'), t('On Windows, with nothing else to install. It is about 1.5 MB on macOS and 2.2 MB on Linux.', 'Trên Windows, không cần cài thêm gì. Trên macOS là khoảng 1,5 MB, trên Linux là 2,2 MB.')],
    [t('1.8 MB', '1,8 MB'), t('Memory while it waits', 'Bộ nhớ khi chờ'), t('Private memory when it started with Windows; 4.9 MB after running for more than 8 hours. On macOS, 13 MB without a window.', 'Bộ nhớ riêng khi mở cùng Windows; 4,9 MB sau khi chạy hơn 8 giờ. Trên macOS là 13 MB khi không mở cửa sổ nào.')],
    ['0%', t('CPU while it waits', 'CPU khi chờ'), t('0 ms over 20 seconds.', '0 ms trong 20 giây.')],
    [t('0.2 s', '0,2 giây'), t('From the key to the overlay', 'Từ lúc nhấn phím tới lúc chọn được'), t('143 to 196 ms on a 5120×2626 screen, version 1.0.0.', '143 đến 196 ms trên màn hình 5120×2626, bản 1.0.0.')],
  ];
  const or = t('or', 'hoặc');
  const shortcuts = [
    [t('Everywhere', 'Ở bất cứ đâu'), [
      [t('Start a capture', 'Bắt đầu chụp'), kbd('PrtSc')],
      [t('Capture the full screen', 'Chụp toàn màn hình'), kbd('Shift+PrtSc')],
      [t('Record the screen, or stop', 'Quay màn hình, hoặc dừng quay'), kbd('Ctrl+PrtSc')],
      [t('Pause a recording, or go on', 'Tạm dừng, hoặc quay tiếp'), kbd('Ctrl+Shift+PrtSc')],
    ]],
    [t('With an area selected', 'Khi đã chọn vùng'), [
      [t('Copy', 'Copy'), `${kbd('Ctrl+C')} ${or} ${kbd('Enter')}`],
      [t('Save', 'Lưu'), kbd('Ctrl+S')],
      [t('Pin to the screen', 'Ghim lên màn hình'), kbd('Ctrl+P')],
      [t('Take a long screenshot', 'Chụp ảnh dài'), kbd('S')],
      [t('Undo, redo', 'Hoàn tác, làm lại'), kbd('Ctrl+Z Ctrl+Y')],
      [t('Move it by 1 pixel', 'Dời vùng chọn 1 pixel'), kbd(t('arrow_keys', 'phím_mũi_tên'))],
      [t('Resize it by 1 pixel', 'Đổi cỡ vùng chọn 1 pixel'), kbd(t('Shift+arrow_keys', 'Shift+phím_mũi_tên'))],
      [t('Choose again', 'Chọn lại'), t('right mouse button', 'chuột phải')],
      [t('Close', 'Đóng'), kbd('Esc')],
    ]],
  ];
  const questions = [
    [t('Windows warns me when I open it. Is that normal?', 'Windows cảnh báo khi mở tệp. Có bình thường không?'),
      t(`Yes. The exe is not code-signed, so SmartScreen can stop it the first time with "Windows protected your PC". Click <i>More info</i>, then <i>Run anyway</i>. The <a href="${REPO}/releases/latest">release page</a> lists the SHA256 of the file so that you can check it, and all of the source is on GitHub.`,
        `Có. Tệp exe chưa có chữ ký số nên ở lần đầu SmartScreen có thể chặn lại với dòng "Windows protected your PC". Bấm <i>More info</i> rồi <i>Run anyway</i>. <a href="${REPO}/releases/latest">Trang phát hành</a> ghi mã SHA256 của tệp để bạn đối chiếu, và toàn bộ mã nguồn nằm trên GitHub.`)],
    [t('Where is it after I open it?', 'Mở tệp rồi, SnapLite nằm ở đâu?'),
      t('A window tells you that it is running. Close that window and SnapLite waits as an icon next to the clock, on Windows 11 usually behind the <kbd>^</kbd> arrow. Drag the icon out of there to keep it in sight, or open the file again: the window always comes back. On a Mac the icon is in the menu bar, not in the Dock.',
        'Một cửa sổ hiện ra báo SnapLite đang chạy. Khi bạn đóng cửa sổ đó, SnapLite chờ sẵn dưới dạng biểu tượng cạnh đồng hồ, trên Windows 11 thường nằm sau dấu <kbd>^</kbd>. Kéo biểu tượng ra ngoài nếu muốn luôn nhìn thấy, hoặc mở lại tệp: cửa sổ luôn hiện ra. Trên Mac, biểu tượng nằm ở thanh menu, không nằm ở Dock.')],
    [t('How do I update it?', 'Cập nhật bản mới thế nào?'),
      t('From version 2.0.0 on, open the settings, go to <i>About</i> and click <i>Check for updates</i>. If there is a newer version, one more click loads it, puts it in the place of the old one and opens it. Your settings are kept. On Linux, a new .deb or .rpm goes to your downloads, for you to install. SnapLite never looks for updates by itself. If you still have an older version, download the new file and open it: it offers to close the old one.',
        'Từ bản 2.0.0, mở Cài đặt, vào trang <i>Giới thiệu</i> rồi bấm <i>Kiểm tra bản mới</i>. Nếu có bản mới hơn, bấm thêm lần nữa: SnapLite tải về, thay bản cũ rồi tự mở lại. Các cài đặt của bạn được giữ nguyên. Trên Linux, tệp .deb hoặc .rpm mới được tải vào thư mục tải về để bạn cài. SnapLite không tự kiểm tra ngầm. Nếu đang dùng bản cũ hơn 2.0.0, hãy tải tệp mới rồi mở lên: ứng dụng sẽ hỏi bạn có muốn tắt bản cũ không.')],
    [t('How do I remove it?', 'Gỡ SnapLite thế nào?'),
      t(`On Windows, switch off <i>Start with Windows</i> and the desktop shortcut in the settings, choose <i>Exit</i> in the menu of the icon, and delete the file. On a Mac, switch off <i>Start when I log in</i>, exit, and move the app to the Trash. On Linux, remove the package <i>snaplite</i>, or run <i>install.sh --remove</i> if you installed the archive. Your pictures and videos stay.`,
        `Trên Windows, vào Cài đặt tắt <i>Mở cùng Windows</i> và lối tắt trên desktop, chọn <i>Thoát</i> trong menu của biểu tượng, rồi xóa tệp. Trên Mac, tắt <i>Mở khi đăng nhập</i>, thoát ứng dụng rồi chuyển nó vào Trash. Trên Linux, gỡ gói <i>snaplite</i>, hoặc chạy <i>install.sh --remove</i> nếu bạn cài từ tệp nén. Ảnh và video của bạn vẫn còn nguyên.`)],
    [t('How do I switch it to English?', 'Đổi ngôn ngữ ở đâu?'),
      t('It starts in Vietnamese. Pick English or 日本語 in the window that opens with it, next to <i lang="vi">Ngôn ngữ</i>.',
        'Ứng dụng mở lên bằng tiếng Việt. Muốn dùng English hoặc 日本語, chọn ở mục <i>Ngôn ngữ</i> ngay trong cửa sổ hiện ra khi mở SnapLite.')],
    [t('Does anything leave my computer?', 'Có dữ liệu nào bị gửi đi không?'),
      t('No. There is no upload and no account. The app uses the network only when you click the button for updates on the About page: then it asks GitHub for the latest release, and loads it if you want it.',
        'Không. Không tải lên, không tài khoản. Ứng dụng chỉ dùng mạng khi bạn bấm nút cập nhật ở trang Giới thiệu: khi đó nó hỏi GitHub về bản mới nhất, và tải về nếu bạn muốn.')],
    [t('What happens to the Snipping Tool key?', 'Phím PrtSc của Snipping Tool thì sao?'),
      t('Windows 11 keeps plain <kbd>PrtSc</kbd> for Snipping Tool, so SnapLite catches that one key with a keyboard hook and passes every other key on. Choose another shortcut in the settings and no hook is installed.',
        'Windows 11 dành riêng phím <kbd>PrtSc</kbd> cho Snipping Tool, nên SnapLite bắt đúng phím đó bằng một keyboard hook và chuyển tiếp mọi phím khác. Nếu bạn chọn phím tắt khác trong Cài đặt thì hook không được cài.')],
    [t('Do parts light up in every app?', 'Có phải ứng dụng nào cũng chọn được từng phần không?'),
      t('On Windows, in most of them. The system tells SnapLite where the parts are, the same way it tells screen readers. A browser can take a second or two the first time. Games and a few other apps say nothing; there you get the whole window, or drag the area yourself. On macOS it works once you allow it under <i>System &amp; App Protection Override</i> (<i>Accessibility</i> before macOS 27.3); Chrome and Edge need two to three seconds in every capture. On Linux it depends on the app and <a href="#linux">on the desktop</a>.',
        'Trên Windows, hầu hết đều được. SnapLite hỏi hệ thống vị trí từng phần, giống như các trình đọc màn hình. Trình duyệt có thể mất một hai giây ở lần đầu. Game và một số ứng dụng không cho biết thông tin này, khi đó bạn chọn được cả cửa sổ hoặc tự kéo vùng. Trên macOS, bạn cần cho phép trong mục <i>System &amp; App Protection Override</i> (trước macOS 27.3 là <i>Accessibility</i>); Chrome và Edge mất hai đến ba giây ở mỗi lần chụp. Trên Linux thì tùy ứng dụng và <a href="#linux">tùy desktop</a>.')],
    [t('Where are my pictures and videos?', 'Ảnh và video nằm ở đâu?'),
      t('Pictures go to <i>Pictures\\SnapLite</i> and videos to <i>Videos\\SnapLite</i>, on a Mac to <i>Movies/SnapLite</i>. Both folders can be changed in the settings, and the tray menu opens them. When you press Save, SnapLite asks where to put each picture; turn off <i>Ask where to save each image</i> to save straight to the folder.',
        'Ảnh nằm trong <i>Pictures\\SnapLite</i>, video trong <i>Videos\\SnapLite</i>, trên Mac là <i>Movies/SnapLite</i>. Cả hai thư mục đều đổi được trong Cài đặt, và mở được từ menu ở khay hệ thống. Khi bạn bấm Lưu, SnapLite hỏi nơi lưu cho từng ảnh; muốn lưu thẳng vào thư mục thì tắt mục <i>Hỏi nơi lưu khi bấm Lưu</i>.')],
    [t('Which systems does it run on?', 'Chạy được trên hệ điều hành nào?'),
      t('On 64-bit Windows, tested on Windows 11 with one monitor. Recording needs Windows 10 version 1903 or later. Windows 10, and several monitors with different scaling, have not been tested yet. On <a href="#macos">macOS</a> 15 or later with Apple silicon, tested on macOS 27. On 64-bit <a href="#linux">Linux</a>, where recording needs GStreamer, which most desktops have.',
        'Windows 64-bit, đã thử trên Windows 11 với một màn hình. Quay video cần Windows 10 bản 1903 trở lên. Windows 10 và nhiều màn hình có mức thu phóng (Scale) khác nhau thì chưa được thử. <a href="#macos">macOS</a> 15 trở lên trên máy dùng chip Apple, đã thử trên macOS 27. <a href="#linux">Linux</a> 64-bit, quay video cần GStreamer, thường có sẵn trong desktop.')],
  ];

  const windows = [
    [t('Open the file', 'Mở tệp là chạy'), t('Download <b>SnapLite-&lt;version&gt;-windows-x64.exe</b>, put it in a folder where it can stay, then open it.', 'Tải <b>SnapLite-&lt;phiên bản&gt;-windows-x64.exe</b>, đặt vào một thư mục cố định rồi mở lên.')],
    [t('If Windows warns you', 'Nếu Windows cảnh báo'), t('At "Windows protected your PC", click <b>More info</b>, then <b>Run anyway</b>: the file is not code-signed.', 'Gặp dòng "Windows protected your PC", bấm <b>More info</b> rồi <b>Run anyway</b>: tệp chưa có chữ ký số.')],
    [t('Press Print Screen', 'Nhấn Print Screen'), t('A window tells you that SnapLite is running. Pick your language there, then take your first screenshot.', 'Một cửa sổ hiện ra báo SnapLite đang chạy. Bạn chọn ngôn ngữ ở đó, rồi chụp ảnh đầu tiên.')],
  ];
  const mac = [
    [t('It needs your permission', 'Cần bạn cho phép'), t('macOS asks before an app may see the screen. The first window of SnapLite has a button that takes you there. About once a month macOS asks again; no app can switch that off.',
      'macOS hỏi trước khi cho ứng dụng nhìn thấy màn hình. Cửa sổ đầu tiên của SnapLite có nút đưa bạn tới đúng chỗ. Khoảng mỗi tháng macOS hỏi lại một lần, không ứng dụng nào tắt được.')],
    [t('Parts of apps', 'Từng phần của ứng dụng'), t('They light up under the mouse once you allow it under <i>System &amp; App Protection Override</i> (<i>Accessibility</i> before macOS 27.3). Without it, you select whole windows.',
      'Các phần sáng lên dưới con trỏ sau khi bạn cho phép trong mục <i>System &amp; App Protection Override</i> (trước macOS 27.3 là <i>Accessibility</i>). Nếu không, bạn chọn được cả cửa sổ.')],
    [t('Signed, and checked by Apple', 'Đã ký, được Apple kiểm tra'), t('Open the disk image, drag SnapLite onto <i>Applications</i> and open it from there. It waits in the menu bar.',
      'Mở tệp .dmg, kéo SnapLite vào <i>Applications</i> rồi mở lên từ đó. Ứng dụng chờ sẵn ở thanh menu.')],
  ];
  const macKeys = [
    [t('Start a capture', 'Bắt đầu chụp'), '⇧⌘2'], [t('Capture the full screen', 'Chụp toàn màn hình'), '⇧⌘1'],
    [t('Record the screen, or stop', 'Quay màn hình, hoặc dừng quay'), '⌃⇧⌘2'], [t('Pause a recording, or go on', 'Tạm dừng, hoặc quay tiếp'), '⌃⇧⌘1'],
  ];
  const desktops = [
    ['X11', t('Windows and parts of apps light up under the mouse, the shortcuts work at once, and clicks can be marked in videos.',
      'Cửa sổ và từng phần của ứng dụng sáng lên dưới con trỏ, phím tắt dùng được ngay, và video đánh dấu được các cú bấm chuột.')],
    [t('KDE on Wayland', 'KDE trên Wayland'), t(`Windows and parts of apps light up here too. Apps made with Qt need <a href="${REPO}#linux">one setting</a> for it. KDE asks once which screen you want to record.`,
      `Cửa sổ và từng phần của ứng dụng cũng sáng lên. Riêng ứng dụng làm bằng Qt cần bật <a href="${REPO}/blob/master/README.vi.md#linux">một cài đặt</a>. KDE hỏi một lần xem bạn muốn quay màn hình nào.`)],
    [t('GNOME on Wayland', 'GNOME trên Wayland'), t('You drag over what you want, because GNOME tells no app where windows are. It asks once before the first picture and the first video, and the shortcuts need a click on <i>Add keys</i>. Long screenshots do not work there, and pictures never show the mouse pointer.',
      'Bạn kéo chuột để chọn vùng, vì GNOME không cho ứng dụng nào biết cửa sổ nằm ở đâu. GNOME hỏi một lần trước ảnh đầu tiên và video đầu tiên, còn phím tắt thì cần bấm <i>Thêm phím</i>. Ở đây không chụp được ảnh dài, và ảnh không bao giờ có con trỏ chuột.')],
  ];

  return `<!DOCTYPE html>
<!-- Written by tools/website/build.mjs. Change the page there. -->
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title}</title>
<meta name="description" content="${description}">
<link rel="canonical" href="${url}">
<link rel="alternate" hreflang="en" href="${SITE}">
<link rel="alternate" hreflang="vi" href="${SITE}vi/">
<link rel="alternate" hreflang="x-default" href="${SITE}">
<link rel="icon" href="${base}icon.svg" type="image/svg+xml">
<meta name="theme-color" content="#0e3a48">
<meta property="og:type" content="website">
<meta property="og:site_name" content="SnapLite">
<meta property="og:locale" content="${t('en_US', 'vi_VN')}">
<meta property="og:title" content="${title}">
<meta property="og:description" content="${description}">
<meta property="og:url" content="${url}">
<meta property="og:image" content="${SITE}media/poster-${lang}.jpg">
<meta name="twitter:card" content="summary_large_image">
<style>
  /* The page borrows the app's own overlay: the lit selection, its frame and size label, and the dark toolbar. */
  :root {
    color-scheme: light dark;
    --paper: #fff; --ink: #10191d; --soft: #4a5a61; --line: #d8e0e3; --link: #0a7469;
    --field: #14b8a6; --on-field: #04211d; --field-line: rgb(4 33 29 / .22); --chip: #fff;
    --night: #12181c; --lit: #14b8a6; --red: #ff5a50;
    --bar: #1b1e24; --bar-line: #3a404a; --bar-hover: #31363f; --bar-ink: #f1f4f8;
    --head: "Segoe UI Variable Display", "Segoe UI", system-ui, sans-serif;
  }
  @media (prefers-color-scheme: dark) {
    :root { --paper: #0f1519; --ink: #e9f0f2; --soft: #a4b4ba; --line: #2a363c; --link: #4fdccb; --field: #0a4a45; --on-field: #e2fbf7; --field-line: rgb(226 251 247 / .2); --chip: #1b252a; --night: #070b0d; }
  }
  * { box-sizing: border-box; min-width: 0; }
  html { scroll-behavior: smooth; -webkit-text-size-adjust: 100%; }
  body { margin: 0; background: var(--paper); color: var(--ink); font: 1.0625rem/1.6 "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; overflow-x: clip; }
  .wrap { max-width: 1232px; margin: 0 auto; padding: 0 clamp(18px, 4vw, 40px); }
  h1, h2, h3 { font-family: var(--head); font-weight: 600; margin: 0; text-wrap: balance; }
  h1 { font-size: clamp(2.1rem, 4.7vw, 3.6rem); line-height: 1.1; letter-spacing: -.03em; }
  h2 { font-size: clamp(1.8rem, 3.6vw, 2.75rem); line-height: 1.14; letter-spacing: -.025em; }
  h3 { font-size: 1.125rem; line-height: 1.35; }
  p { margin: 0; max-width: 62ch; }
  h2 + p { margin-top: 16px; font-size: 1.125rem; color: var(--soft); }
  a { color: var(--link); text-underline-offset: .18em; }
  :focus-visible { outline: 3px solid var(--link); outline-offset: 3px; border-radius: 6px; }
  :is(.top, .hero, .last, footer, .clip) :focus-visible { outline-color: var(--lit); }
  kbd { display: inline-block; font: 600 .84em/1.5 "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif; color: var(--ink); background: var(--chip); border: 1px solid var(--line); border-bottom-width: 3px; border-radius: 6px; padding: .1em .55em; white-space: nowrap; }
  i { font-style: italic; }
  section { padding: clamp(64px, 9vw, 120px) 0; }

  /* ---- the first screen looks like a capture in progress */
  .hero { position: relative; isolation: isolate; overflow: hidden; color: #fff; padding-bottom: clamp(120px, 15vw, 210px); background: #0d2d3a; }
  .land { position: absolute; inset: 0; width: 100%; height: 100%; z-index: -2; }
  .top { position: absolute; left: 0; right: 0; top: 0; z-index: 4; display: flex; align-items: center; gap: 8px clamp(14px, 2.2vw, 30px); padding-top: 18px; padding-bottom: 18px; }
  .top a { color: #fff; text-decoration: none; padding: 8px 0; white-space: nowrap; }
  .top nav a:hover, .top .tongues a:not([aria-current]):hover { color: #5fe3d3; }
  .top nav { display: contents; }
  .brand img { flex: none; }
  .top .brand { display: flex; align-items: center; gap: 11px; font: 600 1.25rem/1 var(--head); margin-right: auto; }
  .tongues { display: flex; gap: 3px; background: rgb(0 0 0 / .38); border-radius: 9px; padding: 3px; }
  .top .tongues a { padding: 6px 12px; border-radius: 7px; font-size: .95rem; }
  .top .tongues [aria-current] { background: rgb(255 255 255 / .2); font-weight: 600; }
  .stage { padding-top: calc(72px + clamp(56px, 7vw, 92px)); }
  .words { position: relative; width: min(100%, 790px); padding: clamp(22px, 3vw, 38px); }
  .words p { margin-top: 18px; font-size: clamp(1.06rem, 1.5vw, 1.22rem); line-height: 1.55; max-width: 38em; }
  .frame { position: absolute; inset: 0; z-index: 1; border: 2px solid var(--lit); box-shadow: 0 0 0 200vmax rgb(0 0 0 / .46); pointer-events: none; animation: pick .9s cubic-bezier(.65, 0, .35, 1) .15s backwards; }
  @keyframes pick { from { right: 100%; bottom: 100%; } }
  .frame i { position: absolute; width: 11px; height: 11px; margin: -6.5px; background: #fff; border: 2px solid var(--lit); border-radius: 50%; }
  .size { position: absolute; left: -2px; bottom: calc(100% + 11px); background: var(--bar); border: 1px solid var(--bar-line); color: var(--bar-ink); border-radius: 6px; font-size: .84rem; line-height: 1.4; padding: 3px 10px; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .size:empty { display: none; }
  /* The app's own toolbar as a picture: nothing in it can be clicked. All of it is in em, so that it also fits on a phone. */
  .drawing { position: relative; z-index: 1; display: flex; align-items: center; width: max-content; margin-top: 12px; margin-left: calc(min(100%, 790px) / 2); transform: translateX(-50%); padding: .35em; font-size: min(16px, calc((100vw - 40px) / 40.5)); background: var(--bar); color: var(--bar-ink); border: 1px solid var(--bar-line); border-radius: .8em; box-shadow: 0 4px 18px rgb(0 0 0 / .4); pointer-events: none; user-select: none; }
  .drawing span { display: flex; align-items: center; gap: .35em; height: 2.35em; padding: 0 .45em; border-radius: .56em; font-weight: 600; line-height: 1; }
  .drawing svg { flex: none; width: 1.375em; height: 1.375em; }
  .drawing .more::after { content: ""; width: .36em; height: .36em; margin: -.2em .15em 0; border: solid; border-width: 0 1.5px 1.5px 0; transform: rotate(45deg); }
  .drawing .redo { opacity: .4; }
  .drawing .copy { margin: 0 .3em; padding: 0 .75em; background: #0b7f73; color: #fff; }
  .drawing i { width: 1px; height: 1.5em; margin: 0 .35em; background: var(--bar-line); }
  .toolbar { position: relative; z-index: 3; display: flex; flex-wrap: wrap; align-items: center; gap: 3px; width: max-content; max-width: 100%; margin-top: 16px; padding: 6px; background: var(--bar); border: 1px solid var(--bar-line); border-radius: 13px; box-shadow: 0 4px 18px rgb(0 0 0 / .4); }
  .toolbar a:hover { background: var(--bar-hover); }
  .toolbar a { display: flex; align-items: center; gap: 9px; color: var(--bar-ink); text-decoration: none; font-weight: 600; padding: 9px 16px; border-radius: 9px; white-space: nowrap; }
  .toolbar .main { background: #0b7f73; color: #fff; }
  .toolbar .main:hover { background: #0a7469; }
  .toolbar svg { display: block; width: 22px; height: 22px; }
  /* In the header of a phone there is no room for the download. */
  @media (min-width: 481px) { .hero .toolbar { display: none; } }

  /* ---- the whole video */
  .film { position: relative; z-index: 2; margin-top: calc(-1 * clamp(84px, 11vw, 160px)); }
  .film video { display: block; width: 100%; height: auto; aspect-ratio: 16 / 9; background: #0f1519; border-radius: clamp(8px, 1.4vw, 18px); box-shadow: 0 30px 60px -24px rgb(6 26 34 / .55); }
  .chapters { display: flex; flex-wrap: wrap; gap: 4px clamp(14px, 2vw, 28px); margin: 20px 0 0; padding: 0; list-style: none; }
  .chapters a { display: block; padding: 8px 0; color: var(--ink); text-decoration: none; }
  .chapters a:hover { color: var(--link); }
  .chapters b { font-weight: 600; color: var(--link); margin-right: 7px; font-variant-numeric: tabular-nums; }

  /* ---- a clip beside its text */
  .duo { display: grid; gap: clamp(28px, 4vw, 60px); align-items: center; }
  .clip { position: relative; margin: 0; }
  .clip video { display: block; width: 100%; height: auto; aspect-ratio: 16 / 9; border-radius: clamp(8px, 1.1vw, 14px); background: #35687a; box-shadow: 0 22px 44px -22px rgb(6 26 34 / .5); }
  .clip button { position: absolute; right: 10px; bottom: 10px; width: 44px; height: 44px; padding: 12px; border: 0; border-radius: 50%; background: rgb(18 24 28 / .74); color: #fff; cursor: pointer; }
  .clip button:hover { background: rgb(18 24 28 / .95); }
  .clip button svg { display: block; width: 20px; height: 20px; }
  .clip button svg:last-child, .clip.still button svg:first-child { display: none; } .clip.still button svg:last-child { display: block; }

  .ways { list-style: none; margin: 30px 0 0; padding: 0; }
  .ways li { display: grid; grid-template-columns: 1fr auto; gap: 1px 20px; padding: 13px 0; border-top: 1px solid var(--line); }
  .ways p { color: var(--soft); grid-column: 1; }
  .ways span { grid-area: 1 / 2 / 3; align-self: center; }

  .field { background: var(--field); color: var(--on-field); }
  .field h2 + p { color: inherit; }
  .field kbd { border-color: var(--field-line); }
  .tools { list-style: none; margin: 30px 0 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 215px), 1fr)); gap: 10px 22px; }
  .tools li { display: flex; align-items: center; gap: 11px; font-weight: 600; line-height: 1.3; }
  .tools li > svg { flex: none; width: 42px; height: 42px; padding: 10px; border-radius: 10px; background: var(--bar); color: var(--bar-ink); }
  .tools kbd { margin-left: auto; }
  .note { margin-top: 28px; }

  .three { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 280px), 1fr)); gap: 30px clamp(28px, 4vw, 56px); margin: 0; }
  h2 + p + .three { margin-top: 40px; }
  .three dt { font: 600 1.2rem/1.35 var(--head); }
  .three dd { margin: 6px 0 0; color: var(--soft); max-width: 46ch; }
  .three dt kbd { margin-left: 8px; font-size: .78rem; }

  .night { background: var(--night); color: #edf3f4; --soft: #a9b9bf; --line: #2e393f; --chip: #232b31; --ink: #edf3f4; --link: #4fdccb; }
  .night h2::before { content: ""; display: inline-block; width: .52em; height: .52em; margin-right: .36em; border-radius: 50%; background: var(--red); vertical-align: .06em; }
  .night .clip { margin: clamp(32px, 4vw, 52px) 0; }

  .figures { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 250px), 1fr)); gap: 36px 32px; margin: 44px 0 0; }
  .figures div { display: flex; flex-direction: column; }
  .figures dt { order: 1; font-weight: 600; margin-top: 10px; }
  .figures dd { margin: 0; color: var(--soft); order: 2; }
  .figures dd:first-of-type { order: 0; font: 600 clamp(3rem, 5.6vw, 4.5rem)/1 var(--head); letter-spacing: -.045em; color: var(--link); white-space: nowrap; }
  .figures + p { margin-top: 36px; color: var(--soft); }

  .keys { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 400px), 1fr)); gap: 40px clamp(32px, 6vw, 88px); margin-top: 40px; align-items: start; }
  table { border-collapse: collapse; width: 100%; }
  caption { text-align: left; font: 600 1.2rem/1.35 var(--head); padding-bottom: 12px; }
  th, td { text-align: left; vertical-align: middle; padding: 11px 16px 11px 0; border-top: 1px solid var(--line); font-weight: 400; }
  td { padding-right: 0; text-align: right; }

  .ask { margin-top: 32px; }
  details { border-top: 1px solid var(--line); }
  details:last-child { border-bottom: 1px solid var(--line); }
  summary { cursor: pointer; list-style: none; display: flex; justify-content: space-between; gap: 20px; padding: 17px 0; font: 600 1.125rem/1.4 var(--head); }
  summary::-webkit-details-marker { display: none; }
  summary::after { content: ""; flex: none; width: 9px; height: 9px; margin: 6px 6px 0; border: solid var(--link); border-width: 0 2px 2px 0; transform: rotate(45deg); }
  details[open] summary::after { transform: translateY(5px) rotate(225deg); }
  .get, .get:last-child { position: relative; border: 0; }
  .get summary { align-items: center; gap: 10px; padding: 8px 14px; border-radius: 9px; background: #0b7f73; color: #fff; font: 600 1rem/1.4 var(--head); white-space: nowrap; }
  .get summary:hover { background: #0a7469; }
  .get summary::after { width: 7px; height: 7px; margin: -4px 1px 0; border-color: #fff; }
  .get summary svg { width: 22px; height: 22px; }
  .get[open] summary::after { transform: translateY(3px) rotate(225deg); }
  .get div { position: absolute; right: 0; top: calc(100% + 8px); min-width: max(100%, 170px); padding: 6px; background: var(--bar); border: 1px solid var(--bar-line); border-radius: 12px; box-shadow: 0 8px 26px rgb(0 0 0 / .5); }
  .get div a { display: block; padding: 10px 14px; border-radius: 8px; font-weight: 600; }
  /* On a phone the list opens inside the toolbar, for the video lies over the page right below it. */
  .toolbar .get div { position: static; display: flex; gap: 6px; margin-top: 6px; padding: 0; border: 0; box-shadow: none; }
  .toolbar .get div a { text-align: center; }
  .get div a:hover { background: var(--bar-hover); color: #fff; }
  details p { padding: 0 40px 22px 0; color: var(--soft); max-width: 72ch; }

  /* One click selects the whole command. */
  .brew { max-width: none; margin-top: 18px; }
  .brew code { display: inline-block; max-width: 100%; margin: 4px 0 0 6px; padding: 7px 14px; background: var(--bar); color: var(--bar-ink); border-radius: 8px; font: .92rem/1.5 ui-monospace, Menlo, Consolas, monospace; overflow-wrap: anywhere; user-select: all; }
  @media (max-width: 640px) { .brew code { margin-left: 0; } }

  .source { border-top: 1px solid var(--line); }
  pre { margin: 0; background: var(--bar); color: var(--bar-ink); border-radius: 12px; padding: 22px 24px; overflow-x: auto; font: .95rem/1.75 "Cascadia Mono", Consolas, monospace; }

  .last { position: relative; isolation: isolate; overflow: hidden; color: #fff; background: #0d2d3a; padding: clamp(80px, 11vw, 150px) 0 clamp(120px, 15vw, 210px); }
  .last h2 { max-width: 15em; font-size: clamp(2.1rem, 4.7vw, 3.4rem); }
  .last h2 + p { color: #fff; }
  /* The sun would lie behind the text. */
  /* Lower on a wide page, which shows less of the sky: clear of the header. */
  .hero .land circle { transform: translate(40px, max(110px, 32vw - 330px)); }
  @media (max-width: 859px) { .hero .land circle { display: none; } }
  @media (max-width: 999px) { .last .land circle { display: none; } }
  .last .toolbar { margin-top: 28px; gap: 6px; }
  .last .count { margin-top: 18px; color: #fff; }
  footer { background: #0d2d3a; padding: 18px 0 30px; color: #c9d8dc; }
  footer .wrap { display: flex; flex-wrap: wrap; gap: 4px 26px; align-items: center; }
  footer a { color: #fff; padding: 6px 0; } footer span { margin-right: auto; padding: 6px 0; }

  @media (min-width: 940px) {
    .duo { grid-template-columns: minmax(0, 5fr) minmax(0, 7fr); } .duo.flip { grid-template-columns: minmax(0, 7fr) minmax(0, 5fr); } .duo.flip > :first-child { order: 1; }
  }
  @media (max-width: 939px) { .top .nav { display: none; } }
  /* On a phone, what to download has a row for itself, and the others share the next one. */
  @media (max-width: 540px) {
    .toolbar { width: 100%; gap: 6px; }
    .toolbar a { flex: 1 1 auto; justify-content: center; min-height: 46px; padding: 8px 10px; background: var(--bar-hover); }
    .toolbar .main { flex-basis: 100%; }
    .toolbar .get { flex: 1 1 auto; } .toolbar .get summary { justify-content: center; min-height: 46px; }
  }
  @media (max-width: 480px) { .top nav { display: none; } .top .tongues a { padding: 6px 9px; } details p { padding-right: 0; } }
  @media (max-width: 350px) { .top .brand { font-size: 1.08rem; gap: 8px; } .top .tongues a { padding: 6px 7px; font-size: .88rem; } }
  @media (prefers-reduced-motion: reduce) { html { scroll-behavior: auto; } .frame { animation: none; } }
</style>
<noscript><style>.clip button { display: none; }</style></noscript>
</head>
<body>
<header class="wrap top">
    <a class="brand" href="#top"><img src="${LOGO}" width="34" height="34" alt="">SnapLite</a>
    <nav aria-label="${t('Main', 'Chính')}">
      <a class="nav" href="#capture">${t('Capture', 'Chụp ảnh')}</a><a class="nav" href="#record">${t('Record', 'Quay video')}</a><a class="nav" href="#shortcuts">${t('Shortcuts', 'Phím tắt')}</a><a class="nav" href="#questions">${t('Questions', 'Hỏi đáp')}</a><a class="nav" href="${REPO}">GitHub</a>
      <details class="get"><summary>${t('Download', 'Tải về')}</summary><div><a href="#windows">Windows</a><a href="#macos">macOS</a><a href="#linux">Linux</a></div></details>
    </nav>
    <div class="tongues"><a href="${vi ? '../' : './'}" lang="en" hreflang="en"${vi ? '' : ' aria-current="true"'}>English</a><a href="${vi ? './' : 'vi/'}" lang="vi" hreflang="vi"${vi ? ' aria-current="true"' : ''}>Tiếng Việt</a></div>
</header>

<main>
<div class="hero" id="top">
  ${LAND}
  <div class="wrap stage">
    <div class="words">
      <h1>${t('Capture, mark up and record your screen with one app of 1 to 2 MB', 'Chụp, vẽ chú thích và quay màn hình chỉ với một tệp 1 đến 2 MB')}</h1>
      <p>${t('SnapLite waits next to the clock and opens when you press Print Screen, or <kbd>⇧⌘2</kbd> on a Mac. It is free and open source, and your pictures and videos stay on your computer.', 'SnapLite nằm chờ cạnh đồng hồ và mở ra khi bạn nhấn Print Screen, trên Mac là <kbd>⇧⌘2</kbd>. Miễn phí, mã nguồn mở, ảnh và video chỉ nằm trên máy của bạn.')}</p>
      <div class="frame" aria-hidden="true"><span class="size"></span>${[0, 50, 100].flatMap(x => [0, 50, 100].map(y => x === 50 && y === 50 ? '' : `<i style="left:${x}%;top:${y}%"></i>`)).join('')}</div>
    </div>
    <div class="drawing" aria-hidden="true">${['marker more', 'line more', 'step more', 'text', 'pixelate', '', 'color', 'undo', 'redo', '', 'scroll', 'pin', 'download', 'copy', 'close'].map(name => {
      const [icon, more] = name.split(' ');
      return icon ? `<span class="${icon}${more ? ' more' : ''}">${ICON[icon]}${icon === 'copy' ? 'Copy' : ''}</span>` : '<i></i>';
    }).join('')}</div>
    <div class="toolbar">
      <details class="get"><summary>${ICON.download}${t('Download', 'Tải về')}</summary><div><a href="#windows">Windows</a><a href="#macos">macOS</a><a href="#linux">Linux</a></div></details>
    </div>
  </div>
</div>

<div class="wrap film">
  <video id="film" controls playsinline preload="none" poster="${base}media/poster-${lang}.jpg" width="1920" height="1080" aria-label="${t('SnapLite demo, with music and no speech', 'Video giới thiệu SnapLite, có nhạc nền, không có lời')}">
    <source src="${base}media/demo-${lang}.mp4" type="video/mp4">
    <a href="${base}media/demo-${lang}.mp4">${t('Download the demo video', 'Tải video giới thiệu')}</a>
  </video>
  <ul class="chapters" aria-label="${t('Chapters of the video', 'Các phần của video')}">
    ${[['open', t('Open it', 'Mở lên')], ['choose', t('Choose an area', 'Chọn vùng')], ['draw', t('Draw on it', 'Vẽ lên ảnh')], ['share', t('Paste and save', 'Dán và lưu')], ['long', t('A long picture', 'Chụp ảnh dài')], ['pin', t('Pin it', 'Ghim ảnh')], ['later', t('Capture a menu', 'Chụp menu')], ['record', t('Record', 'Quay video')], ['settings', t('Settings', 'Cài đặt')]].map(([id, label]) => `<li><a href="${base}media/demo-${lang}.mp4#t=${CHAPTERS[id]}" data-at="${CHAPTERS[id]}"><b>${clock(CHAPTERS[id])}</b><span>${label}</span></a></li>`).join('\n    ')}
  </ul>
</div>

<section id="capture"><div class="wrap duo">
  <div>
    <h2>${t('Point at it, and it is selected', 'Trỏ vào là chọn được ngay')}</h2>
    <p>${t('SnapLite knows where the parts of an app are: a side bar, a chart, a toolbar, the document. No more careful dragging along the edges.', 'SnapLite biết từng phần của ứng dụng nằm ở đâu: thanh bên, biểu đồ, thanh công cụ, tài liệu. Không còn phải canh từng mép khi kéo chọn.')}</p>
    <ul class="ways">
      ${ways.map(([h, p, k]) => `<li><h3>${h}</h3><p>${p}</p>${k ? `<span>${kbd(k)}</span>` : ''}</li>`).join('\n      ')}
    </ul>
  </div>
  <div>${clip('choose', t('Parts of an app light up under the mouse, then an area is dragged', 'Các phần của ứng dụng sáng lên dưới con trỏ, rồi một vùng được kéo chọn'))}</div>
</div></section>

<section class="field" id="draw"><div class="wrap duo flip">
  <div>
    <h2>${t('Eleven tools, one key each', 'Mười một công cụ, mỗi công cụ một phím')}</h2>
    <p>${t('They sit in the bar at the selection, with twelve colors. Turn the wheel for the line width, hold <kbd>Shift</kbd> for 45° lines, squares and circles.', 'Tất cả nằm trên thanh ngay cạnh vùng chọn, cùng mười hai màu. Lăn chuột để đổi độ dày nét, giữ <kbd>Shift</kbd> để đường thẳng và mũi tên nằm ngang, dọc hoặc chéo 45°, và để có hình vuông, hình tròn.')}</p>
    <ul class="tools">
      ${tools.map(([id, label, key]) => `<li>${ICON[id]}${label}<kbd>${key}</kbd></li>`).join('\n      ')}
    </ul>
  </div>
  <div>${clip('draw', t('A chart gets a box, an arrow, a note, numbers and pixelated addresses, and is pasted into a message', 'Biểu đồ được vẽ khung, mũi tên, ghi chú, đánh số, làm mờ địa chỉ email rồi dán vào tin nhắn'))}</div>
</div></section>

<section id="share"><div class="wrap">
  <div class="duo">
    <div>
      <h2>${t('Send it, keep it, or leave it in view', 'Gửi đi, lưu lại, hoặc để ngay trước mắt')}</h2>
      <p>${t('A pinned picture stays on top of every window while you write, compare or type off a number.', 'Ảnh đã ghim luôn nằm trên mọi cửa sổ trong lúc bạn viết, đối chiếu hay chép lại số liệu.')}</p>
    </div>
    <div>${clip('pin', t('A captured chart is pinned, moved, made smaller and see-through while a message is written below it', 'Biểu đồ vừa chụp được ghim, dời đi, thu nhỏ và làm trong suốt trong lúc viết tin nhắn bên dưới'))}</div>
  </div>
  <dl class="three" style="margin-top:clamp(36px,5vw,64px)">
    <div><dt>${t('Copy', 'Copy')} ${kbd('Ctrl+C')}</dt><dd>${t('Then paste it into a chat, an email or a document.', 'Rồi dán vào khung chat, email hoặc tài liệu.')}</dd></div>
    <div><dt>${t('Save', 'Lưu')} ${kbd('Ctrl+S')}</dt><dd>${t('As PNG or JPG, in the folder you choose. <kbd>Shift+PrtSc</kbd> saves and copies the full screen: of several, the one you click.', 'Thành PNG hoặc JPG, trong thư mục bạn chọn. <kbd>Shift+PrtSc</kbd> lưu và copy toàn màn hình: có nhiều màn hình thì bạn bấm vào màn hình cần chụp.')}</dd></div>
    <div><dt>${t('Pin', 'Ghim')} ${kbd('Ctrl+P')}</dt><dd>${t('Drag it, turn the wheel to zoom, <kbd>Ctrl</kbd> with the wheel to see through it, double-click to close it.', 'Kéo để dời, lăn chuột để phóng to thu nhỏ, giữ <kbd>Ctrl</kbd> và lăn để nhìn xuyên qua, bấm đúp để đóng.')}</dd></div>
  </dl>
</div></section>

<section class="night" id="record"><div class="wrap">
  <h2>${t('Record the screen the same way', 'Quay màn hình cũng dễ như chụp')}</h2>
  <p>${t('Press <kbd>Ctrl+PrtSc</kbd>, choose an area, and set what goes into the video right there. The bar and the countdown stay out of it.', 'Nhấn <kbd>Ctrl+PrtSc</kbd>, chọn vùng, rồi chỉnh ngay tại chỗ những gì sẽ có trong video. Thanh điều khiển và đếm ngược không lọt vào video.')}</p>
  ${clip('record', t('An area is chosen, the options are set, a countdown runs, clicks on a chart are recorded, and the finished video plays', 'Chọn vùng, chỉnh các tùy chọn, đếm ngược, quay các cú bấm trên biểu đồ, rồi mở video vừa quay'))}
  <dl class="three">
    ${recording.map(([h, p]) => `<div><dt>${h}</dt><dd>${p}</dd></div>`).join('\n    ')}
  </dl>
</div></section>

<section id="light"><div class="wrap">
  <h2>${t('You will not notice it is running', 'Chạy mà như không chạy')}</h2>
  <dl class="figures">
    ${figures.map(([n, h, p]) => `<div><dt>${h}</dt><dd>${n}</dd><dd>${p}</dd></div>`).join('\n    ')}
  </dl>
  <p>${t(`It is written in Rust, compiled to native code, and built on what Windows, macOS and Linux desktops already have, with only a few small libraries inside. How the numbers were measured is in <a href="${REPO}/blob/master/PLAN.md#numbers">the design notes</a>.`, `Viết bằng Rust, biên dịch thẳng ra mã máy, dựa trên những gì Windows, macOS và các desktop Linux có sẵn, chỉ thêm vài thư viện nhỏ nằm ngay trong chương trình. Cách đo các con số nằm trong <a href="${REPO}/blob/master/PLAN.md#numbers">ghi chú thiết kế</a> (tiếng Anh).`)}</p>
</div></section>

<section id="windows" style="padding-top:0"><div class="wrap">
  <h2>${t('On Windows', 'Trên Windows')}</h2>
  <p>${t('For 64-bit Windows 10 and 11. It is one exe file: nothing gets installed.', 'Cho Windows 10 và 11 bản 64-bit. Chỉ có một tệp exe, không cần cài đặt.')}</p>
  <dl class="three">
    ${windows.map(([h, p]) => `<div><dt>${h}</dt><dd>${p}</dd></div>`).join('\n    ')}
  </dl>
  <p class="note">${t('Tested on Windows 11 with one monitor. Windows 10, and several monitors with different scaling, have not been tested yet.', 'Đã thử trên Windows 11 với một màn hình. Windows 10 và nhiều màn hình có mức thu phóng (Scale) khác nhau thì chưa được thử.')}</p>
  <div class="toolbar"><a class="main" href="${LATEST}">${ICON.download}${t('Download for Windows', 'Tải bản Windows')}</a><a href="${t(`${REPO}#install`, `${REPO}/blob/master/README.vi.md#cài-đặt`)}">${t('How to install it', 'Cách cài')}</a></div>
</div></section>

<section id="macos" style="padding-top:0"><div class="wrap">
  <h2>${t('On macOS', 'Trên macOS')}</h2>
  <p>${t('For macOS 15 or later on Apple silicon. It does everything that it does on Windows, with shortcuts that a Mac keyboard has.', 'Cho macOS 15 trở lên trên máy dùng chip Apple. Làm được mọi việc như trên Windows, với phím tắt hợp với bàn phím Mac.')}</p>
  <div class="keys">
    <table><caption>${t('Shortcuts on the Mac', 'Phím tắt trên Mac')}</caption><tbody>${macKeys.map(([a, b]) => `<tr><th scope="row">${a}</th><td>${kbd(b)}</td></tr>`).join('')}</tbody></table>
    <dl class="three">
      ${mac.map(([h, p]) => `<div><dt>${h}</dt><dd>${p}</dd></div>`).join('\n      ')}
    </dl>
  </div>
  <p class="note">${t('Everywhere else on this page, <kbd>⌘</kbd> takes the place of <kbd>Ctrl</kbd>. A video shows one display. Tested on one Mac with macOS 27 and two displays; older versions have not been tested yet.', 'Ở những chỗ khác trên trang này, <kbd>⌘</kbd> thay cho <kbd>Ctrl</kbd>. Mỗi video chỉ quay một màn hình. Đã thử trên một máy Mac chạy macOS 27 với hai màn hình, chưa thử trên các bản cũ hơn.')}</p>
  <div class="toolbar"><a class="main" href="${LATEST}">${ICON.download}${t('Download for macOS', 'Tải bản macOS')}</a><a href="${t(`${REPO}#macos`, `${REPO}/blob/master/README.vi.md#macos`)}">${t('How to install it', 'Cách cài')}</a></div>
  <p class="brew">${t(`Or with <a href="${TAP}">Homebrew</a>:`, `Hoặc cài bằng <a href="${TAP}">Homebrew</a>:`)} <code>brew install --cask nhutruong-struct/tap/snaplite</code></p>
</div></section>

<section id="linux" style="padding-top:0"><div class="wrap">
  <h2>${t('On Linux', 'Trên Linux')}</h2>
  <p>${t('For 64-bit desktops: a .deb for Ubuntu and Debian, an .rpm for Fedora, and an archive for all others. How you select depends on what your desktop allows.', 'Cho máy 64-bit: tệp .deb cho Ubuntu và Debian, .rpm cho Fedora, và tệp nén cho các hệ khác. Cách chọn vùng tùy vào những gì desktop cho phép.')}</p>
  <dl class="three">
    ${desktops.map(([h, p]) => `<div><dt>${h}</dt><dd>${p}</dd></div>`).join('\n    ')}
  </dl>
  <p class="note">${t('Browsers do not tell about their parts on Linux, so their whole window is selected. On Wayland, clicks cannot be marked in videos. Tested on Ubuntu 24.04 in a container, not on a real computer yet.', 'Trên Linux, trình duyệt không cho biết các phần bên trong nên SnapLite chọn cả cửa sổ. Trên Wayland, video không đánh dấu được cú bấm chuột. Đã thử trên Ubuntu 24.04 trong container, chưa thử trên máy thật.')}</p>
  <div class="toolbar"><a class="main" href="${LATEST}">${ICON.download}${t('Download for Linux', 'Tải bản Linux')}</a><a href="${t(`${REPO}#linux`, `${REPO}/blob/master/README.vi.md#linux`)}">${t('How to install it', 'Cách cài')}</a></div>
</div></section>

<section id="shortcuts" style="padding-top:0"><div class="wrap">
  <h2>${t('Shortcuts', 'Phím tắt')}</h2>
  <p>${t('Those that work everywhere can be changed in the settings. <a href="#macos">On a Mac</a> they are others.', 'Các phím dùng được ở bất cứ đâu đều đổi được trong Cài đặt. <a href="#macos">Trên Mac</a> là các phím khác.')}</p>
  <div class="keys">
    ${shortcuts.map(([name, rows]) => `<table><caption>${name}</caption><tbody>${rows.map(([a, b]) => `<tr><th scope="row">${a}</th><td>${b}</td></tr>`).join('')}</tbody></table>`).join('\n    ')}
  </div>
</div></section>

<section id="questions" style="padding-top:0"><div class="wrap">
  <h2>${t('Questions', 'Hỏi đáp')}</h2>
  <div class="ask">
    ${questions.map(([q, a], i) => `<details${i === 0 ? ' open' : ''}><summary>${q}</summary><p>${a}</p></details>`).join('\n    ')}
  </div>
</div></section>

<section class="source" id="build"><div class="wrap duo">
  <div>
    <h2>${t('Read it, change it, build it', 'Đọc, sửa và tự build')}</h2>
    <p>${t(`All of it is on <a href="${REPO}">GitHub</a> under the MIT license. On Windows you need Rust and Visual Studio with the C++ build tools; on macOS, Rust and Xcode; on Linux, Rust, gcc and Python. Bug reports and pull requests are welcome.`, `Toàn bộ mã nguồn nằm trên <a href="${REPO}">GitHub</a> theo giấy phép MIT. Trên Windows, bạn cần Rust và Visual Studio có bộ công cụ build C++; trên macOS là Rust và Xcode; trên Linux là Rust, gcc và Python. Rất hoan nghênh báo lỗi và pull request.`)}</p>
  </div>
  <pre tabindex="0"><code>git clone ${REPO}.git
cd snap-lite

# Windows
.\\build.ps1 -Test

# macOS
tools/macos/run.sh

# Linux
python3 tools/linux-packages.py</code></pre>
</div></section>

<div class="last">
  ${LAND.replaceAll('id="sky"', 'id="sky2"').replaceAll('id="far"', 'id="far2"').replaceAll('#sky)', '#sky2)').replaceAll('#far)', '#far2)')}
  <div class="wrap">
    <h2>${t('Try it on your next screenshot', 'Thử ngay trong lần chụp màn hình tới')}</h2>
    <p>${t('On Windows, download the exe, open it and press Print Screen: nothing gets installed. On a Mac, drag the app onto Applications, open it and press <kbd>⇧⌘2</kbd>. On Linux, install the package and open SnapLite from the menu.', 'Trên Windows, tải tệp exe, mở lên và nhấn Print Screen, không có gì được cài vào máy. Trên Mac, kéo ứng dụng vào Applications, mở lên và nhấn <kbd>⇧⌘2</kbd>. Trên Linux, cài gói rồi mở SnapLite từ menu ứng dụng.')}</p>
    <div class="toolbar every">${['Windows', 'macOS', 'Linux'].map(system => `<a class="main" href="${LATEST}">${ICON.download}${t('Download for', 'Tải bản')} ${system}</a>`).join('')}</div>
    <p class="count" hidden>${t('<b></b> downloads so far', 'Đã có <b></b> lượt tải')}</p>
  </div>
</div>
</main>

<footer><div class="wrap">
    <span>${t('Free and open source,', 'Miễn phí, mã nguồn mở,')} <a href="${REPO}/blob/master/LICENSE">${t('MIT license', 'giấy phép MIT')}</a></span>
    <a href="${REPO}/releases">${t('All versions', 'Mọi phiên bản')}</a>
    <a href="${REPO}/issues">${t('Report a problem', 'Báo lỗi')}</a>
    <a href="${vi ? '../' : 'vi/'}" lang="${vi ? 'en' : 'vi'}" hreflang="${vi ? 'en' : 'vi'}">${vi ? 'English' : 'Tiếng Việt'}</a>
</div></footer>

<script>
// The list of downloads closes as a menu does: with a choice, a click elsewhere, or Esc.
{
  const lists = [...document.querySelectorAll('.get')];
  addEventListener('pointerdown', e => { for (const l of lists) if (!l.contains(e.target)) l.open = false; });
  addEventListener('keydown', e => { for (const l of lists) if (e.key === 'Escape' && l.open) { l.open = false; l.firstElementChild.focus(); } });
  for (const l of lists) {
    l.lastElementChild.addEventListener('click', () => { l.open = false; });
    l.addEventListener('focusout', e => { if (e.relatedTarget && !l.contains(e.relatedTarget)) l.open = false; });
  }
}
// The label at the frame of the first screen tells its size, as in the app.
{
  const words = document.querySelector('.words'), size = words.querySelector('.size');
  new ResizeObserver(() => { size.textContent = words.offsetWidth + ' × ' + words.offsetHeight; }).observe(words);
}
// The number of downloads is asked for when the end of the page comes near. Without an answer there is no line about it.
{
  const count = document.querySelector('.count');
  new IntersectionObserver(async ([last], seen) => {
    if (!last.isIntersecting) return;
    seen.disconnect();
    try {
      const { message } = await (await fetch('${DOWNLOADS}')).json();
      if (!/^[1-9][\\d.]*[kMG]?$/.test(message)) return;
      count.querySelector('b').textContent = message${vi ? ".replace('.', ',')" : ''};
      count.hidden = false;
    } catch { }
  }, { rootMargin: '400px' }).observe(count.parentNode);
}
// Chapters go to their place in the video on this page.
{
  const film = document.getElementById('film');
  for (const a of document.querySelectorAll('.chapters a')) a.addEventListener('click', e => {
    e.preventDefault();
    const go = () => { film.currentTime = +a.dataset.at; film.play(); };
    if (film.readyState) go(); else { film.addEventListener('loadedmetadata', go, { once: true }); film.load(); }
    film.scrollIntoView({ block: 'nearest' });
  });
}
// Clips play while they can be seen, unless the visitor stopped them or prefers less motion.
{
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches, names = [${JSON.stringify(t('Pause the clip', 'Dừng đoạn phim'))}, ${JSON.stringify(t('Play the clip', 'Phát đoạn phim'))}];
  const show = (clip, stopped) => { clip.classList.toggle('still', stopped); clip.querySelector('button').setAttribute('aria-label', names[+stopped]); };
  const seen = new IntersectionObserver(list => { for (const { target: v, isIntersecting } of list) if (!isIntersecting) v.pause(); else if (!v.parentNode.classList.contains('still')) v.play().catch(e => { if (e.name === 'NotAllowedError') show(v.parentNode, true); }); }, { threshold: .3 });
  for (const clip of document.querySelectorAll('.clip')) {
    const v = clip.querySelector('video');
    show(clip, still);
    clip.querySelector('button').addEventListener('click', () => { const stop = !clip.classList.contains('still'); show(clip, stop); if (stop) v.pause(); else v.play(); });
    seen.observe(v);
  }
}
</script>
</body>
</html>
`;
}

for (const lang of ['en', 'vi']) {
  const folder = lang === 'vi' ? join(docs, 'vi') : docs;
  if (!existsSync(folder)) mkdirSync(folder);
  writeFileSync(join(folder, 'index.html'), page(lang));
  console.log(`Wrote ${join(folder, 'index.html')}`);
}
