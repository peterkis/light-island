//! Pooled render targets. Active bounds are tracked separately from
//! allocations so a growing blur does not recreate a texture every tick.
use super::*;

pub(super) fn texture(
    device: &ID3D11Device,
    size: Size,
    format: DXGI_FORMAT,
    bind: u32,
) -> Result<ID3D11Texture2D> {
    let mut texture = None;
    let staging = bind == 0;
    let dynamic = bind == D3D11_BIND_SHADER_RESOURCE.0 as u32;
    let desc = D3D11_TEXTURE2D_DESC {
        Width: size.0,
        Height: size.1,
        MipLevels: 1,
        ArraySize: 1,
        Format: format,
        SampleDesc: SAMPLE,
        Usage: if staging {
            D3D11_USAGE_STAGING
        } else if dynamic {
            D3D11_USAGE_DYNAMIC
        } else {
            D3D11_USAGE_DEFAULT
        },
        BindFlags: bind,
        CPUAccessFlags: if staging {
            D3D11_CPU_ACCESS_READ.0 as u32
        } else if dynamic {
            D3D11_CPU_ACCESS_WRITE.0 as u32
        } else {
            0
        },
        ..Default::default()
    };
    // SAFETY: the device validates dimensions and the descriptor, and
    // returns one owned texture to the caller on success.
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut texture))?;
    }
    created(texture)
}

pub(super) fn target(
    device: &ID3D11Device,
    texture: &ID3D11Texture2D,
) -> Result<ID3D11RenderTargetView> {
    let mut view = None;
    unsafe {
        device.CreateRenderTargetView(texture, None, Some(&mut view))?;
    }
    created(view)
}

pub(super) struct Image {
    raw: ID3D11Texture2D,
    pub view: ID3D11ShaderResourceView,
    pub target: Option<ID3D11RenderTargetView>,
    capacity: Size,
    bytes_per_pixel: u32,
}

impl Image {
    pub fn fit<'a>(
        slot: &'a mut Option<Self>,
        device: &ID3D11Device,
        size: Size,
        format: DXGI_FORMAT,
        renderable: bool,
    ) -> Result<&'a mut Self> {
        let (w, h) = size;
        if w == 0 || h == 0 || w > 16384 || h > 16384 {
            return Err(E_INVALIDARG.into());
        }
        if slot
            .as_ref()
            .is_none_or(|s| s.capacity.0 < w || s.capacity.1 < h)
        {
            let capacity = (
                w.next_multiple_of(64),
                if h <= 2 { h } else { h.next_multiple_of(64) },
            );
            let bind = D3D11_BIND_SHADER_RESOURCE.0
                | if renderable {
                    D3D11_BIND_RENDER_TARGET.0
                } else {
                    0
                };
            let raw = texture(device, capacity, format, bind as u32)?;
            let mut view = None;
            unsafe {
                device.CreateShaderResourceView(&raw, None, Some(&mut view))?;
            }
            let target = if renderable {
                Some(target(device, &raw)?)
            } else {
                None
            };
            *slot = Some(Self {
                raw,
                view: created(view)?,
                target,
                capacity,
                bytes_per_pixel: if format == DXGI_FORMAT_R8_UINT { 1 } else { 4 },
            });
        }
        slot.as_mut().ok_or_else(|| E_FAIL.into())
    }

    pub fn upload(&self, context: &ID3D11DeviceContext, size: Size, data: &[u8]) -> Result<()> {
        let (w, h) = size;
        if w == 0
            || h == 0
            || w > self.capacity.0
            || h > self.capacity.1
            || data.len() != (w * h * self.bytes_per_pixel) as usize
        {
            return Err(E_INVALIDARG.into());
        }
        if self.target.is_none() {
            let mut map = D3D11_MAPPED_SUBRESOURCE::default();
            let stride = (w * self.bytes_per_pixel) as usize;
            // SAFETY: dynamic input only, no active view. Each source row
            // is valid for stride bytes. Honor the adapter's padding and
            // never read write-combined memory. Unmap on every mapped path.
            unsafe {
                context.Map(&self.raw, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut map))?;
                if map.pData.is_null() || (map.RowPitch as usize) < stride {
                    context.Unmap(&self.raw, 0);
                    return Err(E_FAIL.into());
                }
                for (y, row) in data.chunks_exact(stride).enumerate() {
                    let dst = map.pData.cast::<u8>().add(y * map.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(row.as_ptr(), dst, stride);
                }
                context.Unmap(&self.raw, 0);
            }
            return Ok(());
        }
        let area = D3D11_BOX {
            right: w,
            bottom: h,
            back: 1,
            ..Default::default()
        };
        // SAFETY: a tightly packed, validated prefix of a single-sample
        // texture. UpdateSubresource copies the bytes before returning.
        unsafe {
            context.UpdateSubresource(
                &self.raw,
                0,
                Some(&area),
                data.as_ptr().cast(),
                w * self.bytes_per_pixel,
                0,
            );
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Scratch {
    pub base: Option<Image>,
    pub mask: Option<Image>,
    pub panel: [Option<Image>; 2],
    pub axes: Option<Image>,
    pub axis_data: Vec<u8>,
}
