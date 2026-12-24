namespace SnapLite.Imaging;

internal enum Glyph
{
    // drawing
    Pen, Line, Arrow, Box, Ellipse, Marker, Text, Step, Pixelate, Color, Undo, Redo,
    // what to do with a picture or a video
    Copy, Save, Pin, Close, Trash,
    // what to capture
    Region, Screen, ScreenNoTaskbar, LastArea, Timer,
    // recording
    SystemSound, Microphone, Pointer, ClickMark, ClickSound, Countdown, FrameRate, Film, Gif, Record, Stop, Pause, Play, Grip,
    // windows and menus
    Image, Video, Keyboard, Sliders, Folder, Info, Exit,
}

/// <summary>
/// All icons, as thin rounded lines on a 20×20 grid. Drawn rather than loaded: they stay sharp at every scale, take
/// any colour, and there is no file to ship.
/// </summary>
internal static class Icons
{
    /// <param name="area">The icon is centred in it.</param>
    /// <param name="scale">Size of one unit of the grid in pixels.</param>
    /// <param name="fill">The colour that <see cref="Glyph.Color"/> shows, and that of the dot in <see cref="Glyph.Record"/>.</param>
    public static void Draw(in Graphics2D g, Glyph glyph, RectI area, uint ink, float scale, uint fill = 0)
    {
        float k = scale, ox = area.L + (area.Width - 20 * k) / 2, oy = area.T + (area.Height - 20 * k) / 2, w = 1.5f * k;
        PointF P(float x, float y) => new(ox + x * k, oy + y * k);
        float X(float x) => ox + x * k;
        float Y(float y) => oy + y * k;

        switch (glyph)
        {
            case Glyph.Pen:
                g.Polygon(ink, w, P(3.5f, 16.5f), P(4.4f, 12.6f), P(13.1f, 3.9f), P(16.1f, 6.9f), P(7.4f, 15.6f));
                g.Lines(ink, w, P(11, 6), P(14, 9));
                break;
            case Glyph.Line:
                g.Lines(ink, w * 1.15f, P(4, 16), P(16, 4));
                break;
            case Glyph.Arrow:
                g.Lines(ink, w * 1.1f, P(4, 16), P(15.5f, 4.5f));
                g.Lines(ink, w * 1.1f, P(8.5f, 4.5f), P(15.5f, 4.5f), P(15.5f, 11.5f));
                break;
            case Glyph.Box:
                g.RoundFrame(ink, w, X(3), Y(4.5f), 14 * k, 11 * k, 2 * k);
                break;
            case Glyph.Ellipse:
                g.Ellipse(ink, w, X(2.8f), Y(4.2f), 14.4f * k, 11.6f * k);
                break;
            case Glyph.Marker:
                g.Polygon(ink, w, P(7, 9.5f), P(12.5f, 3.2f), P(16.6f, 6.8f), P(11, 13));
                g.FillPolygon(ink, P(7, 9.5f), P(11, 13), P(8.6f, 14.2f), P(5.2f, 14.2f));
                g.Lines(0xFFFFD60A, 2.2f * k, P(4, 17.3f), P(16, 17.3f));
                break;
            case Glyph.Text:
                g.Lines(ink, w, P(4.5f, 6.5f), P(4.5f, 4), P(15.5f, 4), P(15.5f, 6.5f));
                g.Lines(ink, w, P(10, 4), P(10, 16));
                g.Lines(ink, w, P(7.8f, 16), P(12.2f, 16));
                break;
            case Glyph.Step:
                g.Ellipse(ink, w, X(3), Y(3), 14 * k, 14 * k);
                g.Lines(ink, w, P(8.5f, 7.9f), P(10.4f, 6.5f), P(10.4f, 13.5f));
                break;
            case Glyph.Pixelate:
                for (int y = 0; y < 4; y++)
                    for (int x = 0; x < 4; x++)
                    {
                        uint alpha = (x + y) % 2 == 0 ? 0xFFu : x * y % 3 == 0 ? 0x40u : 0x80u;
                        PointF a = P(4 + x * 3, 4 + y * 3), b = P(7 + x * 3, 7 + y * 3);
                        g.FillPolygon(alpha << 24 | ink & 0xFFFFFF, a, new PointF(b.X, a.Y), b, new PointF(a.X, b.Y));
                    }
                break;
            case Glyph.Color:
                g.FillEllipse(fill, X(4), Y(4), 12 * k, 12 * k);
                g.Ellipse(0xFFFFFFFF, w, X(2.8f), Y(2.8f), 14.4f * k, 14.4f * k);
                break;
            case Glyph.Undo:
                g.Lines(ink, w, P(4, 7.5f), P(12, 7.5f));
                g.Arc(ink, w, X(8), Y(7.5f), 8 * k, 8 * k, -90, 180);
                g.Lines(ink, w, P(12, 15.5f), P(7.5f, 15.5f));
                g.Lines(ink, w, P(7.3f, 4.2f), P(4, 7.5f), P(7.3f, 10.8f));
                break;
            case Glyph.Redo:
                g.Lines(ink, w, P(16, 7.5f), P(8, 7.5f));
                g.Arc(ink, w, X(4), Y(7.5f), 8 * k, 8 * k, 90, 180);
                g.Lines(ink, w, P(8, 15.5f), P(12.5f, 15.5f));
                g.Lines(ink, w, P(12.7f, 4.2f), P(16, 7.5f), P(12.7f, 10.8f));
                break;

            case Glyph.Copy:
                g.RoundFrame(ink, w, X(7), Y(7), 10 * k, 10 * k, 2 * k);
                g.Lines(ink, w, P(4.6f, 13), P(4, 13), P(3, 12), P(3, 4), P(4, 3), P(12, 3), P(13, 4), P(13, 4.6f));
                break;
            case Glyph.Save:
                g.Lines(ink, w, P(10, 3), P(10, 12.2f));
                g.Lines(ink, w, P(6.2f, 8.6f), P(10, 12.4f), P(13.8f, 8.6f));
                g.Lines(ink, w, P(3.5f, 13.5f), P(3.5f, 16.7f), P(16.5f, 16.7f), P(16.5f, 13.5f));
                break;
            case Glyph.Pin:
                g.Lines(ink, w, P(6.6f, 3.2f), P(13.4f, 3.2f));
                g.Lines(ink, w, P(8, 3.2f), P(8, 8.2f), P(5.4f, 11.6f), P(14.6f, 11.6f), P(12, 8.2f), P(12, 3.2f));
                g.Lines(ink, w, P(10, 11.6f), P(10, 17));
                break;
            case Glyph.Close:
                g.Lines(ink, w * 1.1f, P(5, 5), P(15, 15));
                g.Lines(ink, w * 1.1f, P(15, 5), P(5, 15));
                break;
            case Glyph.Trash:
                g.Lines(ink, w, P(3.8f, 5.6f), P(16.2f, 5.6f));
                g.Lines(ink, w, P(7.8f, 5.4f), P(8.2f, 3.2f), P(11.8f, 3.2f), P(12.2f, 5.4f));
                g.Lines(ink, w, P(5.3f, 5.6f), P(6.2f, 16.8f), P(13.8f, 16.8f), P(14.7f, 5.6f));
                g.Lines(ink, w * 0.8f, P(8.5f, 8.6f), P(8.7f, 13.8f));
                g.Lines(ink, w * 0.8f, P(11.5f, 8.6f), P(11.3f, 13.8f));
                break;

            case Glyph.Region:
                foreach (var (x, y, dx, dy) in (ReadOnlySpan<(float, float, float, float)>)[(3.5f, 3.5f, 1, 1), (16.5f, 3.5f, -1, 1), (3.5f, 16.5f, 1, -1), (16.5f, 16.5f, -1, -1)])
                    g.Lines(ink, w, P(x + 4 * dx, y), P(x, y), P(x, y + 4 * dy));
                g.Lines(ink, w, P(10, 7.4f), P(10, 12.6f));
                g.Lines(ink, w, P(7.4f, 10), P(12.6f, 10));
                break;
            case Glyph.Screen or Glyph.ScreenNoTaskbar:
                g.RoundFrame(ink, w, X(2.8f), Y(3.6f), 14.4f * k, 10.4f * k, 1.8f * k);
                g.Lines(ink, w, P(7, 17), P(13, 17));
                g.Lines(ink, w, P(10, 14), P(10, 17));
                if (glyph == Glyph.ScreenNoTaskbar) g.Lines(ink, w * 0.9f, P(5.6f, 11.2f), P(14.4f, 11.2f));
                break;
            case Glyph.LastArea:
                g.Arc(ink, w, X(3.6f), Y(3.6f), 12.8f * k, 12.8f * k, -160, 300);
                g.Lines(ink, w, P(3.4f, 3.8f), P(3.8f, 7.8f), P(7.8f, 7.4f));
                g.Lines(ink, w, P(10, 6.8f), P(10, 10.4f), P(12.6f, 11.8f));
                break;
            case Glyph.Timer:
                g.Ellipse(ink, w, X(3.6f), Y(4.6f), 12.8f * k, 12.8f * k);
                g.Lines(ink, w, P(10, 7.8f), P(10, 11), P(12.4f, 12.6f));
                g.Lines(ink, w, P(8, 1.9f), P(12, 1.9f));
                break;

            case Glyph.SystemSound:
                g.FillPolygon(ink, P(1.8f, 7), P(5.2f, 7), P(10, 2.8f), P(10, 17.2f), P(5.2f, 13), P(1.8f, 13));
                g.Arc(ink, w, X(8.6f), Y(6.4f), 6 * k, 7.2f * k, -60, 120);
                g.Arc(ink, w, X(6.2f), Y(3), 12 * k, 14 * k, -55, 110);
                break;
            case Glyph.Microphone:
                g.Lines(ink, 6 * k, P(10, 4.8f), P(10, 9.2f));
                g.Arc(ink, w, X(4.2f), Y(3.2f), 11.6f * k, 11.6f * k, 10, 160);
                g.Lines(ink, w, P(10, 14.8f), P(10, 17.8f));
                g.Lines(ink, w, P(6.6f, 17.8f), P(13.4f, 17.8f));
                break;
            case Glyph.Pointer:
                g.FillPolygon(ink, P(5, 2.5f), P(5, 15.6f), P(8.3f, 12.6f), P(10.6f, 17.6f), P(13, 16.5f), P(10.7f, 11.7f), P(15, 11.4f));
                break;
            case Glyph.ClickMark: // a ring around the tip of the pointer, open where the pointer is
                g.Arc(ink, w, X(2.4f), Y(1.8f), 13.2f * k, 13.2f * k, 108, 282);
                g.FillPolygon(ink, P(9, 8.4f), P(9, 17.6f), P(11.3f, 15.5f), P(12.9f, 19), P(14.6f, 18.2f), P(13, 14.8f), P(16, 14.6f));
                break;
            case Glyph.ClickSound: // the pointer, and the sound that goes out from its tip
                g.FillPolygon(ink, P(3, 6), P(3, 17), P(5.8f, 14.5f), P(7.7f, 18.7f), P(9.7f, 17.8f), P(7.8f, 13.7f), P(11.4f, 13.4f));
                g.Arc(ink, w, X(-4.4f), Y(-0.4f), 14.8f * k, 14.8f * k, -50, 78);
                g.Arc(ink, w, X(-8.6f), Y(-4.6f), 23.2f * k, 23.2f * k, -38, 66);
                break;
            case Glyph.Countdown: // the timer with room for the seconds
                g.Ellipse(ink, w, X(2.8f), Y(3.8f), 14.4f * k, 14.4f * k);
                g.Lines(ink, w, P(8, 1.4f), P(12, 1.4f));
                break;
            case Glyph.FrameRate: // a gauge with room for the number
                g.Arc(ink, w, X(2.8f), Y(3.4f), 14.4f * k, 14.4f * k, 130, 280);
                g.Lines(ink, w, P(10, 3.4f), P(10, 5.4f));
                break;
            case Glyph.Film:
                g.RoundFrame(ink, w, X(1.8f), Y(3.4f), 16.4f * k, 13.2f * k, 2.2f * k);
                foreach (float x in (ReadOnlySpan<float>)[1.8f, 14.2f])
                {
                    float inner = x < 10 ? x + 4 : x;
                    g.Lines(ink, w * 0.9f, P(inner, 3.6f), P(inner, 16.4f));
                    g.Lines(ink, w * 0.9f, P(x + 0.2f, 7.8f), P(x + 3.8f, 7.8f));
                    g.Lines(ink, w * 0.9f, P(x + 0.2f, 12.2f), P(x + 3.8f, 12.2f));
                }
                break;
            case Glyph.Gif: // a frame with room for the word
                g.RoundFrame(ink, w, X(1.8f), Y(3.4f), 16.4f * k, 13.2f * k, 2.2f * k);
                break;
            case Glyph.Record:
                g.Ellipse(ink, w, X(3), Y(3), 14 * k, 14 * k);
                g.FillEllipse(fill == 0 ? 0xFFFF453A : fill, X(6.4f), Y(6.4f), 7.2f * k, 7.2f * k);
                break;
            case Glyph.Stop:
                g.FillPolygon(ink, P(5.5f, 5.5f), P(14.5f, 5.5f), P(14.5f, 14.5f), P(5.5f, 14.5f));
                g.Polygon(ink, w, P(5.5f, 5.5f), P(14.5f, 5.5f), P(14.5f, 14.5f), P(5.5f, 14.5f));
                break;
            case Glyph.Pause:
                g.Lines(ink, 2.4f * k, P(7, 5.5f), P(7, 14.5f));
                g.Lines(ink, 2.4f * k, P(13, 5.5f), P(13, 14.5f));
                break;
            case Glyph.Grip:
                for (int i = 0; i < 6; i++) g.FillEllipse(ink, X(i % 2 * 5 + 6.4f), Y(i / 2 * 5 + 3.9f), 2.2f * k, 2.2f * k);
                break;
            case Glyph.Play:
                g.FillPolygon(ink, P(7, 5), P(15, 10), P(7, 15));
                g.Polygon(ink, w, P(7, 5), P(15, 10), P(7, 15));
                break;

            case Glyph.Image:
                g.RoundFrame(ink, w, X(2.8f), Y(3.8f), 14.4f * k, 12.4f * k, 2.2f * k);
                g.Ellipse(ink, w * 0.9f, X(12), Y(6.2f), 2.2f * k, 2.2f * k);
                g.Lines(ink, w, P(3.4f, 14.2f), P(7.6f, 9.4f), P(10.8f, 13), P(12.4f, 11.4f), P(16, 15));
                break;
            case Glyph.Video:
                g.RoundFrame(ink, w, X(2.6f), Y(5.2f), 10.2f * k, 9.6f * k, 2 * k);
                g.Lines(ink, w, P(12.8f, 9), P(17.2f, 6.4f), P(17.2f, 13.6f), P(12.8f, 11));
                break;
            case Glyph.Keyboard:
                g.RoundFrame(ink, w, X(2.2f), Y(5), 15.6f * k, 10 * k, 2 * k);
                for (int i = 0; i < 4; i++) g.FillEllipse(ink, X(4.6f + i * 3), Y(7.4f), 1.7f * k, 1.7f * k);
                g.Lines(ink, w, P(7, 12.2f), P(13, 12.2f));
                break;
            case Glyph.Sliders:
                foreach (var (y, knob) in (ReadOnlySpan<(float, float)>)[(5, 12.5f), (10, 6.5f), (15, 11)])
                {
                    g.Lines(ink, w, P(3, y), P(knob - 2, y));
                    g.Lines(ink, w, P(knob + 2, y), P(17, y));
                    g.Ellipse(ink, w, X(knob - 2), Y(y - 2), 4 * k, 4 * k);
                }
                break;
            case Glyph.Folder:
                g.Polygon(ink, w, P(2.8f, 5), P(3.4f, 4.4f), P(7.8f, 4.4f), P(9.6f, 6.4f), P(16.6f, 6.4f), P(17.2f, 7), P(17.2f, 15), P(16.6f, 15.6f), P(3.4f, 15.6f), P(2.8f, 15));
                break;
            case Glyph.Info:
                g.Ellipse(ink, w, X(2.8f), Y(2.8f), 14.4f * k, 14.4f * k);
                g.Lines(ink, w, P(10, 9.4f), P(10, 13.8f));
                g.FillEllipse(ink, X(9), Y(5.8f), 2 * k, 2 * k);
                break;
            case Glyph.Exit:
                g.Arc(ink, w, X(3.4f), Y(3.8f), 13.2f * k, 13.2f * k, -55, 290);
                g.Lines(ink, w, P(10, 2.8f), P(10, 9.4f));
                break;
        }
    }
}
