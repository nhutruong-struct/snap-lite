using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Overlay;
using SnapLite.Recording;

namespace SnapLite.Tests;

public unsafe class OverlayTests
{
    [Fact]
    public void Dragging_selects_the_pixels_from_corner_to_corner()
    {
        using var s = new Session();
        s.Drag(100, 100, 499, 299);
        Assert.Equal(new RectI(100, 100, 500, 300), s.C.Selection);
        s.C.KeyDown('C', ctrl: true, shift: false);
        Assert.Equal(new RectI(100, 100, 500, 300), s.Host.Copied);
    }

    [Fact]
    public void Choosing_what_to_record_offers_no_drawing_and_records_on_enter_or_the_button()
    {
        using var s = new Session(record: true);
        s.Drag(101, 51, 420, 290);
        Assert.Null(s.C.Toolbar);
        Assert.Equal([ButtonId.Record, ButtonId.Close], s.C.RecordBar!.Buttons.Select(b => b.Id).TakeLast(2).ToArray());
        Assert.False(s.C.KeyDown('B', ctrl: false, shift: false));
        Assert.False(s.C.KeyDown('C', ctrl: true, shift: false));
        Assert.False(s.C.KeyDown('S', ctrl: true, shift: false));
        Assert.Equal(default, s.Host.Copied);
        Assert.Equal(default, s.Host.Saved);
        s.C.KeyDown(Win32.VK_RETURN, ctrl: false, shift: false);
        Assert.Equal(new RectI(101, 51, 421, 291), s.Host.Recorded);

        s.Host.Recorded = default;
        s.C.KeyDown('F', ctrl: false, shift: false);
        s.Click(ButtonId.Record);
        Assert.Equal(s.Host.Monitor, s.Host.Recorded);
    }

    [Fact]
    public void What_goes_into_the_video_is_chosen_on_the_bar_with_the_mouse_or_a_key()
    {
        using var s = new Session(record: true);
        Assert.False(s.C.KeyDown('M', ctrl: false, shift: false)); // no bar yet, so nothing would show the change
        s.Drag(300, 200, 900, 600);
        s.Shot("record-bar");
        var was = RecordingSetup.Default;
        s.Click(ButtonId.Microphone);
        Assert.Equal(was with { Microphone = true }, s.Host.Setup);
        s.Click(ButtonId.SystemSound);
        s.Click(ButtonId.Pointer);
        s.Click(ButtonId.ClickMark);
        s.Click(ButtonId.ClickSound);
        Assert.Equal(was with { Microphone = true, SystemSound = false, Pointer = false, ClickMark = true, ClickSound = true }, s.Host.Setup);
        s.Shot("record-bar-changed");
        foreach (char key in "SMPHC") Assert.True(s.C.KeyDown(key, ctrl: false, shift: false));
        Assert.Equal(was, s.Host.Setup);

        var waits = new List<int>();
        for (int i = 0; i < RecordingSetup.Countdowns.Length; i++)
        {
            s.C.KeyDown('T', ctrl: false, shift: false);
            waits.Add(s.Host.Setup!.Value.Countdown);
        }
        Assert.Equal([5, 10, 0, 3], waits);
        s.Click(ButtonId.FrameRate);
        Assert.Equal(60, s.Host.Setup!.Value.Fps);
        Assert.Equal(default, s.Host.Recorded);
    }

    [Fact]
    public void A_gif_has_no_sound_and_what_was_chosen_for_videos_comes_back_with_them()
    {
        using var s = new Session(record: true);
        s.Drag(300, 200, 900, 600);
        foreach (char key in "MCRG") s.C.KeyDown(key, ctrl: false, shift: false);
        var gif = s.Host.Setup!.Value;
        Assert.True(gif.Gif);
        s.Shot("record-bar-gif");
        // Clicks and keys on what a GIF does not have change nothing.
        foreach (var id in new[] { ButtonId.SystemSound, ButtonId.Microphone, ButtonId.ClickSound, ButtonId.FrameRate }) s.Click(id);
        foreach (char key in "SMCR") s.C.KeyDown(key, ctrl: false, shift: false);
        Assert.Equal(gif, s.Host.Setup);
        Assert.Equal((GifWriter.Fps, false, false, false, true), (gif.Effective().Fps, gif.Effective().SystemSound, gif.Effective().Microphone, gif.Effective().ClickSound, gif.Effective().Pointer));
        s.Click(ButtonId.Format);
        var video = s.Host.Setup!.Value;
        Assert.Equal(RecordingSetup.Default with { Microphone = true, ClickSound = true, Fps = 60 }, video);
        Assert.Equal(video, video.Effective());
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(1.5f)]
    [InlineData(2f)]
    public void The_record_bar_stays_on_the_monitor_and_its_buttons_have_one_size(float scale)
    {
        var monitor = new RectI(0, 0, (int)(1024 * scale), (int)(768 * scale));
        RectI[] areas = [monitor, new(0, 0, 40, 40), new(monitor.R - 40, monitor.B - 40, monitor.R, monitor.B), new(200, 100, 700, 500)];
        foreach (var language in Enum.GetValues<Language>())
        {
            Strings.Language = language;
            try
            {
                foreach (var area in areas)
                {
                    var bar = new RecordBar(area, monitor, scale);
                    Assert.True(monitor.Contains(bar.Panel), $"{language} {area}: {bar.Panel}");
                    Assert.All(bar.Buttons, b => Assert.True(bar.Panel.Contains(b.Rect)));
                    for (int i = 1; i < bar.Buttons.Length; i++) Assert.True(bar.Buttons[i].Rect.L >= bar.Buttons[i - 1].Rect.R);
                    Assert.Single(bar.Buttons.Select(b => (b.Rect.Width, b.Rect.Height, b.Rect.T)).Distinct());
                }
            }
            finally { Strings.Language = Language.Vietnamese; }
        }
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(1.25f)]
    [InlineData(1.5f)]
    [InlineData(2f)]
    public void The_tooltip_says_what_a_button_does_and_follows_what_is_chosen(float scale)
    {
        using var s = new Session(record: true, scale: scale);
        s.Drag(300, 200, 900, 600);
        string Hover(ButtonId id)
        {
            var r = s.C.RecordBar!.Buttons.RectOf(id);
            s.C.MouseMove(new PointI(r.L + 3, r.T + 3));
            Assert.True(s.Host.Monitor.Contains(s.C.Tip.Rect) && !s.C.Tip.Rect.Intersects(s.C.RecordBar.Panel), $"{id}: {s.C.Tip.Rect}");
            return s.C.Tip.Text!;
        }
        foreach (var (id, _) in s.C.RecordBar!.Buttons) Assert.False(string.IsNullOrEmpty(Hover(id)), $"{id}");

        Assert.Equal("Ghi âm từ micro: đang tắt (M)", Hover(ButtonId.Microphone));
        s.Shot($"record-bar-tip-{scale}");
        s.Click(ButtonId.Microphone);
        Assert.Equal("Ghi âm từ micro: đang bật (M)", s.C.Tip.Text);
        // A key changes the text under the mouse too.
        s.C.KeyDown('M', ctrl: false, shift: false);
        Assert.Equal("Ghi âm từ micro: đang tắt (M)", s.C.Tip.Text);

        Assert.Equal("Đếm ngược 3 giây trước khi quay (T)", Hover(ButtonId.Countdown));
        s.Click(ButtonId.Countdown);
        s.Click(ButtonId.Countdown);
        Assert.Equal("Đếm ngược 10 giây trước khi quay (T)", s.C.Tip.Text);
        foreach (char key in "HCR") s.C.KeyDown(key, ctrl: false, shift: false);
        s.Shot($"record-bar-on-{scale}");
        s.Click(ButtonId.Countdown);
        Assert.Equal("Quay ngay, không đếm ngược (T)", s.C.Tip.Text);
        Assert.Equal("60 khung hình mỗi giây (R)", Hover(ButtonId.FrameRate));

        // In a GIF some choices mean nothing: the tooltip says why, and names no key.
        s.Click(ButtonId.Format);
        Assert.StartsWith("Ảnh động GIF", s.C.Tip.Text);
        s.Shot($"record-bar-off-{scale}");
        foreach (var id in new[] { ButtonId.SystemSound, ButtonId.Microphone, ButtonId.ClickSound }) Assert.Equal("Ảnh GIF không có tiếng", Hover(id));
        Assert.Equal($"{GifWriter.Fps} khung hình mỗi giây", Hover(ButtonId.FrameRate));
        s.C.MouseMove(new PointI(600, 400));
        Assert.Null(s.C.Tip.Text);
    }

    [Fact]
    public void Dragging_backwards_and_past_the_edge_stays_inside_the_image()
    {
        using var s = new Session();
        s.Drag(1200, 700, -50, -50);
        Assert.Equal(new RectI(0, 0, 1201, 701), s.C.Selection);
        s.Drag(600, 400, 5000, 5000);
        Assert.Equal(new RectI(79, 99, 1280, 800), s.C.Selection);
    }

    [Fact]
    public void Clicking_outside_keeps_the_selection_but_dragging_outside_replaces_it()
    {
        using var s = new Session();
        s.Drag(300, 300, 499, 399);
        s.Drag(50, 50, 50, 50);
        Assert.Equal(new RectI(300, 300, 500, 400), s.C.Selection);
        s.Drag(50, 50, 149, 149);
        Assert.Equal(new RectI(50, 50, 150, 150), s.C.Selection);
    }

    [Fact]
    public void Edges_and_corners_resize_and_may_cross_over()
    {
        using var s = new Session();
        s.Drag(300, 300, 499, 399);
        s.Drag(499, 350, 549, 350);
        Assert.Equal(new RectI(300, 300, 550, 400), s.C.Selection);
        s.Drag(300, 300, 250, 280);
        Assert.Equal(new RectI(250, 280, 550, 400), s.C.Selection);
        s.Drag(250, 340, 650, 340);
        Assert.Equal(new RectI(550, 280, 650, 400), s.C.Selection);
    }

    [Fact]
    public void Arrow_keys_move_and_resize()
    {
        using var s = new Session();
        s.Drag(0, 0, 99, 99);
        s.C.KeyDown(Win32.VK_LEFT, false, false);
        Assert.Equal(new RectI(0, 0, 100, 100), s.C.Selection);
        s.C.KeyDown(Win32.VK_RIGHT, false, false);
        s.C.KeyDown(Win32.VK_DOWN, false, shift: true);
        Assert.Equal(new RectI(1, 0, 101, 101), s.C.Selection);
    }

    [Theory]
    [InlineData((int)ButtonId.Pen)]
    [InlineData((int)ButtonId.Line)]
    [InlineData((int)ButtonId.Arrow)]
    [InlineData((int)ButtonId.Box)]
    [InlineData((int)ButtonId.Ellipse)]
    [InlineData((int)ButtonId.Marker)]
    [InlineData((int)ButtonId.Step)]
    [InlineData((int)ButtonId.Pixelate)]
    public void Every_drawing_tool_changes_the_image_and_undoes_exactly(int tool)
    {
        using var s = new Session();
        s.Drag(40, 60, 900, 600);
        var before = s.Snapshot();
        s.Click((ButtonId)tool);
        s.Drag(100, 100, 600, 420);
        var after = s.Snapshot();
        Assert.NotEqual(before, after);
        s.C.KeyDown('Z', ctrl: true, shift: false);
        Assert.Equal(before, s.Snapshot());
        s.C.KeyDown('Y', ctrl: true, shift: false);
        Assert.Equal(after, s.Snapshot());
    }

    /// <summary>What a shape draws outside its bounds is cut off in the picture, and stays on the screen while it is dragged.</summary>
    [Theory]
    [InlineData(1)]
    [InlineData(1.5f)]
    [InlineData(3)]
    public void No_shape_reaches_beyond_its_bounds(float scale)
    {
        const uint paper = 0x808080, color = 0xFFFF0000; // steps have a white edge
        float width = 20 * scale; // the widest there is
        var stroke = new StrokeShape(new PointI(400, 300), color, width);
        stroke.Add(new PointI(500, 350));
        stroke.Add(new PointI(420, 420));
        DragShape[] dragged = [new LineShape(new PointI(400, 300), color, width, arrow: false), new LineShape(new PointI(400, 300), color, width, arrow: true),
            new BoxShape(new PointI(400, 300), color, width), new EllipseShape(new PointI(400, 300), color, width)];
        foreach (var shape in dragged) shape.MoveEnd(new PointI(560, 420), constrain: false);
        var text = new TextShape(new PointI(400, 300), "Ậg|", color, (int)(88 * scale));
        foreach (var shape in (Shape[])[stroke, .. dragged, text, new StepShape(new PointI(400, 300), 12, color, 39 * scale)])
        {
            using var picture = new Bitmap32(1100, 900);
            picture.AsSurface().Fill(picture.Bounds, paper);
            shape.Draw(picture.AsSurface());
            var touched = new RectI(int.MaxValue, int.MaxValue, 0, 0);
            for (int y = 0; y < picture.Height; y++)
                for (int x = 0; x < picture.Width; x++)
                    if ((picture.Bits[y * picture.Width + x] & 0xFFFFFF) != paper) touched = new(Math.Min(touched.L, x), Math.Min(touched.T, y), Math.Max(touched.R, x + 1), Math.Max(touched.B, y + 1));
            Assert.True(shape.Bounds.Contains(touched), $"{shape.GetType().Name} draws at {touched}, outside {shape.Bounds}");
        }
    }

    [Fact]
    public void Typing_text_supports_vietnamese_japanese_editing_and_paste()
    {
        using var s = new Session();
        s.Drag(40, 60, 900, 600);
        var before = s.Snapshot();
        s.Click(ButtonId.Text);
        s.Drag(700, 300, 700, 300);
        Assert.True(s.C.IsTyping);
        s.Type("Lỗi ở đây 日本語x");
        s.C.KeyDown(Win32.VK_BACK, false, false);
        s.Host.Clipboard = "\r\nline 2";
        s.C.KeyDown('V', ctrl: true, shift: false);
        s.C.KeyDown('P', false, false); // a letter, not the pen shortcut
        Assert.Equal(ButtonId.Text, s.C.Tool);
        s.Shot("text-editing");
        s.C.KeyDown(Win32.VK_ESCAPE, false, false);
        Assert.False(s.C.IsTyping);
        Assert.False(s.Host.Closed);
        Assert.NotEqual(before, s.Snapshot());
        s.C.KeyDown('Z', ctrl: true, shift: false);
        Assert.Equal(before, s.Snapshot());
    }

    /// <summary>Text from a document or a web page can have ends of lines that a keyboard does not have.</summary>
    [Theory]
    [InlineData("\n")]
    [InlineData("\r\n")]
    [InlineData("\r")]
    [InlineData("\f")]
    [InlineData("\u0085")]
    [InlineData("\u2028")]
    [InlineData("\u2029")]
    public void The_caret_is_on_the_line_where_pasted_text_ends(string end)
    {
        var text = new TextEditor(new PointI(50, 40), 0xFFFF0000, 24);
        text.Insert("first" + end + "x");
        Assert.Equal(new PointI(50 + TextPainter.MeasureWidth("x", 24, typed: true), 40 + TextPainter.LineHeight(24, typed: true)), text.CaretPosition);
    }

    [Fact]
    public void Copy_includes_text_that_is_still_being_typed()
    {
        using var s = new Session();
        s.Drag(40, 60, 900, 600);
        var before = s.Snapshot();
        s.C.KeyDown('T', false, false);
        s.Drag(700, 300, 700, 300);
        s.Type("abc");
        s.Click(ButtonId.Copy);
        Assert.NotEqual(before, s.Snapshot());
        Assert.Equal(s.C.Selection, s.Host.Copied);
    }

    [Fact]
    public void Buttons_act_on_release_and_only_when_still_over_them()
    {
        using var s = new Session();
        s.Drag(100, 100, 500, 300);
        var r = s.C.Toolbar!.RectOf(ButtonId.Close);
        s.C.MouseDown(new PointI(r.L + 5, r.T + 5));
        s.C.MouseUp(new PointI(5, 5));
        Assert.False(s.Host.Closed);
        s.C.MouseDown(new PointI(r.L + 5, r.T + 5));
        Assert.False(s.Host.Closed);
        s.C.MouseUp(new PointI(r.L + 5, r.T + 5));
        Assert.True(s.Host.Closed);
    }

    [Fact]
    public void Pixelate_hides_the_text_under_it()
    {
        using var s = new Session();
        s.Drag(40, 60, 900, 600);
        s.Click(ButtonId.Pixelate);
        s.Drag(60, 80, 500, 110);
        // Every block is one flat colour.
        int block = (int)(s.Style.Width * 2 + 6);
        for (int y = 84; y < 96; y += block)
            for (int x = 84; x < 480; x += block)
                Assert.Equal(s.Pixel(x / block * block, y / block * block), s.Pixel(x / block * block + block - 1, y / block * block + block - 1));
    }

    [Fact]
    public void Palette_changes_colour_and_width()
    {
        using var s = new Session();
        s.Drag(100, 100, 900, 600);
        s.Click(ButtonId.Color);
        var c = s.C.Palette!.ColorCells[5];
        s.C.MouseDown(new PointI(c.L + 5, c.T + 5));
        Assert.Equal(PaletteLayout.Colors[5], s.Style.Color);
        Assert.Null(s.C.Palette);
        s.Click(ButtonId.Color);
        var w = s.C.Palette!.WidthCells[4];
        s.C.MouseDown(new PointI(w.L + 5, w.T + 5));
        Assert.Equal(8, s.Style.Width);
    }

    [Fact]
    public void Undo_memory_is_limited_but_the_last_step_always_remains()
    {
        using var image = new Bitmap32(200, 200);
        var history = new EditHistory(image, maxBytes: 100_000);
        for (int i = 0; i < 10; i++) history.Apply(new BoxShape(new PointI(0, 0), 0xFFFF0000, 3 + i));
        for (int i = 0; i < 3; i++)
        {
            var box = new BoxShape(new PointI(10, 10), 0xFF00FF00, 3);
            box.MoveEnd(new PointI(190, 190), false);
            history.Apply(box);
        }
        Assert.False(history.Undo().IsEmpty);
        Assert.False(history.CanUndo);
    }

    [Fact]
    public void Numbers_go_on_after_the_first_ones_can_no_longer_be_undone()
    {
        using var image = new Bitmap32(200, 200);
        var history = new EditHistory(image, maxBytes: 100_000);
        for (int n = 1; n <= 3; n++) history.Apply(new StepShape(new PointI(40 * n, 40), n, 0xFFFF0000, 10));
        var box = new BoxShape(new PointI(10, 10), 0xFF00FF00, 3);
        box.MoveEnd(new PointI(190, 190), false);
        history.Apply(box);
        Assert.Equal(3, history.LastStep);
        history.Undo();
        Assert.False(history.CanUndo);
        Assert.Equal(3, history.LastStep);
    }

    [Fact]
    public void A_key_held_down_repeats_only_what_can_be_done_again()
    {
        foreach (int key in new[] { 'A', 'R', 'F', 'Z', Win32.VK_ESCAPE }) Assert.False(OverlayController.Repeats(key, ctrl: false));
        foreach (int key in new[] { 'A', 'C', 'S', 'P', Win32.VK_ESCAPE }) Assert.False(OverlayController.Repeats(key, ctrl: true));
        foreach (int key in new[] { 'Z', 'Y', 'V' }) Assert.True(OverlayController.Repeats(key, ctrl: true));
        foreach (int key in new[] { Win32.VK_LEFT, Win32.VK_DOWN, Win32.VK_BACK, Win32.VK_DELETE }) Assert.True(OverlayController.Repeats(key, ctrl: false));
    }

    [Fact]
    public void The_input_method_can_be_turned_off_and_on_again()
    {
        nint hwnd = Win32.CreateWindowExW(0, "STATIC", "", Win32.WS_POPUP, 0, 0, 10, 10, 0, 0, Win32.GetModuleHandleW(0), 0);
        bool HasIme()
        {
            nint context = Win32.ImmGetContext(hwnd);
            if (context != 0) Win32.ImmReleaseContext(hwnd, context);
            return context != 0;
        }
        try
        {
            Assert.True(HasIme());
            Win32.EnableIme(hwnd, false);
            Assert.False(HasIme());
            Win32.EnableIme(hwnd, true);
            Assert.True(HasIme());
        }
        finally { Win32.DestroyWindow(hwnd); }
    }

    /// <summary>
    /// The real window repaints only the areas the controller reports. If one were missed the user would see
    /// leftovers, so replay a session both ways and compare.
    /// </summary>
    [Theory]
    [InlineData(1f)]
    [InlineData(1.75f)]
    public void Repainting_only_dirty_areas_gives_the_same_picture_as_repainting_everything(float scale)
    {
        using var s = new Session(scale: scale, windows: [new(300, 100, 900, 500), new(0, 50, 1100, 800)], last: new(700, 420, 1100, 700),
            stamp: new Stamp(scale > 1 ? StampPlace.TopLeft : StampPlace.Bottom) { Time = new DateTime(2026, 12, 24, 9, 5, 7) });
        using var screen = s.Render();
        s.Host.Dirty.Clear();
        int step = 0;
        void Check(Action action)
        {
            action();
            foreach (var r in s.Host.Dirty) s.C.Paint(screen.AsSurface().Clip(r));
            s.Host.Dirty.Clear();
            using var full = s.Render();
            var a = new Span<uint>(screen.Bits, screen.Width * screen.Height);
            var b = new Span<uint>(full.Bits, full.Width * full.Height);
            int same = a.CommonPrefixLength(b);
            Assert.True(same == a.Length, $"step {step}: different at ({same % screen.Width},{same / screen.Width})");
            step++;
        }
        void Drag(int x1, int y1, int x2, int y2)
        {
            Check(() => s.C.MouseDown(new PointI(x1, y1)));
            for (int i = 1; i <= 6; i++) { int k = i; Check(() => s.C.MouseMove(new PointI(x1 + (x2 - x1) * k / 6, y1 + (y2 - y1) * k * k / 36))); }
            Check(() => s.C.MouseUp(new PointI(x2, y2)));
        }

        foreach (var (x, y) in new[] { (50, 10), (150, 60), (400, 200), (850, 480), (1200, 400), (1240, 40), (640, 35), (1279, 799), (0, 0), (400, 200) }) Check(() => s.C.MouseMove(new PointI(x, y)));
        Check(() => s.C.KeyDown('C', false, false)); // the colour is copied
        Check(() => s.C.MouseMove(new PointI(401, 200)));
        Check(() => s.C.RegionsFound(1, [new(302, 102, 898, 498), new(310, 140, 700, 490), new(320, 190, 480, 220)]));
        foreach (int steps in new[] { -1, 1, 1, -2 }) Check(() => s.C.Wheel(steps));
        Check(() => s.C.RegionsFound(1, [new(310, 140, 700, 490)]));
        Check(() => s.C.Wheel(3));
        Drag(400, 200, 402, 201);
        Assert.Equal(new RectI(300, 100, 900, 500), s.C.Selection);
        Check(() => s.C.MouseMove(new PointI(150, 700)));
        Check(s.C.RightClick);
        Drag(200, 150, 800, 600);
        Drag(400, 400, 300, 350);
        Drag(s.C.Selection.R - 1, 400, 900, 400);
        foreach (var key in "PLAREHNB")
        {
            Check(() => s.C.KeyDown(key, false, false));
            Drag(250, 200, 600, 420);
            Check(() => s.C.Wheel(1));
        }
        Check(() => s.C.KeyDown('T', false, false));
        Check(() => s.C.MouseDown(new PointI(300, 300)));
        Check(() => s.C.MouseUp(new PointI(300, 300)));
        foreach (char ch in "Note\rẤn 押す") Check(() => s.C.Char(ch));
        Check(() => s.C.BlinkCaret());
        Check(() => s.C.KeyDown(Win32.VK_HOME, false, false));
        Check(() => s.C.KeyDown(Win32.VK_DELETE, false, false));
        Check(() => s.C.Wheel(-2));
        Check(() => s.Click(ButtonId.Color));
        Check(() => s.C.MouseMove(new PointI(s.C.Palette!.ColorCells[3].L + 3, s.C.Palette!.ColorCells[3].T + 3)));
        Check(() => s.C.MouseDown(new PointI(s.C.Palette!.ColorCells[3].L + 3, s.C.Palette!.ColorCells[3].T + 3)));
        foreach (var b in s.C.Toolbar!.Buttons) Check(() => s.C.MouseMove(new PointI(b.Rect.L + 4, b.Rect.T + 4)));
        for (int i = 0; i < 9; i++) Check(() => s.C.KeyDown('Z', true, false));
        for (int i = 0; i < 4; i++) Check(() => s.C.KeyDown('Y', true, false));
        Check(() => s.C.KeyDown('A', true, false));
        Check(() => s.C.KeyDown(Win32.VK_RIGHT, false, false));
        Check(s.C.RightClick);
        Check(() => s.C.MouseMove(new PointI(400, 200)));
        Check(() => s.C.KeyDown('R', false, false));
        Assert.Equal(new RectI(700, 420, 1100, 700), s.C.Selection);
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(1.25f)]
    public void The_same_holds_while_choosing_what_to_record(float scale)
    {
        using var s = new Session(scale: scale, windows: [new(300, 100, 900, 500)], record: true, last: new(5, 5, 900, 90));
        using var screen = s.Render();
        s.Host.Dirty.Clear();
        void Check(Action action)
        {
            action();
            foreach (var r in s.Host.Dirty) s.C.Paint(screen.AsSurface().Clip(r));
            s.Host.Dirty.Clear();
            using var full = s.Render();
            Assert.True(new Span<uint>(screen.Bits, screen.Width * screen.Height).SequenceEqual(new Span<uint>(full.Bits, full.Width * full.Height)));
        }
        foreach (var (x, y) in new[] { (50, 700), (600, 300), (640, 30), (600, 300) }) Check(() => s.C.MouseMove(new PointI(x, y)));
        Check(() => s.C.MouseDown(new PointI(200, 200)));
        foreach (var (x, y) in new[] { (300, 300), (1000, 700), (900, 500) }) Check(() => s.C.MouseMove(new PointI(x, y)));
        Check(() => s.C.MouseUp(new PointI(900, 500)));
        foreach (var b in s.C.RecordBar!.Buttons.SkipLast(1)) Check(() => s.C.MouseMove(new PointI(b.Rect.L + 4, b.Rect.T + 4)));
        foreach (char key in "SMPHCTRGGR") Check(() => s.C.KeyDown(key, false, false));
        Check(s.C.RightClick);
        Check(() => s.C.KeyDown('R', false, false));
    }

    [Fact]
    public void The_magnifier_follows_the_mouse_while_aiming_and_copies_the_colour()
    {
        using var s = new Session();
        s.C.MouseMove(new PointI(640, 20));
        Assert.True(s.C.MagnifierPanel.IsEmpty); // over the start bar there is nothing to aim at
        s.C.MouseMove(new PointI(20, 20));
        s.Shot("magnifier");
        Assert.False(s.C.MagnifierPanel.Contains(new PointI(20, 20)));
        Assert.True(s.C.KeyDown('C', ctrl: false, shift: false));
        Assert.Equal("#2B579A", s.Host.Clipboard);
        s.Shot("magnifier-copied");
        foreach (var corner in new[] { new PointI(0, 799), new PointI(1279, 0), new PointI(1279, 799) })
        {
            s.C.MouseMove(corner);
            Assert.True(s.Host.Monitor.Contains(s.C.MagnifierPanel) && !s.C.MagnifierPanel.Contains(corner), $"{corner}: {s.C.MagnifierPanel}");
        }

        s.C.MouseDown(new PointI(200, 200));
        s.C.MouseMove(new PointI(600, 500));
        Assert.False(s.C.MagnifierPanel.IsEmpty);
        s.C.MouseUp(new PointI(600, 500));
        Assert.True(s.C.MagnifierPanel.IsEmpty);
        s.C.MouseDown(new PointI(400, 300)); // moving all of it needs no aim
        s.C.MouseMove(new PointI(420, 320));
        Assert.True(s.C.MagnifierPanel.IsEmpty);
        s.C.MouseUp(new PointI(420, 320));
        s.C.MouseDown(new PointI(620, 520));
        s.C.MouseMove(new PointI(640, 540));
        Assert.False(s.C.MagnifierPanel.IsEmpty);
    }

    [Fact]
    public void The_last_area_can_be_chosen_again_with_the_button_or_a_key()
    {
        var last = new RectI(100, 200, 700, 600);
        using var s = new Session(last: last);
        s.C.MouseMove(new PointI(900, 500));
        s.Shot("start-last");
        s.Click(ButtonId.LastArea);
        Assert.Equal(last, s.C.Selection);
        Assert.NotNull(s.C.Toolbar);
        s.C.RightClick();
        s.C.KeyDown('R', ctrl: false, shift: false);
        Assert.Equal(last, s.C.Selection);
        s.C.KeyDown('R', ctrl: false, shift: false);
        Assert.Equal(ButtonId.Box, s.C.Tool); // the same key is a tool once something is selected

        // Partly on a monitor that is gone since: what is left of it. Without one there is no button.
        using var cut = new Session(last: new RectI(1000, 700, 1600, 1100));
        cut.C.KeyDown('R', ctrl: false, shift: false);
        Assert.Equal(new RectI(1000, 700, 1280, 800), cut.C.Selection);
        using var none = new Session(last: new RectI(3000, 0, 3100, 100));
        none.C.MouseMove(new PointI(900, 500));
        Assert.DoesNotContain(none.C.Start!.Buttons, b => b.Id == ButtonId.LastArea);
        none.C.KeyDown('R', ctrl: false, shift: false);
        Assert.True(none.C.Selection.IsEmpty);
    }

    [Fact]
    public void Steps_are_numbered_one_after_the_other_also_after_undo()
    {
        using var s = new Session();
        s.Drag(100, 100, 1000, 600);
        s.C.KeyDown('N', ctrl: false, shift: false);
        for (int i = 0; i < 3; i++) s.Drag(200 + i * 100, 300, 200 + i * 100, 300);
        var three = s.Snapshot();
        s.Click(ButtonId.Undo);
        Assert.NotEqual(three, s.Snapshot());
        s.Click(ButtonId.Redo);
        Assert.Equal(three, s.Snapshot());
        s.Click(ButtonId.Undo);
        s.Drag(400, 300, 400, 300);
        Assert.Equal(three, s.Snapshot()); // a 3 again, not a 4
        // It can be put in its place before the button is let go.
        s.C.MouseDown(new PointI(500, 500));
        s.C.MouseMove(new PointI(600, 400));
        s.C.MouseUp(new PointI(600, 400));
        Assert.NotEqual(three[400 * 1280 + 590], s.Snapshot()[400 * 1280 + 590]);
        Assert.Equal(three[500 * 1280 + 500], s.Snapshot()[500 * 1280 + 500]);
    }

    [Fact]
    public void Pinning_takes_the_selection_with_its_drawings()
    {
        using var s = new Session();
        s.C.KeyDown('P', ctrl: true, shift: false);
        Assert.Equal(default, s.Host.Pinned);
        s.Drag(100, 100, 499, 299);
        s.Click(ButtonId.Pin);
        Assert.Equal(new RectI(100, 100, 500, 300), s.Host.Pinned);
        s.Host.Pinned = default;
        s.C.KeyDown('P', ctrl: true, shift: false);
        Assert.Equal(new RectI(100, 100, 500, 300), s.Host.Pinned);
        Assert.Equal(ButtonId.None, s.C.Tool); // not the pen
    }

    private static readonly RectI s_front = new(300, 100, 900, 500), s_back = new(0, 50, 1100, 800);

    [Fact]
    public void Clicking_selects_the_front_window_under_the_mouse()
    {
        using var s = new Session(windows: [s_front, s_back]);
        s.C.MouseMove(new PointI(1200, 20));
        Assert.True(s.C.Target.IsEmpty);
        s.C.MouseMove(new PointI(100, 700));
        Assert.Equal(s_back, s.C.Target);
        s.C.MouseMove(new PointI(500, 300));
        Assert.Equal(s_front, s.C.Target);
        s.Shot("window-target");

        s.C.MouseDown(new PointI(500, 300));
        s.C.MouseMove(new PointI(503, 304)); // a click is rarely perfectly still
        s.C.MouseUp(new PointI(503, 304));
        Assert.Equal(s_front, s.C.Selection);
        Assert.True(s.C.Target.IsEmpty);
        Assert.NotNull(s.C.Toolbar);
        s.C.KeyDown(Win32.VK_RETURN, false, false);
        Assert.Equal(s_front, s.Host.Copied);
    }

    [Fact]
    public void Regions_inside_a_window_can_be_picked_and_resized_with_the_wheel()
    {
        RectI side = new(300, 140, 500, 500), item = new(310, 200, 490, 230), page = new(500, 140, 900, 500);
        using var s = new Session(windows: [s_front, s_back]);
        void Move(int x, int y, params RectI[] regions)
        {
            s.C.MouseMove(new PointI(x, y));
            Assert.Equal(((nint)1, new PointI(x, y)), s.Host.Asked);
            s.C.RegionsFound(1, regions);
        }

        s.C.MouseMove(new PointI(400, 210));
        Assert.Equal(s_front, s.C.Target); // until the app has answered
        Move(400, 210, new(302, 102, 898, 498), side, item);
        Assert.Equal(side, s.C.Target); // not the small item, nor the layer that is as good as the window
        s.C.Wheel(-1);
        Assert.Equal(item, s.C.Target);
        s.C.Wheel(-5);
        Assert.Equal(item, s.C.Target);
        s.C.Wheel(1);
        Assert.Equal(side, s.C.Target);
        s.Shot("region-target");
        Move(700, 300, page);
        Assert.Equal(page, s.C.Target);

        // The whole window, once chosen, stays chosen while the mouse moves around in it.
        s.C.Wheel(1);
        Assert.Equal(s_front, s.C.Target);
        Move(400, 210, side, item);
        Assert.Equal(s_front, s.C.Target);
        // It ends with the window, and a late answer about that window changes nothing.
        s.C.MouseMove(new PointI(100, 700));
        s.C.RegionsFound(1, [side]);
        Assert.Equal(s_back, s.C.Target);

        Move(400, 210, side, item);
        s.C.MouseDown(new PointI(400, 210));
        s.C.RegionsFound(1, [page]); // an answer while the button is down does not swap the target
        s.C.MouseUp(new PointI(400, 210));
        Assert.Equal(side, s.C.Selection);
        s.C.RegionsFound(1, [page]);
        Assert.Equal(side, s.C.Selection);
        Assert.True(s.C.Target.IsEmpty);
    }

    [Fact]
    public void The_A_key_selects_the_whole_window_and_after_that_the_arrow_tool()
    {
        using var s = new Session(windows: [s_front, s_back]);
        s.C.KeyDown('A', false, false);
        Assert.True(s.C.Selection.IsEmpty); // the mouse has not been over a window yet
        s.C.MouseMove(new PointI(400, 210));
        s.C.RegionsFound(1, [new(300, 140, 500, 500)]);
        s.C.KeyDown('A', false, false);
        Assert.Equal(s_front, s.C.Selection);
        Assert.Equal(ButtonId.None, s.C.Tool);
        s.C.KeyDown('A', false, false);
        Assert.Equal(ButtonId.Arrow, s.C.Tool);
    }

    [Fact]
    public void Dragging_inside_a_window_still_selects_a_region()
    {
        using var s = new Session(windows: [s_front, s_back]);
        s.Drag(400, 200, 600, 350);
        Assert.Equal(new RectI(400, 200, 601, 351), s.C.Selection);
    }

    [Fact]
    public void A_drag_so_fast_that_no_move_was_reported_still_selects_a_region()
    {
        using var s = new Session(windows: [s_front, s_back]);
        s.C.MouseMove(new PointI(400, 200));
        s.C.MouseDown(new PointI(400, 200));
        s.C.MouseUp(new PointI(600, 350));
        Assert.Equal(new RectI(400, 200, 601, 351), s.C.Selection);
    }

    [Fact]
    public void Clicking_where_there_is_no_window_selects_nothing()
    {
        using var s = new Session(windows: [s_front]);
        s.Drag(50, 50, 50, 50);
        Assert.True(s.C.Selection.IsEmpty);
        Assert.False(s.Host.Closed);
    }

    [Fact]
    public void Start_bar_and_keys_select_the_full_screen_with_or_without_the_taskbar()
    {
        var all = new RectI(0, 0, 1280, 800);
        var work = all with { B = 800 - FakeHost.TaskbarHeight };
        foreach (var (button, key, expected) in new[] { (ButtonId.FullScreen, 'F', all), (ButtonId.NoTaskbar, 'W', work) })
        {
            using var s = new Session(windows: [s_front, all]);
            s.C.MouseMove(new PointI(1200, 700));
            Assert.Equal(all, s.C.Target);
            var r = s.C.Start!.Buttons.RectOf(button);
            s.C.MouseMove(new PointI(r.L + 3, r.T + 3));
            Assert.True(s.C.Target.IsEmpty); // the bar covers the windows behind it
            Assert.Equal(CursorKind.Hand, s.Host.Cursor);
            s.Shot($"start-{button}");
            s.Click(button);
            Assert.Equal(expected, s.C.Selection);
            Assert.Null(s.C.Start);

            s.C.RightClick();
            Assert.NotNull(s.C.Start);
            s.C.KeyDown(key, false, false);
            Assert.Equal(expected, s.C.Selection);
        }
    }

    [Fact]
    public void Right_click_returns_to_choosing_and_keeps_drawings()
    {
        using var s = new Session(windows: [s_front, s_back]);
        s.Drag(500, 300, 500, 300);
        s.Click(ButtonId.Box);
        s.Drag(400, 200, 600, 350);
        uint drawn = s.Pixel(500, 200);

        s.C.MouseMove(new PointI(100, 700));
        s.C.RightClick();
        Assert.True(s.C.Selection.IsEmpty);
        Assert.Null(s.C.Toolbar);
        Assert.Equal(s_back, s.C.Target);
        Assert.Equal(drawn, s.Pixel(500, 200));

        s.Drag(100, 700, 100, 700);
        Assert.Equal(s_back, s.C.Selection);
        s.C.RightClick();
        s.C.RightClick();
        Assert.True(s.Host.Closed);
    }

    [Theory]
    [InlineData(1f)]
    [InlineData(2f)]
    public void The_toolbar_and_the_palette_stay_on_the_monitor(float scale)
    {
        var monitor = new RectI(0, 0, 2560, 1440);
        for (int x = 0; x < 2560; x += 160)
            for (int y = 0; y < 1440; y += 120)
                foreach (var (w, h) in new[] { (5, 5), (120, 40), (900, 700), (2560, 1440) })
                {
                    var sel = RectI.FromSize(x, y, w, h).Intersect(monitor);
                    var ui = new ToolbarLayout(sel, monitor, scale);
                    Assert.True(monitor.Contains(ui.Panel), $"{sel}");
                    var palette = new PaletteLayout(ui.RectOf(ButtonId.Color), ui.Panel, monitor, scale);
                    Assert.True(monitor.Contains(palette.Panel) && !palette.Panel.Intersects(ui.Panel), $"{sel}");
                    // Not over what is selected, unless there is no other place.
                    if (sel.B + 100 * scale < monitor.B || sel.T > 100 * scale) Assert.False(ui.Panel.Intersects(sel), $"{sel}");
                }
        var small = new RectI(0, 0, (int)(1024 * scale), (int)(768 * scale));
        foreach (var language in Enum.GetValues<Language>())
        {
            Strings.Language = language;
            try
            {
                var ui = new ToolbarLayout(small, small, scale);
                Assert.True(small.Contains(ui.Panel) && ui.Buttons.All(b => ui.Panel.Contains(b.Rect)), $"{language}: {ui.Panel}");
                for (int i = 1; i < ui.Buttons.Length; i++) Assert.True(ui.Buttons[i].Rect.L >= ui.Buttons[i - 1].Rect.R);
            }
            finally { Strings.Language = Language.Vietnamese; }
        }
    }

    [Fact]
    public void Shots()
    {
        using var s = new Session();
        s.Drag(150, 120, 860, 620);
        s.Click(ButtonId.Arrow); s.Drag(700, 200, 520, 262);
        s.Click(ButtonId.Box); s.Drag(200, 250, 500, 290);
        s.Click(ButtonId.Marker); s.Drag(170, 187, 480, 187);
        s.Click(ButtonId.Pixelate); s.Drag(170, 350, 480, 385);
        s.Click(ButtonId.Line); s.Drag(200, 480, 520, 480);
        s.Click(ButtonId.Ellipse); s.Drag(560, 400, 760, 470);
        s.Click(ButtonId.Step); s.Drag(180, 270, 180, 270); s.Drag(180, 370, 180, 370); s.Drag(180, 480, 180, 480);
        s.Click(ButtonId.Pen);
        s.C.MouseDown(new PointI(560, 520));
        for (int i = 0; i <= 40; i++) s.C.MouseMove(new PointI(560 + i * 6, 520 + (int)(35 * Math.Sin(i / 4.0))));
        s.C.MouseUp(new PointI(800, 520));
        s.Click(ButtonId.Text);
        s.Drag(620, 330, 620, 330);
        s.Type("Check this");
        s.C.KeyDown(Win32.VK_ESCAPE, false, false);
        s.C.MouseMove(new PointI(s.C.Toolbar!.RectOf(ButtonId.Pin).L + 5, s.C.Toolbar.RectOf(ButtonId.Pin).T + 5));
        s.Shot("tools-100");
        s.Click(ButtonId.Color);
        s.Shot("palette-100");

        using var big = new Session(1600, 1000, scale: 2);
        big.Drag(300, 200, 1200, 800);
        big.Click(ButtonId.Marker);
        big.Drag(400, 300, 1000, 300);
        big.Click(ButtonId.Color);
        big.Shot("palette-200");
        big.C.KeyDown('A', true, false);
        big.Shot("fullscreen-200");
    }
}
