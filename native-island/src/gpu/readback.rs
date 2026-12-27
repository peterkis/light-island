//! Hardware parity tests use the same shader code and swap-chain format as
//! the desktop. A staging texture is never allocated by the normal UI.
use super::*;
use std::ptr::{null, null_mut};
use tiny_skia::Pixmap;
use windows_sys::{core::w, Win32::UI::WindowsAndMessaging::*};

struct HiddenWindow(windows_sys::Win32::Foundation::HWND);

impl Drop for HiddenWindow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}

pub(crate) struct Offscreen {
    window: Window,
    _host: HiddenWindow,
    staging: ID3D11Texture2D,
    size: Size,
    pub frames: u32,
    pub panels: u32,
    pub filters: u32,
}

impl Offscreen {
    pub fn new(size: Size) -> Result<Self> {
        // The GPUI Windows renderer requires a composition target. This
        // never-shown static popup has neither the app class nor a title.
        let h = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                size.0 as i32,
                size.1 as i32,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if h.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        let host = HiddenWindow(h);
        let window = Window::new(h)?;
        let device = &window.renderer.pipe.device;
        let staging = texture::texture(device, size, OUTPUT, 0)?;
        Ok(Self {
            window,
            _host: host,
            staging,
            size,
            frames: 0,
            panels: 0,
            filters: 0,
        })
    }

    pub fn adapter(&self) -> Result<String> {
        let adapter = unsafe { self.window.renderer.pipe.adapter.GetDesc1()? };
        Ok(String::from_utf16_lossy(&adapter.Description)
            .trim_end_matches('\0')
            .to_string())
    }

    pub fn gpui_frames(&self) -> usize {
        self.window.body_frames
    }

    pub fn read(&mut self, frame: &Frame) -> Result<Pixmap> {
        let (w, h) = self.size;
        if frame
            .pixmap
            .as_ref()
            .is_none_or(|p| p.width() != w || p.height() > h)
        {
            return Err(E_INVALIDARG.into());
        }
        let c = self.window.renderer.pipe.context.clone();
        self.window.draw(self.size, frame, false, |raw| {
            unsafe {
                c.CopyResource(&self.staging, raw);
            }
            Ok(())
        })?;
        let mut image = Pixmap::new(w, h).ok_or(E_INVALIDARG)?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: two identically sized, non-MSAA BGRA targets. Copy and
        // Map are ordered on this device's immediate context. Respect row
        // pitch and unmap before any subsequent draw or early return.
        unsafe {
            c.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            if mapped.pData.is_null() || mapped.RowPitch < 4 * w {
                c.Unmap(&self.staging, 0);
                return Err(E_FAIL.into());
            }
            for (y, row) in image
                .data_mut()
                .chunks_exact_mut(w as usize * 4)
                .enumerate()
            {
                let ptr = mapped.pData.cast::<u8>().add(y * mapped.RowPitch as usize);
                row.copy_from_slice(std::slice::from_raw_parts(ptr, row.len()));
                for pixel in row.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                }
            }
            c.Unmap(&self.staging, 0);
        }
        self.frames += 1;
        self.panels += u32::from(frame.panel.is_some());
        self.filters += u32::from(frame.panel.as_ref().is_some_and(|p| p.sigma >= 0.25));
        Ok(image)
    }
}
