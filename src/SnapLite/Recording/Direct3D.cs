using System.Runtime.InteropServices;
using SnapLite.Interop;

namespace SnapLite.Recording;

[StructLayout(LayoutKind.Sequential)]
internal struct TextureDesc
{
    public uint Width, Height, MipLevels, ArraySize, Format, SampleCount, SampleQuality, Usage, BindFlags, CpuAccess, Misc;

    public static TextureDesc Bgra(int width, int height) => new()
    {
        Width = (uint)width, Height = (uint)height, MipLevels = 1, ArraySize = 1, Format = Direct3D.Bgra, SampleCount = 1,
        BindFlags = Direct3D.BindShaderResource | Direct3D.BindRenderTarget,
    };
}

/// <summary>The few Direct3D 11 calls the recorder needs (slots from d3d11.h and dxgi.h).</summary>
internal static unsafe partial class Direct3D
{
    public const uint Bgra = 87, BindShaderResource = 0x8, BindRenderTarget = 0x20, UsageStaging = 3, CpuRead = 0x20000, GenerateMipsFlag = 0x1;
    public static readonly Guid IidTexture2D = new("6f15aaf2-d208-4e89-9ab4-489535d34f9c");
    private static readonly Guid s_dxgiDevice = new("54ec77fa-1377-44e6-8c32-88fd5f44c84c");
    private static readonly Guid s_multithread = new("9B7E4E00-342C-4106-A19F-4F2704F689F0");

    [LibraryImport("d3d11")]
    private static partial int D3D11CreateDevice(nint adapter, int driverType, nint software, uint flags, int* levels, uint count, uint sdk, out nint device, out int level, out nint context);
    [LibraryImport("d3d11")] private static partial int CreateDirect3D11DeviceFromDXGIDevice(nint dxgiDevice, out nint inspectable);
    [LibraryImport("dxgi")] private static partial int CreateDXGIFactory1(in Guid iid, out nint factory);
    private static readonly Guid s_factory1 = new("770aae78-f26f-4dba-a829-253c83d1b387"), s_factory6 = new("c1b6694f-ff09-44a9-b03c-77900a0a1d17");
    private static readonly Guid s_adapter1 = new("29038f61-3839-4626-91fd-086879011a05");

    /// <summary>
    /// A device that Media Foundation may use from its own threads too, on the graphics adapter that shows
    /// <paramref name="monitor"/>: pictures then never cross between GPUs, and a laptop does not wake its discrete
    /// GPU (and its fan) for a screen that the integrated one shows. Without such an adapter, the one that uses
    /// the least power; then the default one.
    /// </summary>
    public static (nint Device, nint Context) CreateDevice(nint monitor = 0)
    {
        const uint bgraSupport = 0x20, videoSupport = 0x800;
        nint adapter = FindAdapter(monitor);
        int type = adapter != 0 ? 0 : 1; // D3D_DRIVER_TYPE_UNKNOWN with an adapter, else HARDWARE
        int hr = D3D11CreateDevice(adapter, type, 0, bgraSupport | videoSupport, null, 0, 7, out nint device, out _, out nint context);
        if (hr < 0) hr = D3D11CreateDevice(adapter, type, 0, bgraSupport, null, 0, 7, out device, out _, out context);
        Com.Release(adapter);
        if (hr < 0) hr = D3D11CreateDevice(0, 1, 0, bgraSupport, null, 0, 7, out device, out _, out context);
        Com.Check(hr, "D3D11CreateDevice");
        nint multithread = Com.Query(device, s_multithread);
        if (multithread != 0)
        {
            Com.Call(multithread, 5, 1); // SetMultithreadProtected
            Com.Release(multithread);
        }
        return (device, context);
    }

    private static nint FindAdapter(nint monitor)
    {
        if (CreateDXGIFactory1(s_factory1, out nint factory) < 0) return 0;
        byte* desc = stackalloc byte[96]; // DXGI_OUTPUT_DESC: name, rect, attached, rotation, monitor
        try
        {
            for (uint i = 0; monitor != 0; i++)
            {
                nint adapter;
                if (Com.Call(factory, 12, (nint)i, (nint)(&adapter)) != 0) break; // EnumAdapters1
                for (uint j = 0; ; j++)
                {
                    nint output;
                    if (Com.Call(adapter, 7, (nint)j, (nint)(&output)) != 0) break; // EnumOutputs
                    bool shows = Com.Call(output, 7, (nint)desc) == 0 && *(nint*)(desc + 88) == monitor;
                    Com.Release(output);
                    if (shows) return adapter;
                }
                Com.Release(adapter);
            }
            nint factory6 = Com.Query(factory, s_factory6), lowPower = 0;
            if (factory6 != 0)
            {
                var iid = s_adapter1;
                ((delegate* unmanaged<nint, uint, uint, Guid*, nint*, int>)Com.Slot(factory6, 29))(factory6, 0, 1, &iid, &lowPower); // EnumAdapterByGpuPreference, minimum power
                Com.Release(factory6);
            }
            return lowPower;
        }
        finally { Com.Release(factory); }
    }

    /// <summary>The Windows Runtime wrapper of the device, which Windows.Graphics.Capture takes.</summary>
    public static nint WinRtDevice(nint device)
    {
        nint dxgi = Com.Query(device, s_dxgiDevice);
        int hr = CreateDirect3D11DeviceFromDXGIDevice(dxgi, out nint result);
        Com.Release(dxgi);
        Com.Check(hr, "CreateDirect3D11DeviceFromDXGIDevice");
        return result;
    }

    /// <summary>The name of the graphics adapter, for the trace.</summary>
    public static string AdapterName(nint device)
    {
        nint dxgi = Com.Query(device, s_dxgiDevice), adapter = 0;
        try
        {
            if (dxgi == 0 || Com.Call(dxgi, 7, (nint)(&adapter)) != 0) return "?";
            char* desc = stackalloc char[160]; // DXGI_ADAPTER_DESC starts with WCHAR Description[128]
            return Com.Call(adapter, 8, (nint)desc) == 0 ? new string(desc) : "?";
        }
        finally
        {
            Com.Release(adapter);
            Com.Release(dxgi);
        }
    }

    /// <param name="pixels">What is in it at first, rows of <paramref name="pitch"/> bytes; or null.</param>
    public static nint CreateTexture(nint device, in TextureDesc desc, void* pixels = null, int pitch = 0)
    {
        nint texture;
        nint* data = stackalloc nint[] { (nint)pixels, pitch }; // D3D11_SUBRESOURCE_DATA
        fixed (TextureDesc* d = &desc)
            Com.Check(((delegate* unmanaged<nint, TextureDesc*, nint*, nint*, int>)Com.Slot(device, 5))(device, d, pixels == null ? null : data, &texture), "CreateTexture2D");
        return texture;
    }

    public static nint CreateView(nint device, nint texture) => Com.Get(device, 7, texture, 0, "CreateShaderResourceView");

    /// <summary>A view of a single level of a BGRA texture.</summary>
    public static nint CreateView(nint device, nint texture, int level)
    {
        const uint texture2D = 4;
        uint* desc = stackalloc uint[] { Bgra, texture2D, (uint)level, 1, 0, 0 }; // D3D11_SHADER_RESOURCE_VIEW_DESC
        return Com.Get(device, 7, texture, (nint)desc, "CreateShaderResourceView");
    }

    /// <param name="slice">Which one, of an array of BGRA textures.</param>
    public static nint CreateTargetView(nint device, nint texture, uint slice = 0)
    {
        const uint texture2DArray = 5;
        uint* desc = stackalloc uint[] { Bgra, texture2DArray, 0, slice, 1 }; // D3D11_RENDER_TARGET_VIEW_DESC
        return Com.Get(device, 9, texture, (nint)desc, "CreateRenderTargetView");
    }

    /// <param name="slot">CreateVertexShader (12) or CreatePixelShader (15).</param>
    public static nint CreateShader(nint device, int slot, ReadOnlySpan<byte> code)
    {
        nint shader;
        fixed (byte* c = code) Com.Check(((delegate* unmanaged<nint, byte*, nint, nint, nint*, int>)Com.Slot(device, slot))(device, c, code.Length, 0, &shader), "CreateShader");
        return shader;
    }

    /// <summary>How a picture is read when it is drawn at another size: blended, or each pixel as it is.</summary>
    public static nint CreateSampler(nint device, bool smooth)
    {
        const uint linear = 0x14, point = 0, clamp = 3, never = 1;
        uint* desc = stackalloc uint[13]; // D3D11_SAMPLER_DESC
        new Span<uint>(desc, 13).Clear();
        (desc[0], desc[1], desc[2], desc[3], desc[5], desc[6]) = (smooth ? linear : point, clamp, clamp, clamp, 1, never);
        nint sampler;
        Com.Check(((delegate* unmanaged<nint, uint*, nint*, int>)Com.Slot(device, 23))(device, desc, &sampler), "CreateSamplerState");
        return sampler;
    }

    /// <summary>For pictures with premultiplied alpha, which let through what is under them.</summary>
    public static nint CreateBlending(nint device)
    {
        const uint one = 2, inverseSourceAlpha = 6, add = 1, allChannels = 15;
        uint* desc = stackalloc uint[66]; // D3D11_BLEND_DESC: two flags, then eight numbers for each of eight targets
        new Span<uint>(desc, 66).Clear();
        new Span<uint>([1, one, inverseSourceAlpha, add, one, inverseSourceAlpha, add, allChannels]).CopyTo(new Span<uint>(desc + 2, 8));
        return Com.Get(device, 20, (nint)desc, "CreateBlendState");
    }

    /// <param name="blending">From <see cref="CreateBlending"/>, or 0 to draw opaque again.</param>
    public static void SetBlending(nint context, nint blending) =>
        ((delegate* unmanaged<nint, nint, float*, uint, void>)Com.Slot(context, 35))(context, blending, null, 0xFFFFFFFF); // OMSetBlendState

    /// <summary>Draws over a part of a target, which may reach beyond its edges.</summary>
    /// <param name="pictures">What the pixel shader reads, from the first register on.</param>
    public static void DrawOver(nint context, nint target, RectI at, ReadOnlySpan<nint> pictures, nint sampler, nint vertexShader, nint pixelShader)
    {
        const int triangleList = 4;
        float* viewport = stackalloc float[] { at.L, at.T, at.Width, at.Height, 0, 1 };
        ((delegate* unmanaged<nint, uint, nint*, nint, void>)Com.Slot(context, 33))(context, 1, &target, 0); // OMSetRenderTargets
        ((delegate* unmanaged<nint, uint, float*, void>)Com.Slot(context, 44))(context, 1, viewport); // RSSetViewports
        ((delegate* unmanaged<nint, int, void>)Com.Slot(context, 24))(context, triangleList); // IASetPrimitiveTopology
        ((delegate* unmanaged<nint, nint, nint, uint, void>)Com.Slot(context, 11))(context, vertexShader, 0, 0); // VSSetShader
        ((delegate* unmanaged<nint, nint, nint, uint, void>)Com.Slot(context, 9))(context, pixelShader, 0, 0); // PSSetShader
        fixed (nint* p = pictures) ((delegate* unmanaged<nint, uint, uint, nint*, void>)Com.Slot(context, 8))(context, 0, (uint)pictures.Length, p); // PSSetShaderResources
        ((delegate* unmanaged<nint, uint, uint, nint*, void>)Com.Slot(context, 10))(context, 0, 1, &sampler); // PSSetSamplers
        ((delegate* unmanaged<nint, uint, uint, void>)Com.Slot(context, 13))(context, 3, 0); // Draw
    }

    /// <summary>Runs recorded commands and puts the state of the context back as it was.</summary>
    public static void Execute(nint context, nint commands) =>
        ((delegate* unmanaged<nint, nint, int, void>)Com.Slot(context, 58))(context, commands, 1);

    /// <param name="x">Where the copy goes in the target, with <paramref name="y"/>.</param>
    public static void CopyRegion(nint context, nint target, uint targetLevel, nint source, uint sourceLevel, RectI? box, int x = 0, int y = 0)
    {
        var copy = (delegate* unmanaged<nint, nint, uint, uint, uint, uint, nint, uint, uint*, void>)Com.Slot(context, 46);
        if (box is { } b)
        {
            uint* d3dBox = stackalloc uint[] { (uint)b.L, (uint)b.T, 0, (uint)b.R, (uint)b.B, 1 };
            copy(context, target, targetLevel, (uint)x, (uint)y, 0, source, sourceLevel, d3dBox);
        }
        else copy(context, target, targetLevel, (uint)x, (uint)y, 0, source, sourceLevel, null);
    }

    /// <summary>Fills the first level of a render-target texture with opaque black.</summary>
    public static void Clear(nint device, nint context, nint texture)
    {
        nint view = CreateTargetView(device, texture);
        float* black = stackalloc float[] { 0, 0, 0, 1 };
        ((delegate* unmanaged<nint, nint, float*, void>)Com.Slot(context, 50))(context, view, black);
        Com.Release(view);
    }

    public static void Copy(nint context, nint target, nint source) => ((delegate* unmanaged<nint, nint, nint, void>)Com.Slot(context, 47))(context, target, source);

    public static void GenerateMips(nint context, nint view) => ((delegate* unmanaged<nint, nint, void>)Com.Slot(context, 54))(context, view);

    /// <summary>Maps a staging texture for reading; returns the first row and the distance between rows.</summary>
    public static byte* Map(nint context, nint texture, out int pitch)
    {
        byte* mapped = stackalloc byte[16]; // D3D11_MAPPED_SUBRESOURCE
        Com.Check(((delegate* unmanaged<nint, nint, uint, int, uint, byte*, int>)Com.Slot(context, 14))(context, texture, 0, 1, 0, mapped), "Map");
        pitch = *(int*)(mapped + 8);
        return *(byte**)mapped;
    }

    public static void Unmap(nint context, nint texture) => ((delegate* unmanaged<nint, nint, uint, void>)Com.Slot(context, 15))(context, texture, 0);
}
