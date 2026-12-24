using SnapLite.Imaging;

namespace SnapLite.Overlay;

/// <summary>The text being typed on the image: content, caret and how both are drawn.</summary>
internal sealed class TextEditor(PointI position, uint color, int size)
{
    public PointI Position { get; } = position;
    public string Text { get; private set; } = "";
    public int Caret { get; private set; }
    public uint Color { get; set; } = color;
    public int Size { get; set; } = size;
    public bool CaretVisible { get; set; } = true;

    public RectI Bounds
    {
        get
        {
            var (w, h) = TextPainter.Measure(Text, Size, typed: true);
            return RectI.FromSize(Position.X, Position.Y, Math.Max(w, Size) + 2, h).Inflate(Size / 4 + 4);
        }
    }

    public PointI CaretPosition
    {
        get
        {
            int lineStart = Caret == 0 ? 0 : Text.LastIndexOf('\n', Caret - 1) + 1;
            int line = Text.AsSpan(0, lineStart).Count('\n');
            return new PointI(Position.X + TextPainter.MeasureWidth(Text.AsSpan(lineStart, Caret - lineStart), Size, typed: true),
                Position.Y + line * TextPainter.LineHeight(Size, typed: true));
        }
    }

    public void Insert(string s)
    {
        s = s.ReplaceLineEndings("\n").Replace("\t", "    "); // all that begin a new line when the text is drawn
        Text = Text.Insert(Caret, s);
        Caret += s.Length;
    }

    public void Backspace()
    {
        int from = Previous();
        Text = Text.Remove(from, Caret - from);
        Caret = from;
    }

    public void Delete() => Text = Text.Remove(Caret, Next() - Caret);
    public void Left() => Caret = Previous();
    public void Right() => Caret = Next();
    public void Home() => Caret = Caret == 0 ? 0 : Text.LastIndexOf('\n', Caret - 1) + 1;
    public void End() => Caret = Text.IndexOf('\n', Caret) is var i && i < 0 ? Text.Length : i;

    // A surrogate pair (emoji) is one character to the user.
    private int Previous() => Caret >= 2 && char.IsSurrogatePair(Text, Caret - 2) ? Caret - 2 : Math.Max(0, Caret - 1);
    private int Next() => Caret + 1 < Text.Length && char.IsSurrogatePair(Text, Caret) ? Caret + 2 : Math.Min(Text.Length, Caret + 1);

    public Shape ToShape() => new TextShape(Position, Text, Color, Size);

    public void Draw(Surface s)
    {
        ToShape().Draw(s);
        if (!CaretVisible) return;
        var c = CaretPosition;
        int height = TextPainter.LineHeight(Size, typed: true), w = Math.Max(1, Size / 14);
        s.Fill(RectI.FromSize(c.X - 1, c.Y, w + 2, height), 0x000000);
        s.Fill(RectI.FromSize(c.X, c.Y + 1, w, height - 2), 0xFFFFFF);
    }
}
