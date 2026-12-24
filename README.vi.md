<div align="center">

<img src="docs/icon.svg" width="96" height="96" alt="">

# SnapLite

**Chụp, vẽ chú thích và quay màn hình trên Windows, chỉ với một tệp exe 2,3 MB**

[English](README.md) · Tiếng Việt

[![Bản mới nhất](https://img.shields.io/github/v/release/nhutruong-struct/snap-lite?label=release&color=0f62a8)](https://github.com/nhutruong-struct/snap-lite/releases/latest)
[![Giấy phép: MIT](https://img.shields.io/badge/license-MIT-14b8a6)](LICENSE)
![Nền tảng: Windows](https://img.shields.io/badge/platform-Windows%20x64-33414b)
![.NET 10 Native AOT](https://img.shields.io/badge/.NET%2010-Native%20AOT-33414b)

[Trang web](https://nhutruong-struct.github.io/snap-lite/vi/) ·
[Tải về](https://github.com/nhutruong-struct/snap-lite/releases/latest) ·
[Báo lỗi](https://github.com/nhutruong-struct/snap-lite/issues) ·
[Ghi chú thiết kế](PLAN.md) (tiếng Anh)

<a href="https://nhutruong-struct.github.io/snap-lite/vi/#film"><img src="docs/media/highlights-vi.webp" width="860" alt="Từng phần của ứng dụng sáng lên dưới con trỏ, biểu đồ được chụp rồi vẽ khung, mũi tên, ghi chú, đánh số và làm mờ địa chỉ email, sau đó ảnh được ghim và màn hình được quay lại."></a>

**[Xem video giới thiệu đầy đủ](https://nhutruong-struct.github.io/snap-lite/vi/#film)** (hơn hai phút một chút, đủ mọi tính năng)

</div>

SnapLite chụp bất kỳ phần nào của màn hình, cho bạn vẽ lên ảnh, rồi copy, lưu hoặc ghim lại. Nó cũng quay màn hình thành MP4 hoặc GIF. Các tính năng hằng ngày của Lightshot gói trong một tệp exe, không cần cài .NET và không bao giờ gửi gì qua mạng.

## Mục lục

- [Tính năng](#tính-năng)
- [Cài đặt](#cài-đặt)
- [Cách dùng](#cách-dùng)
- [Quay màn hình](#quay-màn-hình)
- [Tùy chỉnh](#tùy-chỉnh)
- [Hiệu năng](#hiệu-năng)
- [Nên biết](#nên-biết)
- [Build từ mã nguồn](#build-từ-mã-nguồn)
- [Đóng góp](#đóng-góp)
- [Giấy phép](#giấy-phép)

## Tính năng

- **Chụp đúng thứ bạn cần.** Một vùng, một phần của ứng dụng, cả cửa sổ, lại đúng vùng lần trước, hoặc toàn màn hình có hay không có thanh tác vụ. Kính lúp cho thấy chính xác từng pixel và mã màu của nó.
- **Vẽ lên ảnh.** Bút vẽ, đường thẳng, mũi tên, khung chữ nhật, khung tròn, tô sáng, chữ, đánh số bước và làm mờ, có hoàn tác và làm lại.
- **Copy, lưu hoặc ghim.** Copy vào clipboard, lưu thành PNG hoặc JPG, hoặc ghim ảnh lên màn hình trong lúc làm việc.
- **Quay màn hình.** Thành MP4 ở 30 hoặc 60 fps, kèm âm thanh máy tính và micro, hoặc thành ảnh động GIF. Có đếm ngược, tạm dừng, vòng tròn hoặc tiếng cho mỗi cú bấm chuột.
- **Ngày giờ, nếu bạn muốn.** Ở một trong sáu vị trí trên mỗi ảnh, và thành đồng hồ chạy trong mỗi video.
- **Nhỏ.** Tệp exe 2,3 MB, dùng 3,5 đến 5,5 MB bộ nhớ riêng và không tốn CPU trong lúc chờ.
- **Riêng tư.** Không tải lên, không tài khoản, không truy cập mạng.
- **Mang theo được.** Để `settings.ini` cạnh tệp exe rồi mang cả hai đi.
- **Ba ngôn ngữ, sáng và tối.** Tiếng Việt (mặc định), tiếng Anh và tiếng Nhật. Cửa sổ cài đặt và menu đi theo giao diện của Windows, hoặc giao diện bạn chọn.

## Cài đặt

1. Tải `SnapLite.exe` từ [bản phát hành mới nhất](https://github.com/nhutruong-struct/snap-lite/releases/latest).
2. Đặt tệp vào một thư mục cố định rồi mở lên. Không phải cài gì vào máy: tệp này là toàn bộ ứng dụng.
3. Một cửa sổ hiện ra báo SnapLite đang chạy. Bạn đổi được sang English hoặc 日本語 ngay ở đó.
4. Nhấn `PrtSc` để bắt đầu chụp.

> [!NOTE]
> Tệp exe chưa có chữ ký số nên ở lần mở đầu tiên, Windows SmartScreen có thể chặn lại với dòng "Windows protected your PC". Bấm **More info** rồi **Run anyway**. Ghi chú phát hành có mã SHA256 của tệp để bạn đối chiếu trước.

**SnapLite nằm ở đâu?** Ứng dụng chờ sẵn dưới dạng biểu tượng cạnh đồng hồ. Windows 11 cất biểu tượng mới sau dấu `^`; kéo nó ra ngoài nếu bạn muốn luôn nhìn thấy. Mở lại tệp lần nữa thì cửa sổ luôn hiện ra. Khi mở cùng Windows, SnapLite không hiện cửa sổ nào.

**Cập nhật:** mở tệp mới. Ứng dụng hỏi bạn có muốn tắt bản đang chạy để dùng bản mới không. Các cài đặt của bạn được giữ nguyên. Nếu muốn chép đè lên tệp cũ (cần làm vậy khi bạn để `settings.ini` cạnh tệp exe), hãy bấm chuột phải vào biểu tượng và chọn **Thoát** trước: Windows không cho ghi đè tệp đang chạy.

## Cách dùng

### Chọn phần cần chụp

Nhấn `PrtSc` hoặc bấm vào biểu tượng ở khay, rồi chọn một trong các cách sau:

| Muốn chụp | Làm thế này |
|---|---|
| Một vùng | Kéo chuột |
| Một phần của ứng dụng, như thanh bên, thanh công cụ hay phần tài liệu | Trỏ vào tới khi phần đó sáng lên rồi bấm. Lăn chuột lên để lấy phần lớn hơn, lăn xuống để lấy phần nhỏ hơn. |
| Cả cửa sổ ứng dụng | Trỏ vào cửa sổ rồi nhấn `A`, hoặc lăn chuột lên tới khi cả cửa sổ sáng rồi bấm |
| Toàn màn hình | Bấm **Toàn màn hình** ở phía trên, hoặc nhấn `F` |
| Toàn màn hình, không có thanh tác vụ | Bấm **Không TaskBar** ở phía trên, hoặc nhấn `W` |
| Đúng vùng của lần trước | Bấm **Vùng vừa chụp** ở phía trên, hoặc nhấn `R` |
| Menu, tooltip hay thứ gì đóng lại khi bạn nhấn phím | Chọn **Chụp sau 5 giây** trong menu ở khay, rồi mở thứ cần chụp |

Trong lúc chọn, kính lúp cạnh con trỏ phóng to các pixel và cho biết mã màu của điểm ở giữa. Nhấn `C` để copy mã màu. Có thể tắt kính lúp trong Cài đặt.

Bấm chuột phải để quay lại và chọn thứ khác. Những gì đã vẽ vẫn nằm trong ảnh.

`Shift+PrtSc` chụp ngay toàn màn hình: ảnh được lưu thành tệp và có luôn trong clipboard để bạn dán. Có gồm thanh tác vụ hay không là một tùy chọn trong Cài đặt, và menu ở khay có cả hai lựa chọn.

### Vẽ

| Công cụ | Phím |
|---|---|
| Bút vẽ | `P` |
| Đường thẳng | `L` |
| Mũi tên | `A` |
| Khung chữ nhật | `R` |
| Khung tròn | `E` |
| Tô sáng | `H` |
| Chữ | `T` |
| Đánh số bước: mỗi cú bấm đặt số kế tiếp | `N` |
| Làm mờ | `B` |

Nhấn lại phím của công cụ để cất nó đi. Lăn chuột để đổi độ dày nét. Giữ `Shift` khi vẽ để đường thẳng và mũi tên nằm ngang, dọc hoặc chéo 45°, và để có hình vuông, hình tròn.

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
| Hoàn tác / làm lại | `Ctrl+Z` / `Ctrl+Y` |
| Chọn cửa sổ dưới con trỏ | `A`, khi chưa chọn gì |
| Chọn màn hình có / không có thanh tác vụ | `F` / `W` |
| Chọn đúng vùng của lần trước | `R`, khi chưa chọn gì |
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
4. Một thanh nhỏ cạnh vùng quay cho biết thời gian, có các biểu tượng để tạm dừng, dừng và bỏ video. Nếu nó che chỗ bạn cần thao tác, nắm vào các dấu chấm ở đầu bên trái rồi kéo đi chỗ khác. Thanh này không có trong video.
   - **Tạm dừng:** `Ctrl+Shift+PrtSc` cũng làm việc này, nhấn lần nữa để quay tiếp. Những gì diễn ra lúc tạm dừng không vào video, kể cả âm thanh.
   - **Bỏ video:** SnapLite tạm dừng, phát tiếng cảnh báo của Windows và hỏi bạn muốn bỏ video hay quay tiếp. Cả câu hỏi lẫn tiếng cảnh báo đều không có trong video.
5. Để dừng, bấm nút đỏ, bấm biểu tượng ở khay, hoặc nhấn `Ctrl+PrtSc` lần nữa. Thư mục mở ra với video mới được chọn sẵn.

Video được mã hóa ngay trong lúc quay nên dừng là có ngay.

- **Tệp:** `SnapLite_<ngày>_<giờ>.mp4` (H.264, âm thanh AAC) hoặc `.gif` trong `Videos\SnapLite`. Trong Cài đặt, bạn chọn được thư mục khác và có mở thư mục khi quay xong hay không.
- **GIF:** tự chạy trong khung chat, tài liệu và trang web. GIF không có tiếng, 15 khung hình mỗi giây, tối đa Full HD, và lặp lại từ đầu. Hợp với đoạn ngắn quay một ứng dụng; quay phim hay game thì tệp rất lớn.
- **Độ nét:** khung hình nào cũng được mã hóa cùng một chất lượng, nên chữ vẫn nét khi cuộn trang hay chuyển cửa sổ. Khi máy có bộ mã hóa phần cứng, vùng nhỏ hơn Full HD được phóng lên ít nhất Full HD trong video MP4, bằng cách lặp lại pixel nên không bị mờ. Màn hình đứng yên tốn rất ít dung lượng, phim hay game tốn nhiều hơn hẳn.
- **Con trỏ chuột:** di chuyển đều từ khung hình này sang khung hình khác, kể cả khi quay qua Remote Desktop.
- **Âm thanh:** nếu không có loa hoặc micro, video vẫn được quay mà không có phần đó, và thông báo cuối cùng cho bạn biết.
- **Ngày giờ:** chọn vị trí trong Cài đặt, một đồng hồ sẽ chạy trong video từ khung hình đầu tới khung hình cuối.
- **Trong lúc quay:** màn hình không tắt và máy không ngủ.
- **Nếu bị ngắt giữa chừng** vì lỗi hoặc mất điện, video vẫn phát được tới khoảng giây cuối cùng.
- **Vùng lớn:** vùng nào lớn hơn 4096×2304, chẳng hạn nhiều màn hình cùng lúc, được thu nhỏ cho vừa, và thanh quay có báo.
- **Cần** Windows 10 bản 1903 trở lên.

## Tùy chỉnh

Bấm chuột phải vào biểu tượng ở khay rồi chọn **Cài đặt…**

| Trang | Chỉnh được gì |
|---|---|
| **Chụp ảnh** | Thư mục, PNG hoặc JPG và chất lượng, có hỏi nơi lưu hay không, thông báo sau khi lưu, con trỏ chuột trong ảnh, thanh tác vụ trong ảnh toàn màn hình, kính lúp, ngày giờ trong ảnh và vị trí của nó |
| **Quay video** | Thư mục, có mở thư mục khi quay xong hay không, và thiết lập ban đầu cho mỗi lần quay: định dạng, khung hình, đếm ngược, âm thanh và chuột, ngày giờ trong video và vị trí của nó |
| **Phím tắt** | Bốn phím tắt dùng được ở bất cứ đâu |
| **Chung** | Ngôn ngữ, giao diện sáng hoặc tối, mở cùng Windows |
| **Giới thiệu** | Phiên bản, trang web và bản mới nhất |

Cài đặt nằm trong `%APPDATA%\SnapLite\settings.ini`. Nếu có `settings.ini` cạnh tệp exe thì ứng dụng dùng tệp đó, nhờ vậy mang theo được.

## Hiệu năng

| | Đo được | Phiên bản và điều kiện |
|---|---|---|
| Dung lượng tệp exe | 2,3 MB | 1.6.0 |
| Bộ nhớ riêng khi chờ | 3,5 MB | 1.5.0, mở cùng Windows |
| | 4,5–4,7 MB | 1.5.0, sau khi đóng cửa sổ hiện ra lúc mở |
| | 5,3–5,5 MB | 1.5.0, sau một lần chụp |
| CPU khi chờ | 0 ms trong 3 giây | 1.5.0 |
| Từ lúc nhấn phím tới lúc hiện màn hình chọn | 143–196 ms | bản 1.0.0, 5120×2626 qua Remote Desktop |

Các số đo khác và lý do của từng quyết định nằm trong [ghi chú thiết kế](PLAN.md) (tiếng Anh).

## Nên biết

- Windows 11 dành phím `PrtSc` cho Snipping Tool. SnapLite bắt đúng phím đó bằng một keyboard hook và chuyển tiếp mọi phím khác. Nếu bạn chọn phím tắt khác, hook không được cài.
- Vị trí từng phần của ứng dụng lấy từ Windows UI Automation, giao diện mà trình đọc màn hình dùng. Trình duyệt và các ứng dụng dựa trên trình duyệt có thể mất một hai giây mới sáng lên ở lần đầu. Một số ứng dụng, chẳng hạn game, không hỗ trợ; khi đó SnapLite chọn cả cửa sổ.
- Cửa sổ được chụp đúng như đang hiện trên màn hình, nên thứ gì nằm đè lên nó cũng có trong ảnh.
- Đã thử trên Windows 11 với một màn hình. Windows 10 và nhiều màn hình có mức thu phóng (Scale) khác nhau thì chưa được thử.

Danh sách đầy đủ nằm ở [known limitations](PLAN.md#known-limitations).

## Build từ mã nguồn

Bạn cần .NET 10 SDK và Visual Studio có bộ công cụ build C++.

```powershell
git clone https://github.com/nhutruong-struct/snap-lite.git
cd snap-lite
.\build.ps1 -Test
```

Lệnh này chạy test và ghi tệp exe vào `dist\`. Đặt biến môi trường `SNAPLITE_TRACE` thành đường dẫn một tệp để ghi lại thời gian từng bước của một lần chụp.

| Thư mục | Nội dung |
|---|---|
| `src/SnapLite/App` | Khởi động, biểu tượng và menu ở khay, phím tắt, ảnh đã ghim và cửa sổ cài đặt |
| [`src/SnapLite/Strings.cs`](src/SnapLite/Strings.cs) | Mọi câu chữ người dùng nhìn thấy |
| `src/SnapLite/Overlay` | Chọn vùng, các thanh công cụ và công cụ vẽ |
| `src/SnapLite/Imaging` | Chụp màn hình, tìm cửa sổ và từng phần của ứng dụng, tệp ảnh, biểu tượng |
| `src/SnapLite/Recording` | Quay màn hình |
| `src/SnapLite/Interop` | Khai báo Win32 và COM |
| `tests/SnapLite.Tests` | Test |
| `docs` | [Trang web](https://nhutruong-struct.github.io/snap-lite/vi/), do `tools/website/build.mjs` viết ra |
| `tools` | Công cụ vẽ biểu tượng, dựng video giới thiệu, viết trang web và biên dịch shader |

## Đóng góp

Rất hoan nghênh báo lỗi, ý tưởng và pull request.

- **Báo lỗi:** [mở một issue](https://github.com/nhutruong-struct/snap-lite/issues), ghi phiên bản Windows, số màn hình và mức thu phóng của từng màn hình (Scale trong cài đặt Windows, ví dụ 125%), và bạn đã làm gì. Thông tin từ Windows 10 và từ máy nhiều màn hình có ích nhất vì cả hai chưa được thử.
- **Mã nguồn:** với thay đổi lớn hơn một bản sửa lỗi, hãy mở issue trước. Chạy `.\build.ps1 -Test` trước khi gửi pull request. SnapLite cần giữ được sự gọn nhẹ và chạy không cần mạng, nên thay đổi nào thêm thư viện hoặc dùng mạng cần có lý do chính đáng.
- **Bản dịch:** mọi câu chữ nằm trong [Strings.cs](src/SnapLite/Strings.cs), các ngôn ngữ đặt cạnh nhau. Thiếu bản dịch là lỗi biên dịch. Câu chữ của trang web nằm trong [build.mjs](tools/website/build.mjs).
- **Video giới thiệu:** `node tools/intro-video/render.mjs` cho chính mã của SnapLite vẽ giao diện theo một kịch bản, trên một desktop dựng sẵn. Lệnh này cần Node 22 trở lên, ffmpeg trong PATH, và Edge hoặc Chrome. Chạy lại khi giao diện thay đổi, rồi chạy `node tools/website/build.mjs`.

## Giấy phép

[MIT](LICENSE)
