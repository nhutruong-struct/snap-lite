//! Captures the monitors under the recorded area with Windows.Graphics.Capture, one capture each because a capture item covers a
//! single monitor, and keeps the latest picture of the area, put together, cropped and scaled, in a texture.

use std::slice;

use snaplite_core::geometry::{Point, Rect};
use snaplite_core::recording::clock::SECOND;
use snaplite_core::recording::plan::{self, VideoPlan};
use snaplite_core::strings;
use windows::Foundation::TimeSpan;
use windows::Graphics::Capture::{Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_GENERATE_MIPS, D3D11_USAGE_STAGING,
    ID3D11CommandList, ID3D11Texture2D,
};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::core::{Error, Interface, Result, factory};

use super::frame_painter::{Extras, FramePainter};
use super::gpu::{self, Drawing, Gpu, texture_of};

/// A monitor under the recorded area.
pub struct Shown {
    pub handle: HMONITOR,
    /// In screen pixels.
    pub bounds: Rect,
    pub scale: f32,
}

/// One monitor's capture and the part of the area it shows.
struct Capture {
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    /// The whole monitor's.
    size: SizeInt32,
    /// The part of the area, in the monitor's picture.
    part: Rect,
    /// Where that part goes in the area.
    at: Point,
    seen: bool,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

/// Draws the area at the size of the video: enlarged by repeating pixels, which stay sharp, or reduced smoothly. The commands are
/// collected once and run for every picture.
pub struct Scaler {
    /// To put the area into, at its own size.
    pub picture: ID3D11Texture2D,
    pub commands: ID3D11CommandList,
}

impl Scaler {
    pub fn new(gpu: &Gpu, plan: VideoPlan, target: &ID3D11Texture2D) -> Result<Self> {
        // Drawing blends 2×2 pixels, enough down to half the size. What is left above that is halved before.
        let halvings = plan.halvings();
        let mut about = texture_of(plan.source.width(), plan.source.height());
        if halvings > 0 {
            about.MipLevels = halvings as u32 + 1;
            about.MiscFlags = D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32;
        }
        let picture = gpu.texture(&about)?;
        let drawing = Drawing::new(gpu)?;
        if halvings > 0 {
            drawing.make_smaller_sizes(&gpu.view(&picture)?);
        }
        let (whole, level) = (Rect::from_size(0, 0, plan.width, plan.height), gpu.view_of_level(&picture, halvings)?);
        drawing.over(&gpu.target(target, 0)?, whole, &[&level], &gpu.sampler(!plan.is_enlarged())?, &gpu::plain(gpu)?);
        Ok(Self { picture, commands: drawing.finish()? })
    }
}

pub struct ScreenSource {
    gpu: Gpu,
    plan: VideoPlan,
    captures: Vec<Capture>,
    current: ID3D11Texture2D,
    scaler: Option<Scaler>,
    painter: FramePainter,
    /// A frame to be read by the processor.
    in_memory: Option<InMemory>,
    is_lost: bool,
    has_picture: bool,
    /// A picture came since the last frame was made.
    is_fresh: bool,
}

impl ScreenSource {
    /// `monitors` are those that the plan's source overlaps. `with_pointer` has Windows draw the pointer whenever the screen is
    /// refreshed; with a path in the extras, it is drawn at its place in every frame instead.
    pub fn new(gpu: &Gpu, monitors: &[Shown], plan: VideoPlan, fps: i32, with_pointer: bool, extras: Extras) -> Result<Self> {
        let current = gpu.texture(&texture_of(plan.width, plan.height))?;
        let scaler = (plan.is_enlarged() || plan.is_reduced()).then(|| Scaler::new(gpu, plan, &current)).transpose()?;
        let painter = FramePainter::new(gpu, plan, &current, extras, monitors.first().map_or(1.0, |m| m.scale))?;
        // Parts of the area that no monitor shows (monitors of different sizes side by side) stay black.
        gpu.clear(scaler.as_ref().map_or(&current, |s| &s.picture))?;
        let device = gpu.for_capture()?;
        let mut captures = Vec::new();
        for monitor in monitors {
            if let Some((part, at)) = plan::monitor_part(plan.source, monitor.bounds) {
                captures.push(start(&device, monitor.handle, part, at, fps, with_pointer)?);
            }
        }
        if captures.is_empty() {
            return Err(Error::new(E_FAIL, strings::screen_unreadable()));
        }
        Ok(Self {
            gpu: gpu.clone(),
            plan,
            captures,
            current,
            scaler,
            painter,
            in_memory: None,
            is_lost: false,
            has_picture: false,
            is_fresh: false,
        })
    }

    /// A monitor changed size or went away; the recording has to end.
    pub fn is_lost(&self) -> bool {
        self.is_lost
    }

    /// Whether every monitor has delivered a picture.
    pub fn has_picture(&self) -> bool {
        self.has_picture
    }

    /// Whether a picture came since [`used`](Self::used).
    pub fn is_fresh(&self) -> bool {
        self.is_fresh
    }

    /// A frame was made of the latest picture.
    pub fn used(&mut self) {
        self.is_fresh = false;
    }

    /// Takes the newest picture each monitor has delivered, if any.
    pub fn update(&mut self) -> Result<()> {
        let whole = self.scaler.as_ref().map_or(&self.current, |s| &s.picture);
        let mut changed = false;
        for capture in &mut self.captures {
            // Dropping a frame gives it back to its pool.
            let Some(frame) = std::iter::from_fn(|| capture.pool.TryGetNextFrame().ok()).last() else { continue };
            if frame.ContentSize()? != capture.size {
                self.is_lost = true;
                let _ = frame.Close();
                return Ok(());
            }
            copy_part(&self.gpu, &frame, capture, whole)?;
            let _ = frame.Close();
            (capture.seen, changed) = (true, true);
        }
        if changed {
            if let Some(scaler) = &self.scaler {
                self.gpu.run(&scaler.commands);
            }
            self.has_picture = self.captures.iter().all(|c| c.seen);
            self.is_fresh = true;
        }
        Ok(())
    }

    /// Draws the latest picture into one slice of a texture of the same size, with the pointer where it was at a moment.
    pub fn paint(&mut self, texture: &ID3D11Texture2D, slice: u32, moment: i64) -> Result<()> {
        self.painter.paint(texture, slice, moment)
    }

    /// The same into memory, for encoders that cannot take textures: hands over one row after the other, from the top.
    pub fn paint_rows(&mut self, moment: i64, row: impl FnMut(usize, &[u32])) -> Result<()> {
        if self.in_memory.is_none() {
            self.in_memory = Some(InMemory::new(&self.gpu, self.plan.width, self.plan.height)?);
        }
        let Some(memory) = &self.in_memory else { return Ok(()) };
        self.painter.paint(&memory.frame, 0, moment)?;
        memory.read(&self.gpu, row)
    }
}

/// A texture to draw into, and a copy of it that the processor can read.
pub struct InMemory {
    pub frame: ID3D11Texture2D,
    copy: ID3D11Texture2D,
    width: i32,
    height: i32,
}

impl InMemory {
    pub fn new(gpu: &Gpu, width: i32, height: i32) -> Result<Self> {
        let mut about = texture_of(width, height);
        let frame = gpu.texture(&about)?;
        (about.Usage, about.BindFlags, about.CPUAccessFlags) = (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32);
        Ok(Self { frame, copy: gpu.texture(&about)?, width, height })
    }

    /// Hands over one row after the other, from the top.
    pub fn read(&self, gpu: &Gpu, mut row: impl FnMut(usize, &[u32])) -> Result<()> {
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the rows are read between the two calls, while they are there.
        unsafe {
            gpu.context.CopyResource(&self.copy, &self.frame);
            gpu.context.Map(&self.copy, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            for y in 0..self.height as usize {
                let start = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize).cast::<u32>();
                row(y, slice::from_raw_parts(start, self.width as usize));
            }
            gpu.context.Unmap(&self.copy, 0);
        }
        Ok(())
    }
}

fn start(device: &IDirect3DDevice, monitor: HMONITOR, part: Rect, at: Point, fps: i32, with_pointer: bool) -> Result<Capture> {
    let items = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { items.CreateForMonitor(monitor)? };
    let size = item.Size()?;
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(device, DirectXPixelFormat::B8G8R8A8UIntNormalized, 2, size)?;
    let session = pool.CreateCaptureSession(&item)?;
    // Older versions of Windows lack these two. Without the second, there is a yellow frame around the monitor while recording.
    let _ = session.SetIsCursorCaptureEnabled(with_pointer);
    let _ = session.SetIsBorderRequired(false);
    // Windows waits 16 ms between pictures by default, and then delivers some 36 a second: too few for a video with 60. Without a wait,
    // on a screen with 120 Hz or more, the two places of the pool are full long before the next frame, and the newer pictures are
    // dropped: the frame would show the screen as it was 15 to 20 ms before. A third of a frame is in between. Older versions of
    // Windows lack this too.
    let _ = session.SetMinUpdateInterval(TimeSpan { duration: SECOND / i64::from(fps.max(1)) / 3 });
    session.StartCapture()?;
    Ok(Capture { pool, session, size, part, at, seen: false })
}

fn copy_part(gpu: &Gpu, frame: &Direct3D11CaptureFrame, capture: &Capture, whole: &ID3D11Texture2D) -> Result<()> {
    let (part, at) = (capture.part, capture.at);
    let part = D3D11_BOX { left: part.l as u32, top: part.t as u32, front: 0, right: part.r as u32, bottom: part.b as u32, back: 1 };
    // SAFETY: the part is within both textures.
    unsafe {
        let texture: ID3D11Texture2D = frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()?;
        gpu.context.CopySubresourceRegion(whole, 0, at.x as u32, at.y as u32, 0, &texture, 0, Some(&part));
    }
    Ok(())
}
