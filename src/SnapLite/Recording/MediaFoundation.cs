using System.Runtime.InteropServices;
using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>Media Foundation functions, identifiers and IMFAttributes calls (slots from mfobjects.h).</summary>
internal static unsafe partial class Mf
{
    public const uint Version = 0x00020070, StartupNoSocket = 1;

    [LibraryImport("mfplat")] public static partial int MFStartup(uint version, uint flags);
    [LibraryImport("mfplat")] public static partial int MFShutdown();
    [LibraryImport("mfplat")] public static partial int MFCreateAttributes(out nint attributes, uint size);
    [LibraryImport("mfplat")] public static partial int MFCreateMediaType(out nint type);
    [LibraryImport("mfplat")] public static partial int MFCreateSample(out nint sample);
    [LibraryImport("mfplat")] public static partial int MFCreateMemoryBuffer(uint maxLength, out nint buffer);
    [LibraryImport("mfplat")] public static partial int MFCreateDXGIDeviceManager(out uint token, out nint manager);
    [LibraryImport("mfplat")] public static partial int MFCreateVideoSampleAllocatorEx(in Guid iid, out nint allocator);
    [LibraryImport("mfreadwrite", StringMarshalling = StringMarshalling.Utf16)] public static partial int MFCreateSinkWriterFromURL(string url, nint byteStream, nint attributes, out nint writer);
    [LibraryImport("mfreadwrite", StringMarshalling = StringMarshalling.Utf16)] public static partial int MFCreateSourceReaderFromURL(string url, nint attributes, out nint reader);

    // ---- media types (mfapi.h)
    public static readonly Guid MediaTypeVideo = new("73646976-0000-0010-8000-00aa00389b71");
    public static readonly Guid MediaTypeAudio = new("73647561-0000-0010-8000-00aa00389b71");
    public static readonly Guid FormatRgb32 = Fourcc(22);
    /// <summary>B8G8R8A8 on the GPU, the format of captured pictures; RGB32 there is B8G8R8X8, which they cannot be copied into.</summary>
    public static readonly Guid FormatArgb32 = Fourcc(21);
    public static readonly Guid FormatH264 = Fourcc(0x34363248);
    public static readonly Guid FormatPcm = Fourcc(1);
    public static readonly Guid FormatAac = Fourcc(0x1610);
    private static Guid Fourcc(uint code) => new(code, 0x0000, 0x0010, 0x80, 0x00, 0x00, 0xaa, 0x00, 0x38, 0x9b, 0x71);

    // ---- attributes
    public static readonly Guid MajorType = new("48eba18e-f8c9-4687-bf11-0a74c9f96a8f");
    public static readonly Guid Subtype = new("f7e34c9a-42e8-4714-b74b-cb29d72c35e5");
    public static readonly Guid AvgBitrate = new("20332624-fb0d-4d9e-bd0d-cbf6786c102e");
    public static readonly Guid InterlaceMode = new("e2724bb8-e676-4806-b4b2-a8d6efb44ccd");
    public static readonly Guid FrameSize = new("1652c33d-d6b2-4012-b834-72030849a37d");
    public static readonly Guid FrameRate = new("c459a2e8-3d2c-4e44-b132-fee5156c7bb0");
    public static readonly Guid PixelAspectRatio = new("c6376a1e-8d0a-4027-be45-6d9a0ad39bb6");
    public static readonly Guid DefaultStride = new("644b4e48-1e02-4516-b0eb-c01ca9d49ac6");
    public static readonly Guid AllSamplesIndependent = new("c9173739-5e56-461c-b713-46fb995cb95f");
    public static readonly Guid Mpeg2Profile = new("ad76a80b-2d5c-4e0b-b375-64e520137036");
    public static readonly Guid AudioChannels = new("37e48bf5-645e-4c5b-89de-ada9e29b696a");
    public static readonly Guid AudioSampleRate = new("5faeeae7-0290-4c31-9e8a-c534f68d9dba");
    public static readonly Guid AudioBitsPerSample = new("f2deb57f-40fa-4764-aa33-ed4f2d1ff669");
    public static readonly Guid AudioBytesPerSecond = new("1aab75c8-cfef-451c-ab95-ac034b8e1731");
    public static readonly Guid AudioBlockAlignment = new("322de230-9eeb-43bd-ab7a-ff412251541d");
    public static readonly Guid AacPayloadType = new("bfbabe79-7434-4d1c-94f0-72a3b9e17188");
    public static readonly Guid EnableHardwareTransforms = new("a634a91c-822b-41b9-a494-4de4643612b0");
    public static readonly Guid ContainerType = new("150ff23f-4abc-478b-ac4f-e1916fba1cca");
    public static readonly Guid ContainerFragmentedMp4 = new("9ba876f1-419f-4b77-a1e0-35959d9d4004");
    public static readonly Guid LowLatency = new("9c27891a-ed7a-40e1-88e8-b22727a024ee");
    public static readonly Guid DisableThrottling =new("08b845d8-2b74-4afe-9d53-be16d2d5ae4f");
    public static readonly Guid SinkWriterD3DManager = new("ec822da2-e1e9-4b29-a0d8-563c719f5269");
    public static readonly Guid Duration = new("6c990d33-bb8e-477a-8598-0d5d96fcd88a");
    public static readonly Guid AllocatorBindFlags = new("eacf97ad-065c-4408-bee3-fdcbfd128be2");
    public static readonly Guid TransformHardwareUrl = new("2fb866ac-b078-4942-ab6c-003d05cda674");
    public static readonly Guid TransformFriendlyName = new("314ffbae-5b41-4c95-9c19-4e7d586face3");
    public static readonly Guid CategoryVideoEncoder = new("f79eac7d-e545-4387-bdee-d647d7bde42a");

    // ---- interfaces
    public static readonly Guid IidSampleAllocatorEx = new("545b3a48-3283-4f62-866f-a62d8f598f9f");
    public static readonly Guid IidDxgiBuffer = new("e7174cfa-1c9e-48b1-8866-626226bfc258");
    public static readonly Guid IidSinkWriterEx = new("588d72ab-5bc1-496a-8714-b70617141b25");
    public static readonly Guid Iid2DBuffer = new("7dc9d5f9-9ed9-44ec-9bbf-0600bb589fbb");

    public const int SamplerAllocatorEmpty = unchecked((int)0xC00D4A3E);

    public static nint CreateAttributes(uint size)
    {
        Com.Check(MFCreateAttributes(out nint a, size), "MFCreateAttributes");
        return a;
    }

    public static nint CreateMediaType()
    {
        Com.Check(MFCreateMediaType(out nint t), "MFCreateMediaType");
        return t;
    }

    public static void SetUInt32(nint attributes, in Guid key, uint value)
    {
        fixed (Guid* k = &key) Com.Check(((delegate* unmanaged<nint, Guid*, uint, int>)Com.Slot(attributes, 21))(attributes, k, value), "SetUINT32");
    }

    public static void SetUInt64(nint attributes, in Guid key, ulong value)
    {
        fixed (Guid* k = &key) Com.Check(((delegate* unmanaged<nint, Guid*, ulong, int>)Com.Slot(attributes, 22))(attributes, k, value), "SetUINT64");
    }

    public static void SetPair(nint attributes, in Guid key, uint high, uint low) => SetUInt64(attributes, key, (ulong)high << 32 | low);

    public static void SetGuid(nint attributes, in Guid key, in Guid value)
    {
        fixed (Guid* k = &key, v = &value) Com.Check(((delegate* unmanaged<nint, Guid*, Guid*, int>)Com.Slot(attributes, 24))(attributes, k, v), "SetGUID");
    }

    public static void SetUnknown(nint attributes, in Guid key, nint value)
    {
        fixed (Guid* k = &key) Com.Check(((delegate* unmanaged<nint, Guid*, nint, int>)Com.Slot(attributes, 27))(attributes, k, value), "SetUnknown");
    }

    public static bool TryGetUInt32(nint attributes, in Guid key, out uint value)
    {
        uint v;
        int hr;
        fixed (Guid* k = &key) hr = ((delegate* unmanaged<nint, Guid*, uint*, int>)Com.Slot(attributes, 7))(attributes, k, &v);
        value = v;
        return hr == 0;
    }

    public static bool TryGetUInt64(nint attributes, in Guid key, out ulong value)
    {
        ulong v;
        int hr;
        fixed (Guid* k = &key) hr = ((delegate* unmanaged<nint, Guid*, ulong*, int>)Com.Slot(attributes, 8))(attributes, k, &v);
        value = v;
        return hr == 0;
    }

    public static Guid GetGuid(nint attributes, in Guid key)
    {
        Guid v;
        fixed (Guid* k = &key) Com.Check(((delegate* unmanaged<nint, Guid*, Guid*, int>)Com.Slot(attributes, 10))(attributes, k, &v), "GetGUID");
        return v;
    }

    public static string? GetString(nint attributes, in Guid key)
    {
        uint length;
        fixed (Guid* k = &key)
        {
            if (((delegate* unmanaged<nint, Guid*, uint*, int>)Com.Slot(attributes, 11))(attributes, k, &length) != 0) return null;
            var buffer = new char[length + 1];
            fixed (char* b = buffer)
                if (((delegate* unmanaged<nint, Guid*, char*, uint, uint*, int>)Com.Slot(attributes, 12))(attributes, k, b, length + 1, &length) != 0) return null;
            return new string(buffer, 0, (int)length);
        }
    }

    // ---- samples and buffers (IMFSample, IMFMediaBuffer)
    public static void SetSampleTime(nint sample, long time, long duration)
    {
        Com.Check(((delegate* unmanaged<nint, long, int>)Com.Slot(sample, 36))(sample, time), "SetSampleTime");
        Com.Check(((delegate* unmanaged<nint, long, int>)Com.Slot(sample, 38))(sample, duration), "SetSampleDuration");
    }

    public static nint BufferOf(nint sample)
    {
        nint buffer;
        Com.Check(((delegate* unmanaged<nint, uint, nint*, int>)Com.Slot(sample, 40))(sample, 0, &buffer), "GetBufferByIndex");
        return buffer;
    }
}
