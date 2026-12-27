<div align="center">

<img src="docs/icon.svg" width="96" height="96" alt="">

# SnapLite

**Chụp, vẽ chú thích và quay màn hình trên Windows, macOS và Linux, chỉ với một tệp 1 đến 2 MB**

[English](README.md) · Tiếng Việt

[![Bản mới nhất](https://img.shields.io/github/v/release/nhutruong-struct/snap-lite?label=release&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases/latest)
[![Lượt tải](https://img.shields.io/github/downloads/nhutruong-struct/snap-lite/total?label=downloads&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases)
[![Giấy phép: MIT](https://img.shields.io/badge/license-MIT-14b8a6)](LICENSE)
![Nền tảng: Windows, macOS và Linux](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-33414b)
![Rust](https://img.shields.io/badge/Rust-native-33414b)

[Trang web](https://nhutruong-struct.github.io/snap-lite/vi/) ·
[Tải về](https://github.com/nhutruong-struct/snap-lite/releases/latest) ·
[Báo lỗi](https://github.com/nhutruong-struct/snap-lite/issues) ·
[Ghi chú thiết kế](PLAN.md) (tiếng Anh)

<a href="https://nhutruong-struct.github.io/snap-lite/vi/#film"><img src="docs/media/highlights-vi.webp" width="860" alt="Từng phần của ứng dụng sáng lên dưới con trỏ, biểu đồ được chụp rồi vẽ khung, mũi tên, ghi chú, đánh số và làm mờ địa chỉ email, sau đó ảnh được ghim và màn hình được quay lại."></a>

**[Xem video giới thiệu đầy đủ](https://nhutruong-struct.github.io/snap-lite/vi/#film)**

</div>

SnapLite chụp bất kỳ phần nào của màn hình, cho bạn vẽ lên ảnh, rồi copy, lưu hoặc ghim lại. Nó cũng quay màn hình thành MP4 hoặc GIF. Các tính năng hằng ngày của Lightshot gói trong một tệp, và ảnh của bạn không bao giờ bị gửi đi đâu. Trang này mô tả ứng dụng trên Windows; mục [macOS](#macos) và [Linux](#linux) nói những điểm khác.

## Mục lục

- [Tính năng](#tính-năng)
- [Cài đặt](#cài-đặt)
- [macOS](#macos)
- [Linux](#linux)
- [Cách dùng](#cách-dùng)
- [Quay màn hình](#quay-màn-hình)
- [Tùy chỉnh](#tùy-chỉnh)
- [Hiệu năng](#hiệu-năng)
- [Nên biết](#nên-biết)
- [Build từ mã nguồn](#build-từ-mã-nguồn)
- [Đóng góp](#đóng-góp)
- [Giấy phép](#giấy-phép)

## Tính năng

- **Chụp đúng thứ bạn cần.** Một vùng, một phần của ứng dụng, cả cửa sổ, lại đúng vùng lần trước, hoặc toàn màn hình có hay không có thanh tác vụ. Kính lúp cho thấy chính xác từng pixel và mã màu của nó, hai đường nét đứt chạy hết màn hình giúp gióng cho thẳng.
- **Chụp ảnh dài.** Cuộn một trang web, một đoạn chat hay một tài liệu, SnapLite ghép những gì đi qua thành một ảnh. Dùng được với mọi ứng dụng.
- **Vẽ lên ảnh.** Bút vẽ, đường thẳng, mũi tên, khung chữ nhật, khung tròn, tô sáng, chữ, dấu tick xanh, dấu X đỏ, đánh số bước và làm mờ, có hoàn tác và làm lại.
- **Copy, lưu hoặc ghim.** Copy vào clipboard, lưu thành PNG hoặc JPG, hoặc ghim ảnh lên màn hình trong lúc làm việc.
- **Quay màn hình.** Thành MP4 ở 30 hoặc 60 fps, kèm âm thanh máy tính và micro, hoặc thành ảnh động GIF. Có đếm ngược, tạm dừng, vòng tròn hoặc tiếng cho mỗi cú bấm chuột.
- **Ngày giờ, nếu bạn muốn.** Ở một trong sáu vị trí trên mỗi ảnh, và thành đồng hồ chạy trong mỗi video.
- **Watermark, nếu bạn muốn.** Một dòng chữ của bạn, mờ và nằm chéo khắp mỗi ảnh và video.
- **Nhỏ.** Trên Windows là tệp exe 1,3 MB, dùng 1,8 đến 5 MB bộ nhớ riêng và không tốn CPU trong lúc chờ. Trên macOS là ứng dụng khoảng 1,5 MB, trên Linux là chương trình 2,2 MB.
- **Riêng tư.** Không tải lên, không tài khoản. Chỉ dùng mạng khi bạn kiểm tra hoặc tải bản mới.
- **Mang theo được.** Để `settings.ini` cạnh tệp exe rồi mang cả hai đi.
- **Ba ngôn ngữ, sáng và tối.** Tiếng Việt (mặc định), tiếng Anh và tiếng Nhật. Cửa sổ cài đặt và menu đi theo giao diện của hệ thống, hoặc giao diện bạn chọn.

## Cài đặt

Dành cho Windows; với hệ khác, xem [macOS](#macos) và [Linux](#linux).

1. Tải `SnapLite-<phiên bản>-windows-x64.exe` từ [bản phát hành mới nhất](https://github.com/nhutruong-struct/snap-lite/releases/latest).
2. Đặt tệp vào một thư mục cố định rồi mở lên. Không phải cài gì vào máy: tệp này là toàn bộ ứng dụng.
3. Một cửa sổ hiện ra báo SnapLite đang chạy. Bạn đổi được sang English hoặc 日本語 ngay ở đó.
4. Nhấn `PrtSc` để bắt đầu chụp.

> [!NOTE]
> Tệp exe chưa có chữ ký số nên ở lần mở đầu tiên, Windows SmartScreen có thể chặn lại với dòng "Windows protected your PC". Bấm **More info** rồi **Run anyway**. Ghi chú phát hành có mã SHA256 của tệp để bạn đối chiếu trước.

**SnapLite nằm ở đâu?** Ứng dụng chờ sẵn dưới dạng biểu tượng cạnh đồng hồ. Windows 11 cất biểu tượng mới sau dấu `^`; kéo nó ra ngoài nếu bạn muốn luôn nhìn thấy. Bấm chuột phải vào biểu tượng để mở menu: mọi việc SnapLite làm được, thư mục ảnh, thư mục video và cài đặt đều ở đó. Mở lại tệp lần nữa thì cửa sổ luôn hiện ra. Khi mở cùng Windows, SnapLite không hiện cửa sổ nào.

**Cập nhật:** bấm **Kiểm tra bản mới** ở trang cuối của [Cài đặt](#cập-nhật). Nếu đang dùng bản trước 2.0.0, hãy mở tệp mới: ứng dụng hỏi bạn có muốn tắt bản đang chạy để dùng bản mới không. Các cài đặt của bạn được giữ nguyên. Nếu muốn chép đè lên tệp cũ (cần làm vậy khi bạn để `settings.ini` cạnh tệp exe), hãy bấm chuột phải vào biểu tượng và chọn **Thoát** trước: Windows không cho ghi đè tệp đang chạy.

**Gỡ bỏ:** trong Cài đặt, trang **Chung**, tắt **Mở cùng Windows** và **Lối tắt trên màn hình desktop**. Sau đó chọn **Thoát** trong menu của biểu tượng rồi xóa tệp exe. Cài đặt nằm trong thư mục `%APPDATA%\SnapLite`, bạn xóa luôn cũng được. Ảnh và video của bạn vẫn còn nguyên.

## macOS

Có từ bản 2.0.0, cho macOS 15 trở lên trên máy Apple silicon.

1. Tải `SnapLite-<phiên bản>-macos-arm64.dmg` từ [bản phát hành mới nhất](https://github.com/nhutruong-struct/snap-lite/releases/latest), mở ra rồi kéo SnapLite vào **Applications**.
2. Mở SnapLite từ đó. Ứng dụng chờ ở biểu tượng trên menu bar, không nằm trong Dock.
3. Cửa sổ hiện ra có nút để cấp quyền mà macOS đòi hỏi khi chụp màn hình. Bật SnapLite trong **System Settings > Privacy & Security > Screen & System Audio Recording**, rồi để macOS mở lại ứng dụng.

| Việc cần làm | Phím |
|---|---|
| Bắt đầu chụp | `⇧⌘2` |
| Chụp ngay toàn màn hình: vừa lưu vừa copy | `⇧⌘1` |
| Quay màn hình, hoặc dừng quay | `⌃⇧⌘2` |
| Tạm dừng, hoặc quay tiếp | `⌃⇧⌘1` |

Bàn phím Mac không có `PrtSc`, còn `⇧⌘3` đến `⇧⌘5` là của macOS. Bạn chọn được phím khác trong cài đặt. Ở mọi chỗ khác trong trang này, `⌘` thay cho `Ctrl`.

macOS hỏi các quyền sau, mỗi quyền một lần:

| Quyền | Dùng để | Nếu không có |
|---|---|---|
| Screen & System Audio Recording (ghi màn hình) | Chụp ảnh, quay video và thu tiếng của máy | Không chụp được gì. Khoảng mỗi tháng một lần, macOS hỏi lại có cho SnapLite dùng tiếp không; không tắt được câu hỏi này. |
| Accessibility (trợ năng) | Chọn một phần của ứng dụng | Chọn cả cửa sổ. Menu có một mục để xin quyền này. |
| Microphone (micro) | Video mà bạn bật micro | Video không có tiếng micro |
| Notifications (thông báo) | Báo ảnh đã lưu ở đâu | Ảnh vẫn được lưu |

- Các trình duyệt dựa trên Chromium như Chrome và Edge cần hai đến ba giây trong mỗi lần chụp thì các phần của trang mới sáng lên.
- Mỗi video quay một màn hình. Nếu vùng quay nằm trên hai màn hình, video lấy màn hình chứa phần lớn hơn, bỏ phần còn lại.
- Trong lúc quay, macOS hiện dấu hiệu riêng trên menu bar. Dừng ở đó thì video kết thúc và vẫn được giữ.
- Nếu một ứng dụng khác bắt đầu quay màn hình trong lúc SnapLite đang quay MP4, macOS có thể giao bộ mã hóa video cho ứng dụng đó. Khi ấy SnapLite dừng sau vài giây, giữ lại phần đã quay và cho biết lý do. Nếu ứng dụng kia quay trước, SnapLite vẫn quay được nhưng dùng nhiều bộ xử lý hơn.
- Video nằm trong `Movies/SnapLite`, ảnh trong `Pictures/SnapLite`, cài đặt trong `~/Library/Application Support/SnapLite/settings.ini`.
- Muốn gỡ, tắt **Mở khi đăng nhập** trong Cài đặt, chọn **Thoát** trong menu của biểu tượng, rồi chuyển SnapLite vào Trash.
- Đã thử trên một máy Mac chạy macOS 27 với hai màn hình. Các bản macOS cũ hơn và màn hình không phải Retina thì chưa được thử.

## Linux

Có từ bản 2.0.0, cho máy x64. Tải gói cho hệ điều hành của bạn từ [bản phát hành mới nhất](https://github.com/nhutruong-struct/snap-lite/releases/latest), rồi cài ngay tại thư mục chứa gói:

```sh
sudo apt install ./SnapLite-*-linux-x64.deb    # Ubuntu, Debian
sudo dnf install ./SnapLite-*-linux-x64.rpm    # Fedora
```

Các hệ khác dùng tệp nén. `install.sh` trong đó cài SnapLite riêng cho tài khoản của bạn, không cần quyền root; `install.sh --remove` gỡ ra. Sau đó mở SnapLite từ menu ứng dụng của desktop.

Gỡ gói đã cài: `sudo apt remove snaplite` hoặc `sudo dnf remove snaplite`. Cài đặt, ảnh và video của bạn vẫn còn nguyên.

| | X11 | KDE trên Wayland | GNOME trên Wayland |
|---|---|---|---|
| Chụp vùng hoặc toàn màn hình, vẽ, copy, lưu, ghim | ✔ | ✔ | ✔, lần đầu GNOME hỏi một câu |
| Bấm để chọn cả cửa sổ | ✔ | ✔ | – |
| Chọn một phần của ứng dụng | ứng dụng làm bằng GTK hoặc Qt | ứng dụng làm bằng GTK; bằng Qt thì cần bật một cài đặt | – |
| `PrtSc` và các phím tắt khác | ✔ | ✔ | sau khi bấm **Thêm phím** ở cửa sổ hiện ra đầu tiên |
| Chụp ảnh dài | ✔ | ✔ | – |
| Quay màn hình | ✔ | lần đầu hỏi quay màn hình nào | lần đầu hỏi quay màn hình nào |
| Vòng tròn hoặc tiếng cho mỗi cú bấm chuột trong video | ✔ | – | – |
| Con trỏ chuột trong ảnh chụp | ✔ | ✔ | – (trong video ✔) |

- GNOME trên Wayland không cho ứng dụng nào biết cửa sổ của ứng dụng khác nằm ở đâu, nên ở đó bạn kéo chuột để chọn vùng. GNOME cũng nháy màn hình hoặc hỏi lại ở mỗi lần chụp, nên không thể chụp liên tục nhiều lần mỗi giây để ghép ảnh dài. Ảnh GNOME đưa cho ứng dụng không bao giờ có con trỏ chuột, nên ở đó SnapLite không hiện lựa chọn chụp cả con trỏ; video thì vẫn có con trỏ.
- Trên GNOME với Wayland, cửa sổ hỏi nơi lưu ảnh và thư mục chứa video vừa quay mở ra phía sau các ảnh đang ghim (vốn luôn nằm trên) và khi đó chưa nhận bàn phím: bấm vào chúng. Với cửa sổ hỏi nơi lưu, nhấn phím tắt lần nữa cũng quay lại vùng chọn.
- Thanh nút của ảnh dài cũng nằm cạnh vùng chụp. Khi vùng đó là toàn màn hình, ảnh chỉ lấy tới chỗ thanh nút.
- Trên Linux, trình duyệt không cho biết các phần bên trong nó, nên SnapLite chọn cả cửa sổ. Trên Wayland, ứng dụng làm bằng Qt, tức phần lớn ứng dụng của KDE, chỉ cho biết khi hỗ trợ tiếp cận đang bật: `gsettings set org.gnome.desktop.interface toolkit-accessibility true`. Đổi thành `false` để tắt lại.
- Trên Wayland, SnapLite cần XWayland, thường có sẵn trong GNOME và KDE.
- Quay màn hình cần GStreamer, thường có sẵn trong desktop. Nếu máy không có bộ mã hóa H.264, video là tệp WebM thay vì MP4. Trên Ubuntu, bộ mã hóa này nằm trong `gstreamer1.0-plugins-ugly`; trên Fedora là `gstreamer1-plugin-openh264`. Video có đúng kích thước của vùng quay: vùng nhỏ không được phóng lên như trên Windows.
- Trên Wayland, không ứng dụng nào biết được cú bấm chuột trong cửa sổ của ứng dụng khác, nên ở đó SnapLite không hiện các lựa chọn về cú bấm chuột.
- Thanh nút nằm cạnh vùng đang quay. Khi quay toàn màn hình, thanh này được ẩn: dừng bằng phím tắt hoặc biểu tượng ở khay. GNOME chỉ hiện biểu tượng ở khay khi có tiện ích mở rộng, Ubuntu có sẵn.
- Nếu desktop không cho ứng dụng đặt phím tắt, bạn gán một phím tùy ý cho lệnh `snaplite --capture`. `snaplite --help` liệt kê các lệnh khác.
- Gõ tiếng Việt, tiếng Nhật và các bộ gõ khác được qua IBus và Fcitx.
- Cài đặt nằm trong `~/.config/SnapLite/settings.ini`.
- Đã thử trên Ubuntu 24.04 với X11, KDE Plasma 5.27 và GNOME 46 (GNOME với cả X11 lẫn Wayland, một và hai màn hình), đều trên màn hình ảo trong container. Máy thật, các desktop mới hơn như KDE Plasma 6, Fedora và bộ mã hóa của card đồ họa thì chưa được thử.

## Cách dùng

### Chọn phần cần chụp

Nhấn `PrtSc` hoặc bấm vào biểu tượng ở khay, rồi chọn một trong các cách sau:

| Muốn chụp | Làm thế này |
|---|---|
| Một vùng | Kéo chuột |
| Một phần của ứng dụng, như thanh bên, thanh công cụ hay phần tài liệu | Trỏ vào tới khi phần đó sáng lên rồi bấm. Lăn chuột lên để lấy phần lớn hơn, lăn xuống để lấy phần nhỏ hơn. |
| Cả cửa sổ ứng dụng | Trỏ vào cửa sổ rồi nhấn `A`, hoặc lăn chuột lên tới khi cả cửa sổ sáng rồi bấm |
| Toàn màn hình | Bấm **Toàn màn hình** ở phía trên, hoặc nhấn `F` |
| Toàn màn hình, không có thanh tác vụ | Bấm **Không TaskBar** ở phía trên (trên macOS là **Không Dock**, trên Linux là **Không thanh tác vụ**), hoặc nhấn `W` |
| Đúng vùng của lần trước, kể cả sau khi mở lại ứng dụng. Ảnh và video nhớ riêng | Bấm **Vùng trước** ở phía trên, hoặc nhấn `R` |
| Thứ dài hơn màn hình | Xem [chụp ảnh dài](#chụp-ảnh-dài) |
| Menu, tooltip hay thứ gì đóng lại khi bạn nhấn phím | Chọn **Chụp sau 5 giây** trong menu ở khay, rồi mở thứ cần chụp |

Trong lúc chọn, kính lúp cạnh con trỏ phóng to các pixel và cho biết mã màu của điểm ở giữa. Nhấn `C` để copy mã màu. Có thể tắt kính lúp trong Cài đặt.

Bấm chuột phải để quay lại và chọn thứ khác. Những gì đã vẽ vẫn nằm trong ảnh.

`Shift+PrtSc` chụp ngay toàn màn hình: ảnh được lưu thành tệp và có luôn trong clipboard để bạn dán. Có gồm thanh tác vụ hay không là một tùy chọn trong Cài đặt, và menu ở khay có cả hai lựa chọn.

### Chụp ảnh dài

1. Chọn phần cuộn được, nếu có thể thì bỏ ra ngoài những gì đứng yên xung quanh nó.
2. Bấm biểu tượng trang giấy có mũi tên trên thanh công cụ, hoặc nhấn `S`. Màn hình chọn vùng đóng lại, một thanh nhỏ hiện ra cạnh vùng chụp.
3. Cuộn như bình thường, lên hay xuống đều được. Thanh nhỏ cho biết ảnh đã dài bao nhiêu. Nếu thanh báo cuộn nhanh quá, cuộn ngược lại một chút tới khi ảnh dài tiếp.
4. Bấm **Copy** hoặc **Lưu**, hoặc nhấn `PrtSc` lần nữa để copy.

Phần đầu trang hay chân trang đứng yên chỉ có một lần trong ảnh. Thứ tự chuyển động, chẳng hạn video trong trang, có thể bị cắt. Ảnh cao tối đa 30.000 pixel, ít hơn nếu ảnh rộng quá 3.000 pixel.

### Vẽ

Các công cụ cùng loại nằm chung một nút trên thanh công cụ: mũi tên nhỏ bên cạnh mở ra các công cụ còn lại.

| Công cụ | Phím |
|---|---|
| Bút vẽ | `P` |
| Đường thẳng | `L` |
| Mũi tên | `A` |
| Khung chữ nhật | `R` |
| Khung tròn | `E` |
| Tô sáng | `H` |
| Chữ | `T` |
| Dấu tick xanh: mỗi cú bấm đặt một dấu | `V` |
| Dấu X đỏ: mỗi cú bấm đặt một dấu | `X` |
| Đánh số bước: mỗi cú bấm đặt số kế tiếp | `N` |
| Làm mờ | `B` |

Nhấn lại phím của công cụ để cất nó đi. Nút màu mở ra mười hai màu và sáu cỡ nét; lăn chuột để chọn độ dày bất kỳ từ 1 đến 20. Khi gõ chữ, `Enter` xuống dòng và `Esc` kết thúc. Giữ `Shift` khi vẽ để đường thẳng và mũi tên nằm ngang, dọc hoặc chéo 45°, và để có hình vuông, hình tròn.

### Ghim ảnh lên màn hình

Nhấn `Ctrl+P`, hoặc bấm biểu tượng ghim trên thanh công cụ. Ảnh nằm trên mọi cửa sổ, ngay chỗ đã chụp, cho tới khi bạn đóng nó.

| Muốn | Làm thế này |
|---|---|
| Dời ảnh | Kéo ảnh |
| Phóng to hoặc thu nhỏ | Lăn chuột, hoặc `+` và `-`; `0` để về cỡ gốc |
| Nhìn xuyên qua | `Ctrl` + lăn chuột |
| Copy hoặc lưu | `Ctrl+C` hoặc `Ctrl+S` |
| Đóng | Bấm đúp, hoặc `Esc`. Menu chuột phải đóng được mọi ảnh đã ghim cùng lúc. |

### Phím tắt

| Thao tác | Phím |
|---|---|
| Bắt đầu chụp | `PrtSc`, hoặc bấm biểu tượng ở khay |
| Chụp ngay toàn màn hình: vừa lưu vừa copy | `Shift+PrtSc` |
| Quay màn hình, hoặc dừng quay | `Ctrl+PrtSc` |
| Tạm dừng, hoặc quay tiếp | `Ctrl+Shift+PrtSc` |
| Copy | `Ctrl+C` hoặc `Enter` |
| Lưu | `Ctrl+S` |
| Ghim lên màn hình | `Ctrl+P` |
| Hoàn tác / làm lại | `Ctrl+Z` / `Ctrl+Y` hoặc `Ctrl+Shift+Z` |
| Chọn cửa sổ dưới con trỏ | `A`, khi chưa chọn gì |
| Chọn màn hình có / không có thanh tác vụ | `F` / `W` |
| Chọn đúng vùng của lần trước | `R`, khi chưa chọn gì |
| Chụp ảnh dài từ vùng đã chọn | `S` |
| Copy mã màu dưới con trỏ | `C`, khi chưa chọn gì |
| Chọn cả màn hình | `Ctrl+A`, nhấn lần nữa để chọn mọi màn hình |
| Chọn lại, hoặc đóng khi chưa chọn gì | chuột phải |
| Dời / đổi cỡ vùng chọn 1 pixel | phím mũi tên / `Shift` + phím mũi tên |
| Đóng | `Esc` |

## Quay màn hình

1. Nhấn `Ctrl+PrtSc`, hoặc chọn **Quay video màn hình** trong menu ở khay.
2. Chọn phần cần quay [như khi chụp ảnh](#chọn-phần-cần-chụp). Một thanh biểu tượng hiện ra cạnh vùng chọn với những gì sẽ có trong video. Trỏ vào một biểu tượng để đọc nó làm gì và đang chọn gì; bấm vào nó, hoặc nhấn phím của nó, để đổi:

   | Lựa chọn | Phím | Lúc đầu |
   |---|---|---|
   | Âm thanh của máy tính | `S` | bật |
   | Micro | `M` | tắt |
   | Con trỏ chuột | `P` | hiện |
   | Vòng tròn quanh mỗi cú bấm chuột trong vùng | `H` | tắt |
   | Tiếng cho mỗi cú bấm chuột trong vùng | `C` | tắt |
   | Đếm ngược: không, 3, 5 hoặc 10 giây | `T` | 3 giây |
   | Khung hình mỗi giây: 30 hoặc 60 | `R` | 30 |
   | Định dạng: MP4 hoặc GIF | `G` | MP4 |

   SnapLite nhớ lựa chọn của bạn cho lần quay sau.
3. Bấm nút đỏ hoặc nhấn `Enter`. Đếm ngược chạy ở giữa vùng chọn, rồi bắt đầu quay.
4. Một thanh nhỏ cạnh vùng quay cho biết thời gian, có các biểu tượng để tạm dừng, dừng và bỏ video. Nếu nó che chỗ bạn cần thao tác, nắm vào các dấu chấm ở đầu bên trái rồi kéo đi chỗ khác. Thanh này không có trong video, trừ trên Linux khi bạn kéo nó vào trong vùng quay.
   - **Tạm dừng:** `Ctrl+Shift+PrtSc` cũng làm việc này, nhấn lần nữa để quay tiếp. Những gì diễn ra lúc tạm dừng không vào video, kể cả âm thanh.
   - **Bỏ video:** SnapLite tạm dừng, phát tiếng cảnh báo của hệ thống và hỏi bạn muốn bỏ video hay quay tiếp. Cả câu hỏi lẫn tiếng cảnh báo đều không có trong video.
5. Để dừng, bấm nút đỏ, bấm biểu tượng ở khay, hoặc nhấn `Ctrl+PrtSc` lần nữa. Thư mục mở ra với video mới được chọn sẵn.

Video được mã hóa ngay trong lúc quay nên dừng là có ngay.

- **Tệp:** `SnapLite_<ngày>_<giờ>.mp4` (H.264, âm thanh AAC) hoặc `.gif` trong `Videos\SnapLite`. Trong Cài đặt, bạn chọn được thư mục khác và có mở thư mục khi quay xong hay không.
- **GIF:** tự chạy trong khung chat, tài liệu và trang web. GIF không có tiếng, 15 khung hình mỗi giây, tối đa Full HD, và lặp lại từ đầu. Hợp với đoạn ngắn quay một ứng dụng; quay phim hay game thì tệp rất lớn.
- **Độ nét:** khung hình nào cũng được mã hóa cùng một chất lượng, nên chữ vẫn nét khi cuộn trang hay chuyển cửa sổ. Trên macOS, và trên Windows khi máy có bộ mã hóa phần cứng, vùng nhỏ hơn Full HD được phóng lên ít nhất Full HD trong video MP4, bằng cách lặp lại pixel nên không bị mờ. Màn hình đứng yên tốn rất ít dung lượng, phim hay game tốn nhiều hơn hẳn.
- **Con trỏ chuột:** di chuyển đều từ khung hình này sang khung hình khác, kể cả khi quay qua Remote Desktop.
- **Âm thanh:** nếu không có loa hoặc micro, video vẫn được quay mà không có phần đó, và thông báo cuối cùng cho bạn biết.
- **Ngày giờ:** chọn vị trí trong Cài đặt, một đồng hồ sẽ chạy trong video từ khung hình đầu tới khung hình cuối.
- **Trong lúc quay:** màn hình không tắt và máy không ngủ.
- **Tự dừng** khi màn hình thay đổi, chẳng hạn bạn rút một màn hình ra, hoặc khi ổ đĩa còn trống dưới 200 MB. Video vẫn được giữ, và SnapLite cho biết vì sao đã dừng.
- **Nếu bị ngắt giữa chừng** vì lỗi hoặc mất điện, video vẫn phát được tới khoảng giây cuối cùng.
- **Vùng lớn:** vùng nào lớn hơn 4096×2304, chẳng hạn nhiều màn hình cùng lúc, được thu nhỏ cho vừa, và thanh quay có báo.
- **Cần** Windows 10 bản 1903 trở lên, macOS 15 trở lên, hoặc [GStreamer trên Linux](#linux). Các bản Windows N còn cần Media Feature Pack, thêm trong **Cài đặt > Ứng dụng > Tính năng tùy chọn**.

## Tùy chỉnh

Bấm chuột phải vào biểu tượng ở khay rồi chọn **Cài đặt…**

| Trang | Chỉnh được gì |
|---|---|
| **Chụp ảnh** | Thư mục, PNG hoặc JPG và chất lượng, có hỏi nơi lưu hay không, thông báo sau khi lưu, con trỏ chuột trong ảnh, thanh tác vụ trong ảnh toàn màn hình, kính lúp, ngày giờ trong ảnh và vị trí của nó |
| **Quay video** | Thư mục, có mở thư mục khi quay xong hay không, và thiết lập ban đầu cho mỗi lần quay: định dạng, khung hình, đếm ngược, âm thanh và chuột, ngày giờ trong video và vị trí của nó |
| **Phím tắt** | Bốn phím tắt dùng được ở bất cứ đâu |
| **Chung** | Ngôn ngữ, giao diện sáng hoặc tối, có mở cùng máy tính hay không, lối tắt trên desktop, watermark và chữ của nó, dài tối đa 60 ký tự |
| **Giới thiệu** | Phiên bản, [cập nhật](#cập-nhật) và trang web |

Cài đặt nằm trong `%APPDATA%\SnapLite\settings.ini`, trên macOS là `~/Library/Application Support/SnapLite/settings.ini`, trên Linux là `~/.config/SnapLite/settings.ini`. Trên Windows, nếu có `settings.ini` cạnh tệp exe thì ứng dụng dùng tệp đó, nhờ vậy mang theo được.

### Cập nhật

Mở trang **Giới thiệu** trong Cài đặt rồi bấm **Kiểm tra bản mới**. SnapLite hỏi GitHub về bản phát hành mới nhất. Nếu có bản mới hơn, bấm thêm lần nữa: SnapLite tải về, kiểm tra, tự thay bản cũ rồi mở lại. Cài đặt được giữ nguyên. Ứng dụng không bao giờ tự kiểm tra ngầm.

| | Cách cập nhật |
|---|---|
| Windows | Thay tệp exe ngay tại chỗ. Tệp phải có đúng mã SHA-256 mà GitHub cung cấp |
| macOS | Thay ứng dụng ngay tại chỗ. Ứng dụng còn phải do đúng nhà phát triển ký và đã được Apple kiểm tra |
| Linux, cài bằng `install.sh` | Thay chương trình |
| Linux, `.deb` hoặc `.rpm` | Gói mới được tải vào thư mục tải về. Nếu hệ thống có trình cài đặt cho loại tệp này thì nó mở ra; nếu không, bạn cài [như lần đầu](#linux) |

Ở nơi SnapLite không được phép ghi, chẳng hạn `C:\Program Files`, ứng dụng mở trang tải về. Các bản trước 2.0.0 không có nút này.

## Hiệu năng

| | Đo được | Phiên bản và điều kiện |
|---|---|---|
| Dung lượng tệp exe | 1,3 MB | 2.0.0 |
| Bộ nhớ riêng khi chờ | 1,8 MB | 2.0.0, mở cùng Windows |
| | 2,4 MB | 2.0.0, sau khi đóng cửa sổ hiện ra lúc mở |
| | 4,9 MB | 2.0.0, sau khi chạy hơn 8 giờ |
| CPU khi chờ | 0 ms trong 20 giây | 2.0.0 |
| Dung lượng ứng dụng trên macOS | khoảng 1,5 MB | 2.0.0 |
| Bộ nhớ khi chờ trên macOS | 13 MB | 2.0.0, khi không mở cửa sổ nào; khoảng 30 MB sau vài lần chụp |
| Từ lúc bắt đầu chụp đến khi thấy lớp phủ trên macOS | 114–202 ms | 2.0.0, hai màn hình, tổng cộng 6864×2160 |
| Dung lượng chương trình trên Linux | 2,2 MB | 2.0.0; tệp `.deb` là 0,9 MB |
| Bộ nhớ riêng khi chờ trên Linux | 1,2 MB | 2.0.0, mở cùng KDE, trong container |
| Từ lúc nhấn phím tới lúc hiện màn hình chọn | 143–196 ms | bản 1.0.0, 5120×2626 qua Remote Desktop |

Các số đo khác và lý do của từng quyết định nằm trong [ghi chú thiết kế](PLAN.md) và [kế hoạch của bản Rust](PLAN-RUST.md) (tiếng Anh).

## Nên biết

- Windows 11 dành phím `PrtSc` cho Snipping Tool. SnapLite bắt đúng phím đó bằng một keyboard hook và chuyển tiếp mọi phím khác. Nếu bạn chọn phím tắt khác, hook không được cài.
- Vị trí từng phần của ứng dụng lấy từ giao diện mà trình đọc màn hình dùng: UI Automation trên Windows, Accessibility trên macOS, AT-SPI trên Linux. Trên Windows, trình duyệt và các ứng dụng dựa trên trình duyệt có thể mất một hai giây mới sáng lên ở lần đầu. Một số ứng dụng, chẳng hạn game, không hỗ trợ; khi đó SnapLite chọn cả cửa sổ.
- Cửa sổ được chụp đúng như đang hiện trên màn hình, nên thứ gì nằm đè lên nó cũng có trong ảnh.
- Trên Windows, đã thử với Windows 11 và một màn hình, qua Remote Desktop và bằng bài thử end-to-end. Windows 10 và nhiều màn hình có mức thu phóng (Scale) khác nhau thì chưa được thử.

Danh sách đầy đủ nằm ở [known limitations](PLAN.md#known-limitations).

## Build từ mã nguồn

Bạn cần [Rust](https://rustup.rs) và Visual Studio có bộ công cụ build C++.

```powershell
git clone https://github.com/nhutruong-struct/snap-lite.git
cd snap-lite
.\build.ps1 -Test
```

Lệnh này chạy test và ghi tệp exe vào `dist\`. Trên Linux bạn cần Rust, gcc và Python; `python3 tools/linux-packages.py` ghi các gói cài vào `dist/`. Trên macOS bạn cần Rust và Xcode; `tools/macos/run.sh` dựng, ký rồi mở ứng dụng, còn `python3 tools/macos-package.py` ghi tệp `.dmg`. Đặt biến môi trường `SNAPLITE_TRACE` thành đường dẫn một tệp để ghi lại thời gian từng bước của một lần chụp.

| Thư mục | Nội dung |
|---|---|
| `rust/crates/snaplite-core` | Phần không cần gì của hệ điều hành: màn hình chọn vùng với các thanh công cụ và công cụ vẽ, biểu tượng, cài đặt, logic quay màn hình, tệp GIF và MP4 |
| [`rust/crates/snaplite-core/src/strings.rs`](rust/crates/snaplite-core/src/strings.rs) | Mọi câu chữ người dùng nhìn thấy |
| `rust/crates/snaplite` | Ứng dụng: những gì giống nhau trên mọi hệ điều hành, như bố cục cửa sổ cài đặt, tệp ảnh, việc điều khiển một lần quay và việc tìm các phần của ứng dụng |
| `rust/crates/snaplite/src/platform/windows`, `…/macos`, `…/linux` | Phần còn lại, viết riêng cho từng hệ điều hành: biểu tượng và menu ở khay, phím tắt, chụp màn hình, tìm cửa sổ, ảnh đã ghim, và trong `recording` là hình, âm thanh, video |
| [`rust/crates/e2e`](rust/crates/e2e/README.md) | Bài thử end-to-end: dùng ứng dụng thật bằng chuột và bàn phím, cùng một bộ kịch bản trên mọi hệ điều hành |
| `docs` | [Trang web](https://nhutruong-struct.github.io/snap-lite/vi/), do `tools/website/build.mjs` viết ra |
| `tools` | Công cụ vẽ biểu tượng, đóng gói cho macOS và Linux, dựng video giới thiệu, viết trang web và danh sách giấy phép, và biên dịch shader |

Đến bản 1.6.1, SnapLite viết bằng C#. Mã đó nằm ở tag [`v1.6.1`](https://github.com/nhutruong-struct/snap-lite/tree/v1.6.1).

## Đóng góp

Rất hoan nghênh báo lỗi, ý tưởng và pull request.

- **Báo lỗi:** [mở một issue](https://github.com/nhutruong-struct/snap-lite/issues), ghi phiên bản hệ điều hành (với Linux thì cả desktop), số màn hình và mức thu phóng của từng màn hình (Scale trong cài đặt Windows, ví dụ 125%), và bạn đã làm gì. Nếu trong thư mục [cài đặt](#tùy-chỉnh) có tệp `error.log`, hãy gửi kèm nội dung của nó. Thông tin từ Windows 10, từ máy Windows nhiều màn hình và từ máy Linux thật có ích nhất vì chưa được thử.
- **Mã nguồn:** với thay đổi lớn hơn một bản sửa lỗi, hãy mở issue trước. Chạy `.\build.ps1 -Test`, hoặc trên macOS và Linux là `cargo test` trong thư mục `rust`, trước khi gửi pull request. SnapLite cần giữ được sự gọn nhẹ và chạy không cần mạng, nên thay đổi nào thêm thư viện hoặc dùng mạng cần có lý do chính đáng.
- **Bản dịch:** mọi câu chữ nằm trong [strings.rs](rust/crates/snaplite-core/src/strings.rs), các ngôn ngữ đặt cạnh nhau. Thiếu bản dịch là lỗi biên dịch. Câu chữ của trang web nằm trong [build.mjs](tools/website/build.mjs).
- **Video giới thiệu:** `node tools/intro-video/render.mjs` dựng lại video sau khi giao diện thay đổi, trên macOS hoặc Linux có Rust, Node, ffmpeg, bộ công cụ WebP và Edge hoặc Chrome. SnapLite tự vẽ giao diện của mình theo kịch bản trong [intro_video.rs](rust/crates/snaplite/src/intro_video.rs); [scene.html](tools/intro-video/scene.html) thêm desktop dựng sẵn, con trỏ chuột và lời chú thích, còn [sound.mjs](tools/intro-video/sound.mjs) tính ra nhạc nền và tiếng bấm. Thêm `--sound` thì chỉ làm lại phần tiếng.

## Giấy phép

[MIT](LICENSE). Ứng dụng còn chứa mã nguồn mở của người khác, liệt kê trong [THIRD-PARTY.txt](THIRD-PARTY.txt).
