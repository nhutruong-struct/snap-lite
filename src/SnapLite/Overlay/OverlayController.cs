using SnapLite.Imaging;
using SnapLite.Interop;
using SnapLite.Recording;

namespace SnapLite.Overlay;

internal enum CursorKind { Arrow, Cross, Hand, Move, SizeNS, SizeWE, SizeNWSE, SizeNESW, Text }

/// <summary>What the controller needs from the window that hosts it.</summary>
internal interface IOverlayHost
{
    void Invalidate(RectI area);
    void SetCursor(CursorKind cursor);
    /// <summary>
    /// The monitor showing most of the area, in image coordinates: all of it, the part without the taskbar, and its
    /// scale (1 = 96 dpi).
    /// </summary>
    (RectI Bounds, RectI Work, float Scale) MonitorAt(RectI area);
    /// <summary>Looks for the regions of an app at a point and reports them with <see cref="OverlayController.RegionsFound"/>.</summary>
    void FindRegions(AppWindow window, PointI p);
    string? ClipboardText();
    void Copy(RectI area);
    void Save(RectI area);
    /// <summary>The user changed what goes into the video.</summary>
    void SetupChanged(RecordingSetup setup);
    /// <summary>Closes the overlay and records the area.</summary>
    void Record(RectI area);
    void Close();
}

/// <summary>Colour and width choices, kept between captures.</summary>
internal sealed class DrawingStyle
{
    public uint Color { get; set; } = 0xFFFF3B30;
    public uint MarkerColor { get; set; } = 0xFFFFD60A;
    public int Width { get; set; } = 3;
}

/// <summary>All behaviour of the capture overlay. Knows nothing about windows, so tests can drive it.</summary>
internal sealed class OverlayController : IDisposable
{
    private const int MinWidth = 1, MaxWidth = 20;

    private readonly Bitmap32 _image;
    private readonly DrawingStyle _style;
    private readonly IOverlayHost _host;
    private readonly SelectionModel _selection;
    private readonly EditHistory _history;
    private readonly List<AppWindow> _windows;
    /// <summary>What goes into the video, or null when taking a picture.</summary>
    private RecordingSetup? _setup;

    private ButtonId _tool, _hover, _pressed;
    private Shape? _drawing;
    private TextEditor? _text;
    private StartBar? _start;
    private ToolbarLayout? _ui;
    private RecordBar? _recordBar;
    private PaletteLayout? _palette;
    private (string Text, RectI Rect) _label, _tip;
    private PointI _mouse;
    private RectI _monitor, _target;
    private AppWindow _window;
    // The window under the mouse and the regions in it that contain the mouse, from large to small.
    private RectI[] _regions = [];
    // How far the user turned the wheel away from the region that was suggested; below zero is larger.
    private int _zoom;
    private float _scale = 1;

    /// <param name="image">The captured screen; the controller disposes it.</param>
    /// <param name="style">Colour and width, written back when the user changes them.</param>
    /// <param name="host">The window showing the overlay.</param>
    /// <param name="windows">App windows from front to back, which a click selects.</param>
    /// <param name="setup">Set to choose an area to record: no drawing tools, but what goes into the video.</param>
    public OverlayController(Bitmap32 image, DrawingStyle style, IOverlayHost host, List<AppWindow>? windows = null, RecordingSetup? setup = null)
    {
        _setup = setup;
        _windows = windows ?? [];
        _image = image;
        _style = style;
        _host = host;
        _selection = new SelectionModel(image.Bounds);
        _history = new EditHistory(image);
    }

    public Bitmap32 Image => _image;
    public RectI Selection => _selection.Rect;
    /// <summary>The window, or the region in it, that a click would select.</summary>
    public RectI Target => _target;
    public StartBar? Start => _start;
    public ButtonId Tool => _tool;
    public ToolbarLayout? Toolbars => _ui;
    public RecordBar? RecordBar => _recordBar;
    public PaletteLayout? Palette => _palette;
    public bool IsTyping => _text != null;
    public PointI CaretPosition => _text?.CaretPosition ?? default;
    public int TextSize => (int)((_style.Width * 4 + 8) * _scale);

    private bool IsBusy => _selection.IsDragging || _drawing != null;
    private uint ToolColor
    {
        get => _tool == ButtonId.Marker ? _style.MarkerColor : _style.Color;
        set { if (_tool == ButtonId.Marker) _style.MarkerColor = value; else _style.Color = value; }
    }

    // ---- mouse

    public void MouseDown(PointI p)
    {
        _mouse = p;
        UpdateStart(); // a tap on a touch screen comes without a move before it
        if (_palette != null && _palette.Panel.Contains(p)) { PickFromPalette(p); return; }
        _pressed = ButtonAt(p);
        if (_pressed != ButtonId.None) return;
        ClosePalette();
        if (IsOnBar(p)) return;

        var zone = ZoneAt(p);
        if (_text != null)
        {
            if (_text.Bounds.Contains(p)) return;
            CommitText();
        }
        SetTip(default);

        if (zone == HitZone.Inside && _tool != ButtonId.None) BeginDrawing(p);
        else if (zone == HitZone.Inside) ChangeSelection(() => _selection.BeginMove(p));
        else if (zone != HitZone.None) ChangeSelection(() => _selection.BeginResize(p, zone));
        // With a tool picked, a click just outside the selection is a slip, not a request to start over.
        else if (_tool == ButtonId.None) ChangeSelection(() => _selection.BeginNew(p));
    }

    public void MouseMove(PointI p, bool shift = false)
    {
        _mouse = p;
        if (_selection.IsDragging)
        {
            ChangeSelection(() => _selection.DragTo(p));
        }
        else if (_drawing is StrokeShape stroke)
        {
            InvalidateInSelection(stroke.Add(p));
        }
        else if (_drawing is DragShape shape)
        {
            var before = shape.Bounds;
            shape.MoveEnd(p, shift);
            InvalidateInSelection(before.Union(shape.Bounds));
        }
        else
        {
            UpdateStart();
            SetHover(ButtonAt(p));
            if (_palette != null) _host.Invalidate(_palette.Panel);
        }
        _host.SetCursor(CursorAt(p));
    }

    public void MouseUp(PointI p, bool shift = false)
    {
        if (_pressed != ButtonId.None)
        {
            // Buttons act on release, so the click never lands in the window behind a closed overlay.
            var id = _pressed;
            _pressed = ButtonId.None;
            if (ButtonAt(p) == id) Press(id);
            return;
        }
        if (_selection.IsDragging)
        {
            ChangeSelection(() =>
            {
                _selection.DragTo(p);
                _selection.EndDrag();
                if (!_selection.HasSelection) _selection.Set(_target); // a click, not a drag
            });
        }
        else if (_drawing != null)
        {
            MouseMove(p, shift);
            var shape = _drawing;
            _drawing = null;
            // A click without a drag leaves a dot with the pen, but nothing useful with the other tools.
            if (shape is StrokeShape || shape is DragShape d && (Math.Abs(d.End.X - d.Start.X) > 2 || Math.Abs(d.End.Y - d.Start.Y) > 2))
                _host.Invalidate(_history.Apply(shape));
            else InvalidateInSelection(shape.Bounds);
            InvalidateButton(ButtonId.Undo);
        }
        _host.SetCursor(CursorAt(p));
    }

    /// <summary>Goes back to choosing what to capture, or closes when nothing is chosen yet. Drawings stay in the image.</summary>
    public void RightClick()
    {
        if (IsBusy) return;
        if (!_selection.HasSelection) { _host.Close(); return; }
        CommitText();
        _tool = ButtonId.None;
        ChangeSelection(_selection.Clear);
        _host.SetCursor(CursorAt(_mouse));
    }

    /// <summary>The mouse was taken away mid-drag, for example by a system dialog.</summary>
    public void CancelDrag()
    {
        if (_selection.IsDragging) ChangeSelection(_selection.EndDrag);
        if (_drawing == null) return;
        var area = _drawing.Bounds;
        _drawing = null;
        InvalidateInSelection(area);
    }

    public void Wheel(int steps)
    {
        if (!_selection.HasSelection && !IsBusy) ZoomRegion(steps);
        if (_tool == ButtonId.None || _drawing != null) return;
        SetWidth(_style.Width + steps);
    }

    private void BeginDrawing(PointI p)
    {
        float width = _style.Width * _scale;
        uint color = ToolColor;
        if (_tool == ButtonId.Text)
        {
            _text = new TextEditor(new PointI(p.X, p.Y - TextPainter.LineHeight(TextSize, typed: true) / 2), color, TextSize);
            InvalidateInSelection(_text.Bounds);
            return;
        }
        _drawing = _tool switch
        {
            ButtonId.Pen => new StrokeShape(p, color, width),
            ButtonId.Marker => new StrokeShape(p, 0x66000000 | color & 0xFFFFFF, (_style.Width * 4 + 8) * _scale),
            ButtonId.Line => new LineShape(p, color, width, arrow: false),
            ButtonId.Arrow => new LineShape(p, color, width, arrow: true),
            ButtonId.Box => new BoxShape(p, color, width),
            _ => new PixelateShape(p, _image, (int)((_style.Width * 2 + 6) * _scale)),
        };
        InvalidateInSelection(_drawing.Bounds);
    }

    // ---- keyboard

    /// <summary>Handles a key press; returns false when the key means nothing here.</summary>
    public bool KeyDown(int vk, bool ctrl, bool shift)
    {
        if (vk == Win32.VK_ESCAPE)
        {
            if (IsBusy) CancelDrag();
            else if (_palette != null) ClosePalette();
            else if (_text != null) CommitText();
            else _host.Close();
            return true;
        }
        if (IsBusy) return false;
        if (_setup != null) return RecordKey(vk, ctrl, shift);
        if (ctrl) return CtrlKey(vk, shift);
        if (_text != null) return TextKey(vk);

        switch (vk)
        {
            case Win32.VK_RETURN: Copy(); return true;
            case Win32.VK_LEFT: MoveSelection(-1, 0, shift); return true;
            case Win32.VK_RIGHT: MoveSelection(1, 0, shift); return true;
            case Win32.VK_UP: MoveSelection(0, -1, shift); return true;
            case Win32.VK_DOWN: MoveSelection(0, 1, shift); return true;
            case 'P': return Toggle(ButtonId.Pen);
            case 'L': return Toggle(ButtonId.Line);
            case 'A' when !_selection.HasSelection: SelectWindow(); return true;
            case 'A': return Toggle(ButtonId.Arrow);
            case 'R': return Toggle(ButtonId.Box);
            case 'H': return Toggle(ButtonId.Marker);
            case 'T': return Toggle(ButtonId.Text);
            case 'B': return Toggle(ButtonId.Pixelate);
            case 'F': SelectMonitor(taskbar: true); return true;
            case 'W': SelectMonitor(taskbar: false); return true;
            default: return false;
        }
    }

    /// <summary>Choosing what to record: selecting works as usual, but there is nothing to draw, copy or save.</summary>
    private bool RecordKey(int vk, bool ctrl, bool shift)
    {
        switch (vk)
        {
            case 'A' when ctrl: SelectAll(); return true;
            case Win32.VK_RETURN when !ctrl: Record(); return true;
            case Win32.VK_LEFT when !ctrl: MoveSelection(-1, 0, shift); return true;
            case Win32.VK_RIGHT when !ctrl: MoveSelection(1, 0, shift); return true;
            case Win32.VK_UP when !ctrl: MoveSelection(0, -1, shift); return true;
            case Win32.VK_DOWN when !ctrl: MoveSelection(0, 1, shift); return true;
            case 'A' when !ctrl && !_selection.HasSelection: SelectWindow(); return true;
            case 'F' when !ctrl: SelectMonitor(taskbar: true); return true;
            case 'W' when !ctrl: SelectMonitor(taskbar: false); return true;
            // Only while the bar shows what the key does.
            case var _ when !ctrl && _recordBar != null && RecordBar.ChoiceFor(vk) is not ButtonId.None and var choice: ChangeSetup(choice); return true;
            default: return false;
        }
    }

    private void ChangeSetup(ButtonId choice)
    {
        if (_setup is not { } setup) return;
        _setup = RecordBar.Change(choice, setup);
        InvalidateButton(choice);
        _host.SetupChanged(_setup.Value);
    }

    private void Record()
    {
        if (_selection.HasSelection) _host.Record(_selection.Rect);
    }

    /// <summary>Text typed by the user, one UTF-16 unit at a time.</summary>
    public void Char(char c)
    {
        if (_text == null) return;
        if (c == '\r') EditText(t => t.Insert("\n"));
        else if (c >= ' ' && c != 127) EditText(t => t.Insert(c.ToString()));
    }

    public void BlinkCaret()
    {
        if (_text == null) return;
        _text.CaretVisible = !_text.CaretVisible;
        InvalidateInSelection(_text.Bounds);
    }

    private bool CtrlKey(int vk, bool shift)
    {
        switch (vk)
        {
            case 'C': Copy(); return true;
            case 'S': Save(); return true;
            case 'A': SelectAll(); return true;
            case 'Z' when shift: Repaint(_history.Redo()); return true;
            case 'Z': Undo(); return true;
            case 'Y': Repaint(_history.Redo()); return true;
            case 'V' when _text != null && _host.ClipboardText() is { } s: EditText(t => t.Insert(s)); return true;
            default: return false;
        }
    }

    private bool TextKey(int vk)
    {
        Action<TextEditor>? edit = vk switch
        {
            Win32.VK_BACK => t => t.Backspace(),
            Win32.VK_DELETE => t => t.Delete(),
            Win32.VK_LEFT => t => t.Left(),
            Win32.VK_RIGHT => t => t.Right(),
            Win32.VK_HOME => t => t.Home(),
            Win32.VK_END => t => t.End(),
            _ => null,
        };
        if (edit != null) EditText(edit);
        return edit != null;
    }

    private void EditText(Action<TextEditor> edit)
    {
        var before = _text!.Bounds;
        edit(_text);
        _text.CaretVisible = true;
        InvalidateInSelection(before.Union(_text.Bounds));
    }

    private void CommitText()
    {
        if (_text == null) return;
        var text = _text;
        _text = null;
        InvalidateInSelection(text.Bounds);
        if (string.IsNullOrWhiteSpace(text.Text)) return;
        _host.Invalidate(_history.Apply(text.ToShape()));
        InvalidateButton(ButtonId.Undo);
    }

    // ---- commands

    private void Press(ButtonId id)
    {
        if (id != ButtonId.Color) ClosePalette();
        switch (id)
        {
            case ButtonId.Color: TogglePalette(); break;
            case ButtonId.Undo: Undo(); break;
            case ButtonId.Copy: Copy(); break;
            case ButtonId.Save: Save(); break;
            case ButtonId.Close: _host.Close(); break;
            case ButtonId.Record: Record(); break;
            case ButtonId.FullScreen: SelectMonitor(taskbar: true); break;
            case ButtonId.NoTaskbar: SelectMonitor(taskbar: false); break;
            case >= ButtonId.SystemSound: ChangeSetup(id); break;
            default: Toggle(id); break;
        }
    }

    private bool Toggle(ButtonId tool)
    {
        if (!_selection.HasSelection) return false;
        CommitText();
        InvalidateButton(_tool);
        _tool = _tool == tool ? ButtonId.None : tool;
        InvalidateButton(_tool);
        InvalidateButton(ButtonId.Color);
        UpdateLabel();
        _host.SetCursor(CursorAt(_mouse));
        return true;
    }

    private void Copy()
    {
        if (!_selection.HasSelection) return;
        CommitText();
        _host.Copy(_selection.Rect);
    }

    private void Save()
    {
        if (!_selection.HasSelection) return;
        CommitText();
        _host.Save(_selection.Rect);
    }

    private void Undo()
    {
        if (_text != null)
        {
            var area = _text.Bounds;
            _text = null;
            InvalidateInSelection(area);
        }
        else Repaint(_history.Undo());
    }

    private void Repaint(RectI area)
    {
        _host.Invalidate(area);
        InvalidateButton(ButtonId.Undo);
    }

    /// <summary>First press selects the monitor under the mouse, the second all monitors.</summary>
    private void SelectAll()
    {
        CommitText();
        var monitor = _host.MonitorAt(RectI.Spanning(_mouse, _mouse)).Bounds;
        ChangeSelection(() => _selection.Set(_selection.Rect == monitor ? _image.Bounds : monitor));
    }

    private void SelectWindow()
    {
        if (_window == default) return;
        ChangeSelection(() => _selection.Set(_window.Bounds));
        _host.SetCursor(CursorAt(_mouse));
    }

    private void SelectMonitor(bool taskbar)
    {
        var (all, work, _) = _host.MonitorAt(RectI.Spanning(_mouse, _mouse));
        ChangeSelection(() => _selection.Set(taskbar ? all : work));
        _host.SetCursor(CursorAt(_mouse));
    }

    private void MoveSelection(int dx, int dy, bool resize)
    {
        if (!_selection.HasSelection) return;
        ChangeSelection(() => { if (resize) _selection.Grow(dx, dy); else _selection.Nudge(dx, dy); });
    }

    private void PickFromPalette(PointI p)
    {
        int color = Array.FindIndex(_palette!.ColorCells, c => c.Contains(p)), width = Array.FindIndex(_palette.WidthCells, c => c.Contains(p));
        if (color >= 0)
        {
            ToolColor = PaletteLayout.Colors[color];
            InvalidateButton(ButtonId.Color);
            if (_text != null) EditText(t => t.Color = ToolColor);
            ClosePalette();
        }
        else if (width >= 0) SetWidth(PaletteLayout.Widths[width]);
    }

    private void SetWidth(int width)
    {
        width = Math.Clamp(width, MinWidth, MaxWidth);
        if (width == _style.Width) return;
        _style.Width = width;
        if (_text != null) EditText(t => t.Size = TextSize);
        if (_palette != null) _host.Invalidate(_palette.Panel);
        UpdateLabel();
    }

    private void TogglePalette()
    {
        if (_palette != null) { ClosePalette(); return; }
        SetTip(default);
        _palette = new PaletteLayout(_ui!.RectOf(ButtonId.Color), _ui.Tools, _monitor, _scale);
        _host.Invalidate(_palette.Panel);
    }

    private void ClosePalette()
    {
        if (_palette == null) return;
        _host.Invalidate(_palette.Panel);
        _palette = null;
    }

    // ---- selection and layout

    private HitZone ZoneAt(PointI p) => _selection.HitTest(p, (int)(6 * _scale), (int)((_tool == ButtonId.None ? 6 : 2) * _scale));

    /// <summary>Changes the selection and repaints only what differs, so dragging a huge selection stays smooth.</summary>
    private void ChangeSelection(Action change)
    {
        var before = _selection.Rect;
        bool hadUi = _ui != null || _recordBar != null;
        change();
        var after = _selection.Rect;
        if (before != after) InvalidateFrame(before);
        // Between the two calls, because the frame's handles follow the scale of the monitor it is on.
        if (_selection.HasSelection) (_monitor, _, _scale) = _host.MonitorAt(after);
        if (before != after)
        {
            InvalidateFrame(after);
            foreach (var r in before.Except(after)) _host.Invalidate(r);
            foreach (var r in after.Except(before)) _host.Invalidate(r);
        }
        if (before != after || hadUi == _selection.IsDragging) LayoutToolbars();
        UpdateStart();
        UpdateLabel();
    }

    /// <summary>While nothing is selected, shows the start bar and highlights what a click would select.</summary>
    private void UpdateStart()
    {
        UpdateStartBar();
        // While the button is down the target stays, even if a wobbly click ends just outside it.
        if (_selection.IsDragging && !_selection.HasSelection) return;
        var window = _selection.HasSelection || IsOnBar(_mouse) ? default : _windows.Find(w => w.Bounds.Contains(_mouse));
        if (window != _window)
        {
            _window = window;
            _regions = [window.Bounds];
            _zoom = 0;
            SetTarget(window.Bounds);
        }
        // The answer comes later; until then the current target stays.
        if (window != default) _host.FindRegions(window, _mouse);
    }

    /// <param name="window">Handle of the window that was asked for.</param>
    /// <param name="regions">Its regions at the mouse, from outside to inside.</param>
    public void RegionsFound(nint window, RectI[] regions)
    {
        if (window != _window.Handle || IsBusy) return;
        var all = new List<RectI> { _window.Bounds };
        // Many layers are only a few pixels smaller than the one around them. Those would make the wheel seem stuck.
        int step = (int)(8 * _scale);
        foreach (var r in regions)
            if (all[^1].Width - r.Width >= step || all[^1].Height - r.Height >= step) all.Add(r);
        _regions = [.. all];

        // A larger region that the user asked for is kept for as long as the mouse is inside it.
        if (_zoom < 0 && _regions.Contains(_target)) return;
        _zoom = Math.Max(0, _zoom);
        SetTarget(_regions[Math.Min(SuggestedRegion() + _zoom, _regions.Length - 1)]);
    }

    /// <summary>The smallest region that is more than a button or a line of text.</summary>
    private int SuggestedRegion() => Math.Max(0, Array.FindLastIndex(_regions, r => r.Width >= 160 * _scale && r.Height >= 100 * _scale));

    private void ZoomRegion(int steps)
    {
        int current = Array.IndexOf(_regions, _target);
        if (current < 0 || _target.IsEmpty) return;
        int next = Math.Clamp(current - steps, 0, _regions.Length - 1);
        _zoom = next - SuggestedRegion();
        SetTarget(_regions[next]);
    }

    private void SetTarget(RectI next)
    {
        if (next == _target) return;
        _host.Invalidate(_target);
        _target = next;
        _host.Invalidate(_target);
        if (!_target.IsEmpty) (_monitor, _, _scale) = _host.MonitorAt(_target);
        UpdateLabel();
    }

    private void UpdateStartBar()
    {
        bool wanted = !_selection.HasSelection;
        if (wanted ? _start?.Monitor.Contains(_mouse) == true : _start == null) return;
        if (_start != null) _host.Invalidate(_start.Panel);
        _start = null;
        if (!wanted) return;
        var (monitor, _, scale) = _host.MonitorAt(RectI.Spanning(_mouse, _mouse));
        _start = new StartBar(monitor, scale, record: _setup != null);
        _host.Invalidate(_start.Panel);
    }

    private void InvalidateFrame(RectI sel)
    {
        if (sel.IsEmpty) return;
        int d = OverlayPainter.HandleSize(_scale) / 2 + 2;
        var outer = sel.Inflate(d);
        _host.Invalidate(new RectI(outer.L, outer.T, outer.R, sel.T + d));
        _host.Invalidate(new RectI(outer.L, sel.B - d, outer.R, outer.B));
        _host.Invalidate(new RectI(outer.L, outer.T, sel.L + d, outer.B));
        _host.Invalidate(new RectI(sel.R - d, outer.T, outer.R, outer.B));
    }

    private void LayoutToolbars()
    {
        if (_ui != null) { _host.Invalidate(_ui.Tools); _host.Invalidate(_ui.Actions); }
        if (_recordBar != null) _host.Invalidate(_recordBar.Panel);
        ClosePalette();
        (_ui, _recordBar) = (null, null);
        SetHover(ButtonId.None);
        if (!_selection.HasSelection || _selection.IsDragging) return;
        if (_setup != null)
        {
            _recordBar = new RecordBar(_selection.Rect, _monitor, _scale);
            _host.Invalidate(_recordBar.Panel);
            return;
        }
        _ui = new ToolbarLayout(_selection.Rect, _monitor, _scale);
        _host.Invalidate(_ui.Tools);
        _host.Invalidate(_ui.Actions);
    }

    private void UpdateLabel()
    {
        var sel = _selection.HasSelection ? _selection.Rect : _target;
        (string, RectI) next = default;
        if (!sel.IsEmpty)
        {
            string text = $"{sel.Width} × {sel.Height}" + (_tool == ButtonId.None ? "" : "   " + Strings.LineWidth(_style.Width));
            var r = OverlayPainter.LabelRect(text, sel.L, 0, _scale);
            int gap = (int)(7 * _scale), y = sel.T - gap - r.Height;
            if (y < _monitor.T) y = sel.T + gap;
            next = (text, r.Offset(Math.Max(_monitor.L, Math.Min(0, _monitor.R - r.R)), y));
        }
        if (next == _label) return;
        _host.Invalidate(_label.Rect);
        _label = next;
        _host.Invalidate(_label.Rect);
    }

    private void SetHover(ButtonId id)
    {
        if (id == _hover) return;
        InvalidateButton(_hover);
        _hover = id;
        InvalidateButton(_hover);
        // The buttons of the start bar say themselves what they do.
        if (id == ButtonId.None || (_ui?.Actions ?? _recordBar?.Panel) is not { } bar || _palette != null) { SetTip(default); return; }

        string text = TipFor(id);
        var button = Buttons.RectOf(id);
        var r = OverlayPainter.LabelRect(text, 0, 0, _scale);
        int gap = (int)(8 * _scale), x, y;
        if (_ui?.Tools is { } tools && tools.Contains(button))
        {
            y = button.T + (button.Height - r.Height) / 2;
            x = tools.L - gap - r.Width;
            if (x < _monitor.L) x = tools.R + gap;
        }
        else
        {
            x = Math.Max(_monitor.L, Math.Min(button.L + (button.Width - r.Width) / 2, _monitor.R - r.Width));
            y = bar.B + gap;
            if (y + r.Height > _monitor.B) y = bar.T - gap - r.Height;
        }
        SetTip((text, r.Offset(x, y)));
    }

    private void SetTip((string, RectI) tip)
    {
        _host.Invalidate(_tip.Rect);
        _tip = tip;
        _host.Invalidate(_tip.Rect);
    }

    private static string TipFor(ButtonId id) => id switch
    {
        ButtonId.Pen => Strings.Pen,
        ButtonId.Line => Strings.Line,
        ButtonId.Arrow => Strings.Arrow,
        ButtonId.Box => Strings.Box,
        ButtonId.Marker => Strings.Marker,
        ButtonId.Text => Strings.TextTool,
        ButtonId.Pixelate => Strings.Pixelate,
        ButtonId.Color => Strings.ColorAndWidth,
        ButtonId.Undo => Strings.Undo,
        ButtonId.Copy => Strings.Copy,
        ButtonId.Save => Strings.Save,
        ButtonId.Close => Strings.Close,
        ButtonId.Record => Strings.RecordTip,
        ButtonId.SystemSound => Strings.SystemSoundTip,
        ButtonId.Microphone => Strings.MicrophoneTip,
        ButtonId.Pointer => Strings.PointerTip,
        ButtonId.ClickSound => Strings.ClickSoundTip,
        ButtonId.Countdown => Strings.CountdownTip,
        ButtonId.FrameRate => Strings.FrameRateTip,
        _ => "",
    };

    private CursorKind CursorAt(PointI p)
    {
        if (_drawing != null) return CursorKind.Cross;
        if (!IsBusy)
        {
            if (_palette?.Panel.Contains(p) == true) return CursorKind.Hand;
            if (ButtonAt(p) != ButtonId.None) return CursorKind.Hand;
            if (IsOnBar(p)) return CursorKind.Arrow;
        }
        return ZoneAt(p) switch
        {
            HitZone.None => _tool == ButtonId.None ? CursorKind.Cross : CursorKind.Arrow,
            HitZone.Inside => _tool switch { ButtonId.None => CursorKind.Move, ButtonId.Text => CursorKind.Text, _ => CursorKind.Cross },
            HitZone.Left or HitZone.Right => CursorKind.SizeWE,
            HitZone.Top or HitZone.Bottom => CursorKind.SizeNS,
            HitZone.Left | HitZone.Top or HitZone.Right | HitZone.Bottom => CursorKind.SizeNWSE,
            _ => CursorKind.SizeNESW,
        };
    }

    // The start bar, the toolbars and the record bar are never shown together.
    private UiButton[] Buttons => _start?.Buttons ?? _ui?.Buttons ?? _recordBar?.Buttons ?? [];
    private ButtonId ButtonAt(PointI p) => Buttons.HitTest(p);
    private bool IsOnBar(PointI p) => _start?.Panel.Contains(p) == true || _ui?.Covers(p) == true || _recordBar?.Panel.Contains(p) == true;
    private void InvalidateButton(ButtonId id) => _host.Invalidate(Buttons.RectOf(id));
    private void InvalidateInSelection(RectI area) => _host.Invalidate(area.Intersect(_selection.Rect));

    // ---- painting

    /// <summary>Paints everything visible inside the surface's area.</summary>
    public void Paint(Surface s)
    {
        Win32.GdiFlush();
        s.CopyDimmedFrom(_image);
        if (!_target.IsEmpty)
        {
            s.Clip(_target).CopyFrom(_image);
            OverlayPainter.Target(s, _target, _scale);
            OverlayPainter.Label(s, _label.Text, _label.Rect, _scale);
        }
        if (_start != null) OverlayPainter.Start(s, _start, _hover);
        if (!_selection.HasSelection) return;

        var inside = s.Clip(_selection.Rect);
        if (!inside.Area.IsEmpty)
        {
            inside.CopyFrom(_image);
            _drawing?.Draw(inside);
            _text?.Draw(inside);
        }
        OverlayPainter.Frame(s, _selection.Rect, _image.Bounds, _scale);
        if (_label.Text != null) OverlayPainter.Label(s, _label.Text, _label.Rect, _scale);
        if (_ui != null) OverlayPainter.Toolbars(s, _ui, _tool, _hover, ToolColor, _history.CanUndo, _scale);
        if (_recordBar != null && _setup is { } setup) OverlayPainter.RecordBar(s, _recordBar, setup, _hover);
        if (_palette != null) OverlayPainter.Palette(s, _palette, ToolColor, _style.Width, _mouse, _scale);
        if (_tip.Text != null) OverlayPainter.Label(s, _tip.Text, _tip.Rect, _scale);
    }

    public void Dispose() => _image.Dispose();
}
