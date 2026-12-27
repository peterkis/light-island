//! GPUI owns the D3D11 session, native composition target, geometry
//! batches, clear, resizing and Present. Only the last effect pass is
//! application-specific. No HWND replacement or secondary message loop.
use super::*;
use gpui::{point, size, Bounds, ContentMask, DevicePixels, Quad, ScaledPixels, Scene};
use gpui_renderer_d3d11::{D3D11Renderer, D3D11Session, FontRenderingParams};

fn native_error(error: anyhow::Error) -> windows::core::Error {
    error
        .downcast::<windows::core::Error>()
        .unwrap_or_else(|e| windows::core::Error::new(E_FAIL, e.to_string()))
}

/// Only the outline geometry is reusable. Never cache titles, user actions,
/// layer bitmaps or report contents in a GPUI element or sprite atlas.
#[derive(Default)]
struct Body {
    rows: Vec<[u16; 2]>,
    alpha: Option<u8>,
    scene: Scene,
}

impl Body {
    fn update(&mut self, rows: &[[u16; 2]], opacity: Option<u8>) {
        if rows == self.rows && self.alpha == opacity {
            return;
        }
        self.rows.clear();
        self.rows.extend_from_slice(rows);
        self.alpha = opacity;
        self.scene.clear();
        let mut first = 0;
        let scaled = |v: usize| ScaledPixels(v as f32);
        while first < rows.len() {
            let [left, right] = rows[first];
            let mut end = first + 1;
            while end < rows.len() && rows[end] == rows[first] {
                end += 1;
            }
            if left < right {
                let bounds = Bounds::new(
                    point(scaled(left as usize), scaled(first)),
                    size(scaled((right - left) as usize), scaled(end - first)),
                );
                self.scene.insert_primitive(Quad {
                    bounds,
                    content_mask: ContentMask { bounds },
                    background: gpui::rgba(u32::from(opacity.unwrap_or(255))).into(),
                    ..Default::default()
                });
            }
            first = end;
        }
        self.scene.finish();
    }
}

pub(crate) struct Window {
    session: D3D11Session,
    engine: D3D11Renderer,
    pub(super) renderer: Renderer,
    body: Body,
    epoch: Option<u64>,
    pub frames: usize,
    pub filters: usize,
    pub body_frames: usize,
}

impl Window {
    pub fn new(hwnd: windows_sys::Win32::Foundation::HWND) -> Result<Self> {
        let session = D3D11Session::new(false).map_err(native_error)?;
        Self::on_session(hwnd, session)
    }

    pub fn companion(&self, hwnd: windows_sys::Win32::Foundation::HWND) -> Result<Self> {
        Self::on_session(hwnd, self.session.clone())
    }

    fn on_session(
        hwnd: windows_sys::Win32::Foundation::HWND,
        session: D3D11Session,
    ) -> Result<Self> {
        // The final pass already contains the calibrated DirectWrite ink,
        // so GPUI text synthesis and its contrast adjustments remain unused.
        let engine = session
            .create_renderer(
                HWND(hwnd),
                FontRenderingParams {
                    gamma_ratios: [1.; 4],
                    grayscale_enhanced_contrast: 0.,
                    subpixel_enhanced_contrast: 0.,
                    is_bgr: false,
                },
            )
            .map_err(native_error)?;
        let renderer = Renderer::new(engine.drawing_device().map_err(native_error)?)?;
        Ok(Self {
            session,
            engine,
            renderer,
            body: Body::default(),
            epoch: None,
            frames: 0,
            filters: 0,
            body_frames: 0,
        })
    }

    pub fn present(&mut self, extent: Size, frame: &Frame) -> Result<()> {
        self.draw(extent, frame, true, |_| Ok(()))
    }

    pub(super) fn draw(
        &mut self,
        extent: Size,
        frame: &Frame,
        present: bool,
        inspect: impl FnOnce(&ID3D11Texture2D) -> Result<()>,
    ) -> Result<()> {
        if self.epoch.is_some_and(|old| old != frame.epoch) {
            self.hide()?;
        }
        self.epoch = Some(frame.epoch);
        self.body.update(&frame.shell, frame.opacity);
        let pixels = size(DevicePixels(extent.0 as i32), DevicePixels(extent.1 as i32));
        self.engine
            .draw_with_pass(&self.body.scene, pixels, present, |target, view| {
                self.renderer.render(frame, view)?;
                inspect(target)
            })
            .map_err(native_error)?;
        self.frames += 1;
        self.body_frames += usize::from(!self.body.scene.quads.is_empty());
        self.filters += usize::from(frame.panel.as_ref().is_some_and(|p| p.sigma >= 0.25));
        Ok(())
    }

    pub fn hide(&mut self) -> Result<()> {
        self.renderer.scratch = Scratch::default();
        self.body = Body::default();
        self.epoch = None;
        self.engine.discard_surface().map_err(native_error)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.engine.discard_surface();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn equal_scanlines_share_a_gpui_batch_and_shrink_clears_stale_quads() {
        let mut body = Body::default();
        let rows = [[0, 0], [1, 5], [1, 5], [2, 4], [2, 4], [0, 0]];
        body.update(&rows, None);
        assert_eq!(body.scene.quads.len(), 2);
        assert_eq!(body.scene.quads[0].bounds.size.height.0, 2.);
        body.update(&rows, None);
        assert_eq!(body.scene.quads.len(), 2);
        body.update(&rows[..2], Some(90));
        assert_eq!(body.scene.quads.len(), 1);
        body.update(&[], None);
        assert!(body.scene.quads.is_empty());
    }
}
