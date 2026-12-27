//! The few things of Direct3D 11 that the recorder needs.

use std::slice;

use snaplite_core::geometry::Rect;
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Win32::Foundation::{E_POINTER, HMODULE};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN, D3D_SRV_DIMENSION_TEXTURE2D, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_GPU_PREFERENCE_MINIMUM_POWER, IDXGIAdapter, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, IDXGIFactory6,
};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11DeviceFromDXGIDevice;
use windows::core::{Error, Interface, Result};

/// A picture that a shader reads.
pub type View = ID3D11ShaderResourceView;

#[derive(Clone)]
pub struct Gpu {
    pub device: ID3D11Device,
    pub context: ID3D11DeviceContext,
}

// SAFETY: Direct3D lets every thread use a device, and its context too once it is told to protect it, which `new` does.
unsafe impl Send for Gpu {}

/// What Direct3D hands over through a pointer.
fn made<T>(make: impl FnOnce(Option<*mut Option<T>>) -> Result<()>) -> Result<T> {
    let mut made = None;
    make(Some(&mut made))?;
    made.ok_or_else(|| Error::from(E_POINTER))
}

/// What there is to say about a texture with blue, green, red and alpha that shaders read and draw into.
pub fn texture_of(width: i32, height: i32) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: width as u32,
        Height: height as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
        ..Default::default()
    }
}

impl Gpu {
    /// A device that Media Foundation may use from its own threads too, on the graphics adapter that shows the monitor: pictures
    /// then never cross between GPUs, and a laptop does not wake its discrete GPU (and its fan) for a screen that the integrated one
    /// shows. Without such an adapter, the one that uses the least power; then the default one.
    pub fn new(monitor: HMONITOR) -> Result<Self> {
        let adapter = adapter_of(monitor);
        let simple = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
        let gpu = create(adapter.as_ref(), simple | D3D11_CREATE_DEVICE_VIDEO_SUPPORT)
            .or_else(|_| create(adapter.as_ref(), simple))
            .or_else(|_| create(None, simple))?;
        if let Ok(threads) = gpu.device.cast::<ID3D11Multithread>() {
            let _ = unsafe { threads.SetMultithreadProtected(true) };
        }
        Ok(gpu)
    }

    /// The name of the graphics adapter, for the trace.
    pub fn name(&self) -> String {
        let about = || unsafe { self.device.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc() };
        about().map_or("?".into(), |d| {
            let length = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
            String::from_utf16_lossy(&d.Description[..length])
        })
    }

    /// The device as Windows.Graphics.Capture takes it.
    pub fn for_capture(&self) -> Result<IDirect3DDevice> {
        unsafe { CreateDirect3D11DeviceFromDXGIDevice(&self.device.cast::<IDXGIDevice>()?) }?.cast()
    }

    pub fn texture(&self, about: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
        made(|t| unsafe { self.device.CreateTexture2D(about, None, t) })
    }

    /// A picture of these pixels, `width` in a row.
    pub fn picture(&self, pixels: &[u32], width: i32) -> Result<View> {
        let height = pixels.len() as i32 / width.max(1);
        assert_eq!(pixels.len(), width as usize * height as usize);
        let data = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: width as u32 * 4, SysMemSlicePitch: 0 };
        // SAFETY: there are as many pixels as the size says, and they are copied before the call returns.
        let texture = made(|t| unsafe { self.device.CreateTexture2D(&texture_of(width, height), Some(&data), t) })?;
        self.view(&texture)
    }

    pub fn view(&self, texture: &ID3D11Texture2D) -> Result<View> {
        made(|v| unsafe { self.device.CreateShaderResourceView(texture, None, v) })
    }

    /// Of a single one of the sizes that a texture has.
    pub fn view_of_level(&self, texture: &ID3D11Texture2D, level: i32) -> Result<View> {
        let about = D3D11_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: level as u32, MipLevels: 1 } },
        };
        made(|v| unsafe { self.device.CreateShaderResourceView(texture, Some(&about), v) })
    }

    /// To draw into a texture. `slice` says into which one, of an array of them.
    pub fn target(&self, texture: &ID3D11Texture2D, slice: u32) -> Result<ID3D11RenderTargetView> {
        let array = D3D11_TEX2D_ARRAY_RTV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 };
        let about = D3D11_RENDER_TARGET_VIEW_DESC {
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2DARRAY,
            Anonymous: D3D11_RENDER_TARGET_VIEW_DESC_0 { Texture2DArray: array },
        };
        made(|v| unsafe { self.device.CreateRenderTargetView(texture, Some(&about), v) })
    }

    /// How a picture is read when it is drawn at another size: blended, or each pixel as it is.
    pub fn sampler(&self, smooth: bool) -> Result<ID3D11SamplerState> {
        let about = D3D11_SAMPLER_DESC {
            Filter: if smooth { D3D11_FILTER_MIN_MAG_LINEAR_MIP_POINT } else { D3D11_FILTER_MIN_MAG_MIP_POINT },
            AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
            AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
            MaxAnisotropy: 1,
            ComparisonFunc: D3D11_COMPARISON_NEVER,
            ..Default::default()
        };
        made(|s| unsafe { self.device.CreateSamplerState(&about, s) })
    }

    /// For pictures with premultiplied alpha, which let through what is under them.
    pub fn blending(&self) -> Result<ID3D11BlendState> {
        let mut about = D3D11_BLEND_DESC::default();
        about.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ONE,
            DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        made(|b| unsafe { self.device.CreateBlendState(&about, b) })
    }

    /// Fills a texture with opaque black.
    pub fn clear(&self, texture: &ID3D11Texture2D) -> Result<()> {
        unsafe { self.context.ClearRenderTargetView(&self.target(texture, 0)?, &[0.0, 0.0, 0.0, 1.0]) };
        Ok(())
    }
}

fn create(adapter: Option<&IDXGIAdapter>, flags: D3D11_CREATE_DEVICE_FLAG) -> Result<Gpu> {
    let kind = if adapter.is_some() { D3D_DRIVER_TYPE_UNKNOWN } else { D3D_DRIVER_TYPE_HARDWARE };
    let mut context = None;
    let device = made(|device| unsafe {
        D3D11CreateDevice(adapter, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, device, None, Some(&mut context))
    })?;
    Ok(Gpu { device, context: context.ok_or_else(|| Error::from(E_POINTER))? })
}

fn adapter_of(monitor: HMONITOR) -> Option<IDXGIAdapter> {
    // SAFETY: each number is asked for until there is no more.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        for adapter in (0..).map_while(|i| factory.EnumAdapters1(i).ok()) {
            let shows = |output: u32| Some(adapter.EnumOutputs(output).ok()?.GetDesc().is_ok_and(|d| d.Monitor == monitor));
            if (0..).map_while(shows).any(|shows| shows) {
                return adapter.cast().ok();
            }
        }
        let factory: IDXGIFactory6 = factory.cast().ok()?;
        factory.EnumAdapterByGpuPreference::<IDXGIAdapter1>(0, DXGI_GPU_PREFERENCE_MINIMUM_POWER).ok()?.cast().ok()
    }
}

/// Collects drawing commands to run them as a single call: Media Foundation uses the same device from its own threads and must not
/// come between them.
pub struct Drawing {
    context: ID3D11DeviceContext,
    vertex: ID3D11VertexShader,
}

/// Which pixels a picture gives when it is drawn over another one.
pub struct Brush {
    pixel: ID3D11PixelShader,
}

pub fn plain(gpu: &Gpu) -> Result<Brush> {
    brush(gpu, include_bytes!("shaders/pixel.bin"))
}

/// The mouse pointer, from how it looks on black and on white.
pub fn pointer(gpu: &Gpu) -> Result<Brush> {
    brush(gpu, include_bytes!("shaders/pointer.bin"))
}

fn brush(gpu: &Gpu, code: &[u8]) -> Result<Brush> {
    Ok(Brush { pixel: made(|s| unsafe { gpu.device.CreatePixelShader(code, None, s) })? })
}

impl Drawing {
    pub fn new(gpu: &Gpu) -> Result<Self> {
        let code = include_bytes!("shaders/vertex.bin");
        Ok(Self {
            context: made(|c| unsafe { gpu.device.CreateDeferredContext(0, c) })?,
            vertex: made(|s| unsafe { gpu.device.CreateVertexShader(code, None, s) })?,
        })
    }

    pub fn make_smaller_sizes(&self, picture: &View) {
        unsafe { self.context.GenerateMips(picture) };
    }

    /// `None` to draw opaque again.
    pub fn blend(&self, blending: Option<&ID3D11BlendState>) {
        unsafe { self.context.OMSetBlendState(blending, None, u32::MAX) };
    }

    /// Draws over a part of a target, which may reach beyond its edges.
    pub fn over(&self, target: &ID3D11RenderTargetView, at: Rect, pictures: &[&View], sampler: &ID3D11SamplerState, brush: &Brush) {
        let (x, y, width, height) = (at.l as f32, at.t as f32, at.width() as f32, at.height() as f32);
        let area = D3D11_VIEWPORT { TopLeftX: x, TopLeftY: y, Width: width, Height: height, MinDepth: 0.0, MaxDepth: 1.0 };
        let mut inputs: [Option<View>; 3] = Default::default();
        for (input, &picture) in inputs.iter_mut().zip(pictures) {
            *input = Some(picture.clone());
        }
        let c = &self.context;
        // SAFETY: Direct3D keeps what it needs of these for as long as it does.
        unsafe {
            c.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            c.RSSetViewports(Some(slice::from_ref(&area)));
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vertex, None);
            c.PSSetShader(&brush.pixel, None);
            c.PSSetShaderResources(0, Some(&inputs[..pictures.len()]));
            c.PSSetSamplers(0, Some(&[Some(sampler.clone())]));
            c.Draw(3, 0);
        }
    }

    pub fn finish(&self) -> Result<ID3D11CommandList> {
        made(|c| unsafe { self.context.FinishCommandList(false, c) })
    }
}

impl Gpu {
    /// Runs collected commands and puts the state of the context back as it was.
    pub fn run(&self, commands: &ID3D11CommandList) {
        unsafe { self.context.ExecuteCommandList(commands, true) };
    }
}
