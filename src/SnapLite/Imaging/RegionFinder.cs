using SnapLite.Interop;

namespace SnapLite.Imaging;

/// <summary>
/// Finds the regions inside an app's window, such as its side bar, toolbar or document, by asking UI Automation.
/// Apps answer at their own pace, so everything happens on a background thread and only the latest request counts.
/// </summary>
internal sealed unsafe class RegionFinder : IDisposable
{
    private const int MaxDepth = 64, MaxChildren = 2000, MinSize = 8;
    private const uint TimeoutMs = 1000;

    // Browsers and apps built on them list their regions only after someone asks, and need a moment for it.
    // So the first answers are not final: ask again this long after the first time.
    private static readonly int[] s_askAgainMs = [250, 600, 1200, 2500];

    /// <summary>An element of the app. Its children are fetched when the mouse first gets there, and kept.</summary>
    private sealed class Node(nint element, RectI bounds)
    {
        public readonly nint Element = element;
        public readonly RectI Bounds = bounds;
        public Node[]? Children;
    }

    private sealed class Tree
    {
        public readonly long Opened = Environment.TickCount64;
        public Node? Root;
        public int TimesAskedAgain;
        public long Expires => TimesAskedAgain < s_askAgainMs.Length ? Opened + s_askAgainMs[TimesAskedAgain] : long.MaxValue;
    }

    private readonly RectI _screen;
    private readonly Action<nint, RectI[]> _found;
    private readonly Lock _lock = new();
    private readonly AutoResetEvent _wake = new(false);
    private readonly Dictionary<nint, Tree> _windows = [];
    private (AppWindow Window, PointI Point)? _next;
    private volatile bool _stop;
    private nint _automation, _request, _everything;

    /// <param name="screen">The captured screen area; points and regions are relative to its top left corner.</param>
    /// <param name="found">Receives the window and its regions at the point, from outside to inside, on a background thread.</param>
    public RegionFinder(RectI screen, Action<nint, RectI[]> found)
    {
        _screen = screen;
        _found = found;
        // In the background, so that an app that does not answer cannot keep SnapLite from exiting.
        new Thread(Run, 512 * 1024) { IsBackground = true, Name = "Regions" }.Start();
    }

    public void Request(AppWindow window, PointI p)
    {
        lock (_lock) _next = (window, p);
        _wake.Set();
    }

    public void Dispose()
    {
        _stop = true;
        _wake.Set();
    }

    private void Run()
    {
        // Not the thread type of the main thread: UI Automation asks for one without a message loop.
        Win32.CoInitializeEx(0, 0);
        try
        {
            if (!Start()) return;
            (AppWindow Window, PointI Point)? current = null;
            RectI[] known = [];
            while (true)
            {
                long wait = current is { } c ? _windows[c.Window.Handle].Expires - Environment.TickCount64 : long.MaxValue;
                _wake.WaitOne(wait > int.MaxValue ? Timeout.Infinite : (int)Math.Max(0, wait));
                if (_stop) return;
                bool asked;
                lock (_lock)
                {
                    asked = _next != null;
                    current = _next ?? current;
                    _next = null;
                }
                if (current is not { } now) continue;
                var regions = RegionsAt(now.Window, now.Point);
                if (asked || !regions.AsSpan().SequenceEqual(known)) _found(now.Window.Handle, regions);
                known = regions;
            }
        }
        catch (Exception ex)
        {
            // Whole windows can still be picked.
            App.ErrorLog.Write(ex);
        }
        finally
        {
            foreach (var tree in _windows.Values) Release(tree.Root);
            foreach (nint obj in new[] { _everything, _request, _automation }) Release(obj);
            Win32.CoUninitialize();
        }
    }

    private RectI[] RegionsAt(AppWindow window, PointI p)
    {
        if (!_windows.TryGetValue(window.Handle, out var tree)) _windows[window.Handle] = tree = new Tree { Root = Open(window) };
        else if (tree.Expires <= Environment.TickCount64)
        {
            while (tree.Expires <= Environment.TickCount64) tree.TimesAskedAgain++;
            Release(tree.Root);
            tree.Root = Open(window);
        }
        RectI[] best = [];
        if (tree.Root != null) Explore(tree.Root, []);
        return best;

        // Layers can cover each other, and some are empty, so all of them are followed to find the smallest region.
        void Explore(Node node, List<RectI> path)
        {
            if (path.Count > 0 && (best.Length == 0 || Area(path[^1]) < Area(best[^1]))) best = [.. path];
            if (path.Count == MaxDepth || IsOutdated(window)) return;
            foreach (var child in node.Children ??= ChildrenOf(node))
            {
                if (!child.Bounds.Contains(p)) continue;
                path.Add(child.Bounds);
                Explore(child, path);
                path.RemoveAt(path.Count - 1);
            }
        }
    }

    private static long Area(RectI r) => (long)r.Width * r.Height;

    /// <summary>The user has moved on to another window or closed the overlay.</summary>
    private bool IsOutdated(AppWindow window)
    {
        if (_stop) return true;
        lock (_lock) return _next is { } next && next.Window.Handle != window.Handle;
    }

    // ---- UI Automation, called through the interfaces' method tables (slot numbers from UIAutomationClient.h)

    private bool Start()
    {
        var clsid = new Guid("e22ad333-b25f-460c-83d0-0581107395c9"); // CUIAutomation8
        var iid = new Guid("34723aff-0c9d-49d0-9896-7ab52df8cd8a"); // IUIAutomation2
        if (Win32.CoCreateInstance(clsid, 0, 1, iid, out _automation) != 0) return false;
        ((delegate* unmanaged<nint, uint, int>)Slot(_automation, 61))(_automation, TimeoutMs); // put_ConnectionTimeout
        ((delegate* unmanaged<nint, uint, int>)Slot(_automation, 63))(_automation, TimeoutMs); // put_TransactionTimeout
        _request = Get(_automation, 20); // CreateCacheRequest
        _everything = Get(_automation, 21); // CreateTrueCondition
        const int boundingRectangle = 30001;
        return _request != 0 && _everything != 0
            && ((delegate* unmanaged<nint, int, int>)Slot(_request, 3))(_request, boundingRectangle) == 0; // AddProperty
    }

    private Node? Open(AppWindow window)
    {
        nint element;
        int error = ((delegate* unmanaged<nint, nint, nint*, int>)Slot(_automation, 6))(_automation, window.Handle, &element); // ElementFromHandle
        return error == 0 && element != 0 ? new Node(element, window.Bounds) : null;
    }

    /// <summary>Asks the app for all children and their positions in one go.</summary>
    private Node[] ChildrenOf(Node parent)
    {
        const int children = 2;
        nint array;
        int error = ((delegate* unmanaged<nint, int, nint, nint, nint*, int>)Slot(parent.Element, 8))
            (parent.Element, children, _everything, _request, &array); // FindAllBuildCache
        if (error != 0 || array == 0) return [];

        int count;
        ((delegate* unmanaged<nint, int*, int>)Slot(array, 3))(array, &count); // get_Length
        var nodes = new List<Node>();
        for (int i = 0; i < Math.Min(count, MaxChildren); i++)
        {
            nint element;
            if (((delegate* unmanaged<nint, int, nint*, int>)Slot(array, 4))(array, i, &element) != 0 || element == 0) continue; // GetElement
            RectI r;
            error = ((delegate* unmanaged<nint, RectI*, int>)Slot(element, 75))(element, &r); // get_CachedBoundingRectangle
            // Scrolled content can reach far outside the part of the window it is seen through.
            if (error == 0) r = r.Offset(-_screen.L, -_screen.T).Intersect(parent.Bounds);
            if (error == 0 && r.Width >= MinSize && r.Height >= MinSize) nodes.Add(new Node(element, r));
            else Release(element);
        }
        Release(array);
        return [.. nodes];
    }

    private static nint Slot(nint obj, int index) => (*(nint**)obj)[index];

    private static nint Get(nint obj, int slot)
    {
        nint result;
        return ((delegate* unmanaged<nint, nint*, int>)Slot(obj, slot))(obj, &result) == 0 ? result : 0;
    }

    private static void Release(Node? node)
    {
        if (node == null) return;
        foreach (var child in node.Children ?? []) Release(child);
        Release(node.Element);
    }

    private static void Release(nint obj)
    {
        if (obj != 0) ((delegate* unmanaged<nint, uint>)Slot(obj, 2))(obj);
    }
}
