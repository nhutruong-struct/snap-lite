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

SnapLite chụp bất kỳ phần nào của màn hình, cho bạn vẽ lên ảnh, rồi copy, lưu hoặc ghim lại. Nó cũng quay màn hình thành MP4 hoặc GIF. Ứng dụng miễn phí, mã nguồn mở và chạy không cần mạng.

## Tính năng

- **Chụp** một vùng, một phần của ứng dụng, cả cửa sổ, toàn màn hình, hoặc trang dài hơn màn hình.
- **Vẽ** bằng bút, đường thẳng, mũi tên, khung, tô sáng, chữ, đánh số bước, dấu tick, dấu X và làm mờ.
- **Copy, lưu** thành PNG hoặc JPG, hoặc **ghim** ảnh lên trên mọi cửa sổ.
- **Quay** thành MP4 ở 30 hoặc 60 fps kèm tiếng máy tính và micro, hoặc thành GIF. Có đếm ngược, tạm dừng và đánh dấu cú bấm chuột.
- **Thêm** ngày giờ hoặc watermark của riêng bạn, nếu muốn.
- **Nhỏ:** 1,3 MB trên Windows, 1,5 MB trên macOS, 2,2 MB trên Linux, không tốn CPU trong lúc chờ.
- **Riêng tư:** không tài khoản, không tải ảnh lên đâu cả. Chỉ dùng mạng khi bạn bấm cập nhật.
- Có tiếng Việt, tiếng Anh và tiếng Nhật, giao diện sáng và tối.

## Cài đặt

Tải tệp cho hệ điều hành của bạn từ [bản phát hành mới nhất](https://github.com/nhutruong-struct/snap-lite/releases/latest).

### Windows

Mở `SnapLite-<phiên bản>-windows-x64.exe`. Không phải cài gì: tệp này là toàn bộ ứng dụng, và nó chờ ở biểu tượng cạnh đồng hồ, trên Windows 11 thường nằm sau dấu `^`.

Tệp exe chưa có chữ ký số nên lần đầu SmartScreen có thể chặn lại: bấm **More info** rồi **Run anyway**. Trang phát hành có mã SHA256 của tệp.

### macOS

Cho macOS 15 trở lên trên máy Apple silicon.

1. Cài bằng [Homebrew](https://nhutruong-struct.github.io/homebrew-tap/):

   ```sh
   brew install --cask nhutruong-struct/tap/snaplite
   ```

   Hoặc mở tệp `.dmg` rồi kéo SnapLite vào **Applications**. Sau đó mở ứng dụng từ đó, nó chờ trên menu bar.
2. Cấp quyền trong **Privacy & Security > Screen & System Audio Recording**, rồi để macOS mở lại ứng dụng.

Muốn chọn từng phần của ứng dụng, mở thêm **Privacy & Security > System & App Protection Override**, bấm vào SnapLite rồi bật **Control Your Entire Mac and All Apps**. Nếu SnapLite chưa có trong danh sách, bấm **+** để thêm rồi chọn **Override System Protections**. Trước macOS 27.3, trang này tên là **Accessibility** và có công tắc cho SnapLite.

Khoảng mỗi tháng một lần, macOS hỏi lại có cho SnapLite ghi màn hình tiếp không; không tắt được câu hỏi này.

### Linux

Cho máy x64. Cài gói ngay tại thư mục chứa nó, hoặc chạy `install.sh` trong tệp nén:

```sh
sudo apt install ./SnapLite-*-linux-x64.deb    # Ubuntu, Debian
sudo dnf install ./SnapLite-*-linux-x64.rpm    # Fedora
```

- **Quay màn hình** cần GStreamer, thường có sẵn trong desktop. Nếu máy không có bộ mã hóa H.264, video là WebM thay vì MP4.
- **GNOME trên Wayland** không cho ứng dụng biết cửa sổ nằm ở đâu: bạn kéo chuột để chọn vùng. Ở đó không chụp được ảnh dài, và phím tắt cần bấm **Thêm phím** ở cửa sổ đầu tiên.
- **KDE trên Wayland:** muốn chọn từng phần của ứng dụng làm bằng Qt, chạy `gsettings set org.gnome.desktop.interface toolkit-accessibility true`.
- Nếu phím tắt không hoạt động, gán một phím tùy ý cho lệnh `snaplite --capture`.

[Desktop nào dùng được những gì](PLAN.md#what-each-system-allows) (tiếng Anh)

## Cách dùng

1. Nhấn `PrtSc`, trên Mac là `⇧⌘2`, hoặc bấm vào biểu tượng.
2. Kéo chuột để chọn vùng, hoặc trỏ vào một phần của ứng dụng tới khi nó sáng lên rồi bấm. Lăn chuột để lấy phần lớn hơn hoặc nhỏ hơn.
3. Vẽ nếu cần, rồi copy, lưu hoặc ghim.

| Thao tác | Windows, Linux | macOS |
|---|---|---|
| Chụp | `PrtSc` | `⇧⌘2` |
| Chụp ngay toàn màn hình: vừa lưu vừa copy | `Shift+PrtSc` | `⇧⌘1` |
| Quay, hoặc dừng quay | `Ctrl+PrtSc` | `⌃⇧⌘2` |
| Tạm dừng, hoặc quay tiếp | `Ctrl+Shift+PrtSc` | `⌃⇧⌘1` |
| Copy / lưu / ghim | `Ctrl+C` / `Ctrl+S` / `Ctrl+P` | `⌘C` / `⌘S` / `⌘P` |
| Hoàn tác / làm lại | `Ctrl+Z` / `Ctrl+Y` | `⌘Z` / `⇧⌘Z` |
| Khi chưa chọn gì: cửa sổ / toàn màn hình / vùng trước / mã màu | `A` / `F` / `R` / `C` | như bên |
| Chụp ảnh dài từ vùng đã chọn | `S` | như bên |
| Chọn lại / đóng | chuột phải / `Esc` | như bên |

- **Công cụ vẽ:** trỏ vào nút để xem phím của nó. Giữ `Shift` để có đường thẳng, hình vuông và hình tròn.
- **Ảnh dài:** chọn phần cuộn được, nhấn `S`, cuộn như bình thường, rồi bấm **Copy** hoặc **Lưu**.
- **Menu và tooltip:** chọn **Chụp sau 5 giây** trong menu của biểu tượng, rồi mở thứ cần chụp.
- **Ảnh đã ghim:** kéo để dời, lăn chuột để đổi cỡ, `Ctrl` + lăn chuột để nhìn xuyên qua, bấm đúp để đóng.
- **Quay màn hình:** chọn vùng, chọn âm thanh, khung hình và định dạng trên thanh nút, rồi nhấn `Enter`. Dừng quay là có video ngay.

## Tùy chỉnh và cập nhật

Bấm chuột phải vào biểu tượng rồi chọn **Cài đặt…** để đổi thư mục, định dạng, phím tắt, ngôn ngữ, giao diện và việc mở cùng máy tính. Muốn cập nhật, mở trang **Giới thiệu** ở đó rồi bấm **Kiểm tra bản mới**.

Trên Windows, để `settings.ini` cạnh tệp exe thì mang ứng dụng đi được. Muốn gỡ SnapLite, tắt việc mở cùng máy tính, thoát ứng dụng, rồi xóa tệp hoặc gỡ gói. Cài đặt và `error.log` nằm trong `%APPDATA%\SnapLite`, `~/Library/Application Support/SnapLite` hoặc `~/.config/SnapLite`.

## Nên biết

- Windows 11 dành `PrtSc` cho Snipping Tool, nên SnapLite bắt riêng phím đó bằng một keyboard hook. Chọn phím tắt khác thì không có hook.
- Một số ứng dụng, chẳng hạn game, không cho biết các phần của nó nằm ở đâu. Khi đó SnapLite chọn cả cửa sổ.
- Chưa thử: Windows 10, nhiều màn hình trên Windows, và Linux trên máy thật.

Xem thêm [các hạn chế đã biết](PLAN.md#known-limitations). Số đo và lý do của các quyết định nằm trong [ghi chú thiết kế](PLAN.md). Cả hai bằng tiếng Anh.

## Build và đóng góp

Bạn cần [Rust](https://rustup.rs), cùng với Visual Studio có bộ công cụ build C++ trên Windows, Xcode trên macOS, hoặc gcc và Python trên Linux.

| Hệ điều hành | Lệnh build |
|---|---|
| Windows | `.\build.ps1 -Test` |
| macOS | `tools/macos/run.sh` |
| Linux | `python3 tools/linux-packages.py` |

Rất hoan nghênh [báo lỗi](https://github.com/nhutruong-struct/snap-lite/issues), ý tưởng và pull request. Khi báo lỗi, hãy ghi hệ điều hành, số màn hình và bạn đã làm gì, kèm `error.log` nếu có. Trước khi gửi pull request, chạy `cargo test` trong thư mục `rust`; với thay đổi lớn hơn một bản sửa lỗi, hãy mở issue trước. Cấu trúc mã nguồn nằm trong [ghi chú thiết kế](PLAN.md#structure).

## Giấy phép

[MIT](LICENSE). Mã nguồn của người khác có trong ứng dụng được liệt kê trong [THIRD-PARTY.txt](THIRD-PARTY.txt).
