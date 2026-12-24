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
    /// <summary>Puts text on the clipboard; false when another program holds it.</summary>
    bool CopyText(string text);
    void Copy(RectI area);
    void Save(RectI area);
    /// <summary>Closes the overlay and leaves the area where it is, in a small window that stays in front.</summary>
    void Pin(RectI area);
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
    private readonly RectI _last;
    private readonly bool _magnify;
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
    /// <summary>The enlarged pixels, if they are shown, and the pixel in the middle.</summary>
    private (RectI Rect, PointI At, float Scale, bool Hint, bool Copied) _magnifier;
    private PointI? _copiedAt;
    private PointI _mouse;
    private RectI _monitor, _target;
    private AppWindow _window;
    // The window under the mouse and the regions in it that contain the mouse, from large to small.
    private RectI[] _regions = [];
    // How far the user turned the wheel away from the region that was suggested; below zero is larger.
    private int _zoom;
    private float _scale = 1;
    private readonly Stamp _stamp;

    /// <param name="image">The captured screen; the controller disposes it.</param>
    /// <param name="style">Colour and width, written back when the user changes them.</param>
    /// <param name="host">The window showing the overlay.</param>
    /// <param name="windows">App windows from front to back, which a click selects.</param>
    /// <param name="setup">Set to choose an area to record: no drawing tools, but what goes into the video.</param>
    /// <param name="last">The area of the capture before, to choose it again; empty if there is none.</param>
    /// <param name="magnify">Whether the pixels at the mouse are shown enlarged while choosing.</param>
    /// <param name="stamp">The date and time that the picture will have, shown at the selection already.</param>
    public OverlayController(Bitmap32 image, DrawingStyle style, IOverlayHost host, List<AppWindow>? windows = null, RecordingSetup? setup = null,
        RectI last = default, bool magnify = false, Stamp? stamp = null)
    {
        _stamp = stamp ?? new Stamp(StampPlace.None);
        _setup = setup;
        _last = last.Intersect(image.Bounds);
        _magnify = magnify;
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
    public ToolbarLayout? Toolbar => _ui;
    public RecordBar? RecordBar => _recordBar;
    /// <summary>What is said about the button under the mouse, and where.</summary>
    public (string? Text, RectI Rect) Tip => _tip;
    public PaletteLayout? Palette => _palette;
    /// <summary>Where the enlarged pixels are shown; empty when they are not.</summary>
    public RectI MagnifierPanel => _magnifier.Rect;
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
        Press(p);
        UpdateMagnifier();
    }

    private void Press(PointI p)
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
        else if (_drawing is StepShape step)
        {
            var before = step.Bounds;
            step.Center = p;
            InvalidateInSelection(before.Union(step.Bounds));
        }
        else
        {
            UpdateStart();
            SetHover(ButtonAt(p));
            if (_palette != null) _host.Invalidate(_palette.Panel);
        }
        UpdateMagnifier();
        _host.SetCursor(CursorAt(p));
    }

    public void MouseUp(PointI p, bool shift = false)
    {
        if (_pressed != ButtonId.None)
        {
            // Buttons act on release, so the click never lands in the window behind a closed overlay.
            var id = _pressed;
            _pressed = ButtonId.None;
            if (ButtonAt(p) == id) Run(id);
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
            // A click without a drag leaves a dot with the pen and a number, but nothing useful with the other tools.
            if (shape is StrokeShape or StepShape || shape is DragShape d && (Math.Abs(d.End.X - d.Start.X) > 2 || Math.Abs(d.End.Y - d.Start.Y) > 2))
                _host.Invalidate(_history.Apply(shape));
            else InvalidateInSelection(shape.Bounds);
            InvalidateHistory();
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
            ButtonId.Ellipse => new EllipseShape(p, color, width),
            ButtonId.Step => new StepShape(p, _history.LastStep + 1, color, (_style.Width * 1.5f + 9) * _scale),
            _ => new PixelateShape(p, _image, (int)((_style.Width * 2 + 6) * _scale)),
        };
        InvalidateInSelection(_drawing.Bounds);
    }

    // ---- keyboard

    /// <summary>
    /// Whether a key that is held down acts again and again. Not those that choose something: their next press has
    /// another meaning, such as Esc, which ends a text and then closes the overlay. Letters of a text come as characters.
    /// </summary>
    public static bool Repeats(int vk, bool ctrl) => vk is (< 'A' or > 'Z') and not Win32.VK_ESCAPE || (ctrl && vk is 'Z' or 'Y' or 'V');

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
            case 'C' when !_selection.HasSelection: CopyColor(); return true;
            case 'R' when !_selection.HasSelection: SelectLast(); return true;
            case 'R': return Toggle(ButtonId.Box);
            case 'E': return Toggle(ButtonId.Ellipse);
            case 'N': return Toggle(ButtonId.Step);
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
            case 'R' when !ctrl && !_selection.HasSelection: SelectLast(); return true;
            // Only while the bar shows what the key does.
            case var _ when !ctrl && _recordBar != null && RecordBar.ChoiceFor(vk) is not ButtonId.None and var choice: ChangeSetup(choice); return true;
            default: return false;
        }
    }

    private void ChangeSetup(ButtonId choice)
    {
        if (_setup is not { } setup) return;
        _setup = RecordBar.Change(choice, setup);
        // All of it: some choices mean nothing in a GIF.
        if (_recordBar != null) _host.Invalidate(_recordBar.Panel);
        UpdateTip();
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
            case 'P': Pin(); return true;
            case 'A': SelectAll(); return true;
            case 'Z' when shift: Redo(); return true;
            case 'Z': Undo(); return true;
            case 'Y': Redo(); return true;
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
        InvalidateHistory();
    }

    // ---- commands

    private void Run(ButtonId id)
    {
        if (id != ButtonId.Color) ClosePalette();
        switch (id)
        {
            case ButtonId.Color: TogglePalette(); break;
            case ButtonId.Undo: Undo(); break;
            case ButtonId.Redo: Redo(); break;
            case ButtonId.Copy: Copy(); break;
            case ButtonId.Save: Save(); break;
            case ButtonId.Pin: Pin(); break;
            case ButtonId.Close: _host.Close(); break;
            case ButtonId.Record: Record(); break;
            case ButtonId.FullScreen: SelectMonitor(taskbar: true); break;
            case ButtonId.NoTaskbar: SelectMonitor(taskbar: false); break;
            case ButtonId.LastArea: SelectLast(); break;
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

    private void Pin()
    {
        if (!_selection.HasSelection) return;
        CommitText();
        _host.Pin(_selection.Rect);
    }

    /// <summary>The colour under the mouse as text; the magnifier says that it was copied.</summary>
    private void CopyColor()
    {
        if (_magnifier.Rect.IsEmpty || !_host.CopyText(Magnifier.ColorAt(_image, _mouse))) return;
        _copiedAt = _mouse;
        UpdateMagnifier();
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

    private void Redo() => Repaint(_history.Redo());

    private void Repaint(RectI area)
    {
        _host.Invalidate(area);
        InvalidateHistory();
    }

    private void InvalidateHistory()
    {
        InvalidateButton(ButtonId.Undo);
        InvalidateButton(ButtonId.Redo);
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

    private void SelectLast()
    {
        if (_last.IsEmpty) return;
        ChangeSelection(() => _selection.Set(_last));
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
        _palette = new PaletteLayout(_ui!.RectOf(ButtonId.Color), _ui.Panel, _monitor, _scale);
        InvalidatePanel(_palette.Panel, _scale);
    }

    private void ClosePalette()
    {
        if (_palette == null) return;
        InvalidatePanel(_palette.Panel, _scale);
        _palette = null;
    }

    // ---- selection and layout

    private HitZone ZoneAt(PointI p) => _selection.HitTest(p, (int)(8 * _scale), (int)((_tool == ButtonId.None ? 6 : 2) * _scale));

    /// <summary>Changes the selection and repaints only what differs, so dragging a huge selection stays smooth.</summary>
    private void ChangeSelection(Action change)
    {
        var before = _selection.Rect;
        bool hadUi = _ui != null || _recordBar != null;
        change();
        var after = _selection.Rect;
        if (before != after) InvalidateFrame(before);
        if (before != after || _selection.IsDragging) RemoveToolbars();
        // After what goes and before what comes, because all of it follows the scale of the monitor it is on.
        if (_selection.HasSelection) (_monitor, _, _scale) = _host.MonitorAt(after);
        if (before != after)
        {
            InvalidateFrame(after);
            foreach (var r in before.Except(after)) _host.Invalidate(r);
            foreach (var r in after.Except(before)) _host.Invalidate(r);
        }
        var stamped = _stamp.Rect;
        _stamp.Fit(after, _scale);
        if (stamped != _stamp.Rect)
        {
            InvalidateInSelection(stamped);
            _host.Invalidate(_stamp.Rect);
        }
        if (before != after || hadUi == _selection.IsDragging) LayoutToolbars();
        UpdateStart();
        UpdateLabel();
        UpdateMagnifier();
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
        if (_start != null) InvalidatePanel(_start.Panel, _start.Scale);
        _start = null;
        if (!wanted) return;
        var (monitor, _, scale) = _host.MonitorAt(RectI.Spanning(_mouse, _mouse));
        _start = new StartBar(monitor, scale, record: _setup != null, last: !_last.IsEmpty);
        InvalidatePanel(_start.Panel, scale);
    }

    /// <summary>
    /// Shows the enlarged pixels where the user has to aim: before there is a selection, and while its edges are being
    /// dragged. Moving the whole selection needs no aim.
    /// </summary>
    private void UpdateMagnifier()
    {
        if (_copiedAt != _mouse) _copiedAt = null;
        (RectI, PointI, float, bool, bool) next = default;
        if (_magnify && _image.Bounds.Contains(_mouse))
        {
            bool hint = _setup == null;
            if (_selection.HasSelection) { if (_selection.IsShaping) next = (Magnifier.Place(_mouse, _monitor, _scale, hint: false), _mouse, _scale, false, false); }
            else if (_start != null && !IsOnBar(_mouse)) next = (Magnifier.Place(_mouse, _start.Monitor, _start.Scale, hint), _mouse, _start.Scale, hint, _copiedAt != null);
        }
        if (next == _magnifier) return;
        InvalidatePanel(_magnifier.Rect, _magnifier.Scale);
        _magnifier = next;
        InvalidatePanel(_magnifier.Rect, _magnifier.Scale);
    }

    private void InvalidateFrame(RectI sel)
    {
        if (sel.IsEmpty) return;
        int d = OverlayPainter.FrameReach(_scale);
        var outer = sel.Inflate(d);
        _host.Invalidate(new RectI(outer.L, outer.T, outer.R, sel.T + d));
        _host.Invalidate(new RectI(outer.L, sel.B - d, outer.R, outer.B));
        _host.Invalidate(new RectI(outer.L, outer.T, sel.L + d, outer.B));
        _host.Invalidate(new RectI(sel.R - d, outer.T, outer.R, outer.B));
    }

    private void RemoveToolbars()
    {
        if (_ui != null) InvalidatePanel(_ui.Panel, _ui.Scale);
        if (_recordBar != null) InvalidatePanel(_recordBar.Panel, _recordBar.Scale);
        ClosePalette();
        SetHover(ButtonId.None);
        (_ui, _recordBar) = (null, null);
    }

    private void LayoutToolbars()
    {
        RemoveToolbars();
        if (!_selection.HasSelection || _selection.IsDragging) return;
        if (_setup != null)
        {
            // Not over the taskbar, where the bar shown while recording cannot be: the buttons are to stay in place.
            _recordBar = new RecordBar(_selection.Rect, _host.MonitorAt(_selection.Rect).Work, _scale);
            InvalidatePanel(_recordBar.Panel, _scale);
            return;
        }
        _ui = new ToolbarLayout(_selection.Rect, _monitor, _scale);
        InvalidatePanel(_ui.Panel, _scale);
    }

    private void UpdateLabel()
    {
        var sel = _selection.HasSelection ? _selection.Rect : _target;
        (string, RectI) next = default;
        if (!sel.IsEmpty)
        {
            string text = $"{sel.Width} × {sel.Height}" + (_tool == ButtonId.None ? "" : "   " + Strings.LineWidth(_style.Width));
            var r = OverlayPainter.LabelRect(text, sel.L, 0, _scale);
            int gap = (int)(8 * _scale);
            var above = r.Offset(Math.Max(_monitor.L - r.L, Math.Min(0, _monitor.R - r.R)), sel.T - gap - r.Height);
            // Inside at the top when there is no room above, or the toolbar is there.
            next = (text, above.T < _monitor.T || BarPanel?.Intersects(above) == true ? above.Offset(gap, 2 * gap + r.Height) : above);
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
        UpdateTip();
    }

    /// <summary>Says what the button under the mouse does. The buttons of the start bar do so themselves.</summary>
    private void UpdateTip()
    {
        if (_hover == ButtonId.None || BarPanel is not { } bar || _palette != null) { SetTip(default); return; }

        string text = TipFor(_hover);
        SetTip((text, OverlayPainter.TipRect(text, Buttons.RectOf(_hover), bar, _monitor, _scale)));
    }

    private void SetTip((string, RectI) tip)
    {
        _host.Invalidate(_tip.Rect);
        _tip = tip;
        _host.Invalidate(_tip.Rect);
    }

    private string TipFor(ButtonId id) => id switch
    {
        ButtonId.Pen => Strings.Pen,
        ButtonId.Line => Strings.Line,
        ButtonId.Arrow => Strings.Arrow,
        ButtonId.Box => Strings.Box,
        ButtonId.Ellipse => Strings.Ellipse,
        ButtonId.Marker => Strings.Marker,
        ButtonId.Text => Strings.TextTool,
        ButtonId.Step => Strings.Step,
        ButtonId.Pixelate => Strings.Pixelate,
        ButtonId.Color => Strings.ColorAndWidth,
        ButtonId.Undo => Strings.Undo,
        ButtonId.Redo => Strings.Redo,
        ButtonId.Pin => Strings.Pin,
        ButtonId.Copy => Strings.Copy,
        ButtonId.Save => Strings.Save,
        ButtonId.Close => Strings.Close,
        ButtonId.Record => Strings.RecordTip,
        _ => _setup is { } setup ? RecordBar.TipOf(id, setup) : "",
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

    // The start bar, the toolbar and the record bar are never shown together.
    private UiButton[] Buttons => _start?.Buttons ?? _ui?.Buttons ?? _recordBar?.Buttons ?? [];
    private ButtonId ButtonAt(PointI p) => Buttons.HitTest(p);
    private bool IsOnBar(PointI p) => _start?.Panel.Contains(p) == true || BarPanel?.Contains(p) == true;
    private RectI? BarPanel => _ui?.Panel ?? _recordBar?.Panel;
    /// <summary>Repaints a panel with its shadow.</summary>
    private void InvalidatePanel(RectI panel, float scale)
    {
        if (!panel.IsEmpty) _host.Invalidate(panel.Inflate(Bar.Reach(scale)));
    }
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
        if (_selection.HasSelection) PaintSelection(s);
        if (!_magnifier.Rect.IsEmpty)
            Magnifier.Paint(s, _magnifier.Rect, _image, _magnifier.At, _magnifier.Scale, !_magnifier.Hint ? null : _magnifier.Copied ? Strings.ColorCopied : Strings.CopyColorHint);
    }

    private void PaintSelection(Surface s)
    {
        var inside = s.Clip(_selection.Rect);
        if (!inside.Area.IsEmpty)
        {
            inside.CopyFrom(_image);
            _drawing?.Draw(inside);
            _text?.Draw(inside);
            _stamp.Draw(inside);
        }
        OverlayPainter.Frame(s, _selection.Rect, _image.Bounds, _scale);
        if (_label.Text != null) OverlayPainter.Label(s, _label.Text, _label.Rect, _scale);
        if (_ui != null) OverlayPainter.Toolbar(s, _ui, _tool, _hover, ToolColor, _history.CanUndo, _history.CanRedo);
        if (_recordBar != null && _setup is { } setup) OverlayPainter.RecordBar(s, _recordBar, setup, _hover);
        if (_palette != null) OverlayPainter.Palette(s, _palette, ToolColor, _style.Width, _mouse, _scale);
        if (_tip.Text != null) OverlayPainter.Label(s, _tip.Text, _tip.Rect, _scale);
    }

    public void Dispose() => _image.Dispose();
}
