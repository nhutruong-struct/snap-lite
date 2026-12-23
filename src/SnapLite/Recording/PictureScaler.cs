using SnapLite.Interop;

namespace SnapLite.Recording;

/// <summary>
/// Draws the recorded area at the size of the video on the GPU: enlarged by repeating pixels, which stay sharp, or
/// reduced smoothly. The commands are recorded once and run as a single call for every picture, because Media
/// Foundation uses the same device from its own threads and must not come between them.
/// </summary>
internal sealed unsafe class PictureScaler : IDisposable
{
    private nint _picture, _commands;

    /// <summary>The texture to put the area into, at its own size.</summary>
    public nint Picture => _picture;

    /// <param name="target">A render-target texture of the video's size.</param>
    public PictureScaler(nint device, VideoPlan plan, nint target)
    {
        nint context = 0, all = 0, level = 0, view = 0, vertex = 0, pixel = 0, sampler = 0;
        try
        {
            // Drawing blends 2×2 pixels, enough down to half the size. What is left above that is halved before.
            int halvings = plan.Halvings;
            var desc = TextureDesc.Bgra(plan.Source.Width, plan.Source.Height);
            if (halvings > 0) (desc.MipLevels, desc.Misc) = ((uint)halvings + 1, Direct3D.GenerateMipsFlag);
            _picture = Direct3D.CreateTexture(device, desc);
            level = Direct3D.CreateView(device, _picture, halvings);
            view = Direct3D.CreateTargetView(device, target);
            vertex = Direct3D.CreateShader(device, 12, ScaleShaders.Vertex);
            pixel = Direct3D.CreateShader(device, 15, ScaleShaders.Pixel);
            sampler = Direct3D.CreateSampler(device, smooth: !plan.IsEnlarged);

            context = Com.Get(device, 27, 0, "CreateDeferredContext");
            if (halvings > 0)
            {
                all = Direct3D.CreateView(device, _picture);
                Direct3D.GenerateMips(context, all);
            }
            Direct3D.DrawOver(context, view, new RectI(0, 0, plan.Width, plan.Height), [level], sampler, vertex, pixel);
            _commands = Com.Get(context, 114, 0, "FinishCommandList");
        }
        catch
        {
            Dispose();
            throw;
        }
        finally
        {
            foreach (nint o in (ReadOnlySpan<nint>)[context, all, level, view, vertex, pixel, sampler]) Com.Release(o);
        }
    }

    /// <summary>Draws <see cref="Picture"/> into the target.</summary>
    public void Run(nint context) => Direct3D.Execute(context, _commands);

    public void Dispose()
    {
        Com.Release(ref _commands);
        Com.Release(ref _picture);
    }
}
