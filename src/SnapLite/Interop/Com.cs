using System.Runtime.InteropServices;

namespace SnapLite.Interop;

/// <summary>
/// Calls into COM objects through their method tables, which Native AOT allows without generated wrappers.
/// Slot numbers come from the C declarations of each interface in the Windows SDK headers.
/// </summary>
internal static unsafe partial class Com
{
    public static nint Slot(nint obj, int index) => (*(nint**)obj)[index];

    public static void Release(nint obj)
    {
        if (obj != 0) ((delegate* unmanaged<nint, uint>)Slot(obj, 2))(obj);
    }

    public static void Release(ref nint obj)
    {
        Release(obj);
        obj = 0;
    }

    public static void AddRef(nint obj) => ((delegate* unmanaged<nint, uint>)Slot(obj, 1))(obj);

    /// <summary>Returns 0 when the object does not have the interface.</summary>
    public static nint Query(nint obj, in Guid iid)
    {
        nint result;
        fixed (Guid* p = &iid)
            return ((delegate* unmanaged<nint, Guid*, nint*, int>)Slot(obj, 0))(obj, p, &result) == 0 ? result : 0;
    }

    public static void Check(int hr, string what)
    {
        if (hr < 0) throw new ComException(hr, what);
    }

    // ---- method calls with common shapes
    public static int Call(nint obj, int slot) => ((delegate* unmanaged<nint, int>)Slot(obj, slot))(obj);
    public static int Call(nint obj, int slot, nint a) => ((delegate* unmanaged<nint, nint, int>)Slot(obj, slot))(obj, a);
    public static int Call(nint obj, int slot, nint a, nint b) => ((delegate* unmanaged<nint, nint, nint, int>)Slot(obj, slot))(obj, a, b);
    public static int Call(nint obj, int slot, nint a, nint b, nint c) => ((delegate* unmanaged<nint, nint, nint, nint, int>)Slot(obj, slot))(obj, a, b, c);

    /// <summary>For a method whose only parameter returns an object.</summary>
    public static nint Get(nint obj, int slot, string what)
    {
        nint result;
        Check(((delegate* unmanaged<nint, nint*, int>)Slot(obj, slot))(obj, &result), what);
        return result;
    }

    /// <summary>For a method with one parameter before the one that returns an object.</summary>
    public static nint Get(nint obj, int slot, nint a, string what)
    {
        nint result;
        Check(((delegate* unmanaged<nint, nint, nint*, int>)Slot(obj, slot))(obj, a, &result), what);
        return result;
    }

    /// <summary>For a method with two parameters before the one that returns an object.</summary>
    public static nint Get(nint obj, int slot, nint a, nint b, string what)
    {
        nint result;
        Check(((delegate* unmanaged<nint, nint, nint, nint*, int>)Slot(obj, slot))(obj, a, b, &result), what);
        return result;
    }

    [LibraryImport("combase", StringMarshalling = StringMarshalling.Utf16)] private static partial int WindowsCreateString(string text, int length, out nint hstring);
    [LibraryImport("combase")] private static partial int WindowsDeleteString(nint hstring);
    [LibraryImport("combase")] private static partial int RoGetActivationFactory(nint classId, in Guid iid, out nint factory);

    /// <summary>The factory of a Windows Runtime class, asked for one of its interfaces.</summary>
    public static nint Factory(string className, in Guid iid)
    {
        Check(WindowsCreateString(className, className.Length, out nint name), className);
        int hr = RoGetActivationFactory(name, iid, out nint factory);
        WindowsDeleteString(name);
        Check(hr, className);
        return factory;
    }

    /// <summary>Closes a Windows Runtime object (IClosable) and releases it.</summary>
    public static void Close(ref nint obj)
    {
        if (obj == 0) return;
        nint closable = Query(obj, new Guid("30d5a829-7fa4-4026-83bb-d75bae4ea99e"));
        if (closable != 0)
        {
            Call(closable, 6);
            Release(closable);
        }
        Release(ref obj);
    }
}

internal sealed class ComException(int hr, string what) : Exception($"{what} (0x{hr:X8})")
{
    public int Code { get; } = hr;
}
