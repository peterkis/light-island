//! GPUI draws the island interior. A pass on the same D3D11 device draws
//! vector edge coverage, the panel filter, ink and masks. Only offline QA
//! maps the target back to RAM.
use crate::{draw::Panel, window::Frame};
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, HWND},
        Graphics::{
            Direct3D::{D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST},
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};

mod filter;
mod present;
#[cfg(any(test, feature = "qa"))]
mod readback;
#[cfg(test)]
mod tests;
mod texture;

pub(crate) use present::Window;
#[cfg(any(test, feature = "qa"))]
pub(crate) use readback::Offscreen;
use texture::{Image, Scratch};

type Size = (u32, u32);
const SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};
const COLOR: DXGI_FORMAT = DXGI_FORMAT_R8G8B8A8_UINT;
#[cfg(any(test, feature = "qa"))]
const OUTPUT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;

fn created<T>(object: Option<T>) -> Result<T> {
    object.ok_or_else(|| E_FAIL.into())
}

/// Exactly the constant buffer declared in island.hlsl. No implicit padding.
#[repr(C)]
struct Parameters {
    extent: [u32; 2],
    radius: u32,
    vertical: u32,
    origin: [i32; 2],
    layer_size: [u32; 2],
    layer_alpha: f32,
    opacity: u32,
    has_mask: u32,
    fade: f32,
    clip_rows: [i32; 2],
    source_top: f32,
    padding: u32,
    light: [u32; 4],
    taps: [u32; 16],
    cut: [u32; 256],
    opacity_table: [u32; 64],
}

const _: () = assert!(std::mem::size_of::<Parameters>() == 89 * 16);

impl Parameters {
    fn new(size: Size) -> Self {
        Self {
            extent: [size.0, size.1],
            radius: 0,
            vertical: 0,
            origin: [0, 0],
            layer_size: [0, 0],
            layer_alpha: 1.,
            opacity: 255,
            has_mask: 0,
            fade: 1.,
            clip_rows: [0, 0],
            source_top: 0.,
            padding: 0,
            light: [0; 4],
            taps: [0; 16],
            cut: [0; 256],
            opacity_table: [0; 64],
        }
    }
}

struct Pipeline {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    #[cfg(any(test, feature = "qa"))]
    adapter: IDXGIAdapter1,
    cover: ID3D11BlendState,
    vertex: ID3D11VertexShader,
    compact: ID3D11PixelShader,
    gaussian: ID3D11PixelShader,
    resample: ID3D11PixelShader,
    compose: ID3D11PixelShader,
    uniform: ID3D11Buffer,
}

macro_rules! shader {
    ($name:literal) => {
        include_bytes!(concat!(env!("OUT_DIR"), "/", $name, ".cso"))
    };
}

impl Pipeline {
    fn new(device: ID3D11Device) -> Result<Self> {
        // SAFETY: use the immediate context of GPUI's device exclusively
        // in its final pass on the UI thread. Reject software adapters.
        unsafe {
            let context = device.GetImmediateContext()?;
            let dxgi: IDXGIDevice1 = device.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let adapter: IDXGIAdapter1 = dxgi.GetAdapter()?.cast()?;
            if adapter.GetDesc1()?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0
                || device.GetFeatureLevel().0 < D3D_FEATURE_LEVEL_11_0.0
            {
                return Err(E_FAIL.into());
            }
            // GPUI's body is black. The ink owns RGB. Body and ink share
            // one group opacity, so meeting their alpha via MAX keeps
            // opacity from being multiplied twice at overlapped pixels.
            let mut blend = D3D11_BLEND_DESC::default();
            blend.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_ZERO,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_ONE,
                BlendOpAlpha: D3D11_BLEND_OP_MAX,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut cover = None;
            device.CreateBlendState(&blend, Some(&mut cover))?;
            let mut vertex = None;
            device.CreateVertexShader(shader!("screen"), None, Some(&mut vertex))?;
            let pixel = |bytes: &[u8]| {
                let mut out = None;
                device.CreatePixelShader(bytes, None, Some(&mut out))?;
                created(out)
            };
            let mut uniform = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: std::mem::size_of::<Parameters>() as u32,
                    BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut uniform),
            )?;
            Ok(Self {
                vertex: created(vertex)?,
                uniform: created(uniform)?,
                compact: pixel(shader!("compact"))?,
                gaussian: pixel(shader!("gaussian"))?,
                resample: pixel(shader!("resample"))?,
                compose: pixel(shader!("compose"))?,
                device,
                context,
                #[cfg(any(test, feature = "qa"))]
                adapter,
                cover: created(cover)?,
            })
        }
    }

    fn draw(
        &self,
        target: &ID3D11RenderTargetView,
        viewport: Size,
        pixel: &ID3D11PixelShader,
        sources: [Option<&ID3D11ShaderResourceView>; 4],
        params: &Parameters,
    ) {
        let c = &self.context;
        let textures = sources.map(|s| s.cloned());
        let viewport = D3D11_VIEWPORT {
            Width: viewport.0 as f32,
            Height: viewport.1 as f32,
            MaxDepth: 1.,
            ..Default::default()
        };
        // SAFETY: no sharing or nested dispatch. The target has no alias
        // in the input resources. Unbind both sides even on the last pass
        // so a later privacy reset releases all references immediately.
        unsafe {
            c.UpdateSubresource(
                &self.uniform,
                0,
                None,
                std::ptr::from_ref(params).cast(),
                0,
                0,
            );
            c.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vertex, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.uniform.clone())]));
            c.PSSetShader(pixel, None);
            c.RSSetViewports(Some(&[viewport]));
            c.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            c.PSSetShaderResources(0, Some(&textures));
            c.Draw(3, 0);
            c.PSSetShaderResources(0, Some(&[None, None, None, None]));
            c.OMSetRenderTargets(None, None);
        }
    }
}

struct Renderer {
    pipe: Pipeline,
    scratch: Scratch,
}

impl Renderer {
    fn new(device: ID3D11Device) -> Result<Self> {
        Ok(Self {
            pipe: Pipeline::new(device)?,
            scratch: Scratch::default(),
        })
    }

    fn render(&mut self, frame: &Frame, output: &ID3D11RenderTargetView) -> Result<()> {
        let pixels = frame.pixmap.as_ref().ok_or(E_INVALIDARG)?;
        let height = frame.visible_rows.unwrap_or(pixels.height());
        if height == 0 || height > pixels.height() {
            return Err(E_INVALIDARG.into());
        }
        let size = (pixels.width(), height);
        let count = (pixels.width() * height) as usize;
        let p = &self.pipe;
        let s = &mut self.scratch;
        let mut params = Parameters::new(size);
        params.opacity = frame.opacity.unwrap_or(255).into();
        let filtered = if let Some(panel) = &frame.panel {
            let layer = filter::paint(p, s, panel, &mut params)?;
            let mask = if let Some(mask) = &panel.mask {
                let m = Image::fit(&mut s.mask, &p.device, size, DXGI_FORMAT_R8_UINT, false)?;
                m.upload(
                    &p.context,
                    size,
                    mask.data().get(..count).ok_or(E_INVALIDARG)?,
                )?;
                params.has_mask = 1;
                // In the software sampler, masks are divided by 255,
                // while RGBA texels are multiplied by its f32 reciprocal.
                params.cut = std::array::from_fn(|i| (i as f32 / 255.).to_bits());
                Some(&m.view)
            } else {
                None
            };
            (Some(layer), mask)
        } else {
            (None, None)
        };
        let base = Image::fit(&mut s.base, &p.device, size, COLOR, false)?;
        base.upload(&p.context, size, &pixels.data()[..count * 4])?;
        let outline = if let Some(light) = frame.light {
            params.light = [
                light.bottom,
                light.upper,
                light.lower,
                frame.shell.len() as u32,
            ];
            if frame.shell.is_empty() {
                None
            } else {
                let rows = frame.shell.len() as u32;
                let table = Image::fit(
                    &mut s.axes,
                    &p.device,
                    (rows, 2),
                    DXGI_FORMAT_R32_UINT,
                    false,
                )?;
                s.axis_data.clear();
                for &[left, right] in &frame.shell {
                    s.axis_data.extend_from_slice(&left.to_le_bytes());
                    s.axis_data.extend_from_slice(&right.to_le_bytes());
                }
                table.upload(&p.context, (rows, 1), &s.axis_data)?;
                Some(&table.view)
            }
        } else {
            None
        };
        unsafe {
            p.context.OMSetBlendState(&p.cover, None, u32::MAX);
        }
        p.draw(
            output,
            size,
            &p.compose,
            [Some(&base.view), filtered.0.as_ref(), filtered.1, outline],
            &params,
        );
        unsafe { p.device.GetDeviceRemovedReason() }
    }
}
