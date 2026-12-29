// Samewave extension to gpui_renderer_d3d11 0.3.0, Apache-2.0.
// The host can add a GPU pass after the GPUI scene and before flip.
// No raw pointers to GPUI internals or second swap chain are required.
use super::*;

impl D3D11Renderer {
    /// The device used by this graphics session.
    pub fn drawing_device(&self) -> Result<ID3D11Device> {
        Ok(self
            .devices
            .as_ref()
            .context("No drawing device")?
            .device
            .clone())
    }

    /// Render a transparent GPUI scene, then a caller-supplied pass on the
    /// same target. The callback must release its target references before
    /// returning. Offline callers can inspect the frame without a flip.
    pub fn draw_with_pass(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
        present: bool,
        pass: impl FnOnce(&ID3D11Texture2D, &ID3D11RenderTargetView) -> windows::core::Result<()>,
    ) -> Result<()> {
        anyhow::ensure!(!self.skip_draws, "Device recovery in progress");
        let reattach = self.resources.is_none();
        if reattach {
            let devices = self.devices.as_ref().context("No drawing device")?;
            self.width = size.width.0.max(1) as u32;
            self.height = size.height.0.max(1) as u32;
            self.resources = Some(DirectXResources::new(
                devices,
                self.width,
                self.height,
                self.hwnd,
                self.direct_composition.is_none(),
            )?);
        } else {
            self.try_resize(size)?;
        }
        self.render(scene, WindowBackgroundAppearance::Transparent)?;
        let devices = self.devices.as_ref().context("No drawing device")?;
        let resources = self.resources.as_ref().context("No drawing surface")?;
        let texture = resources.render_target.as_ref().context("No target")?;
        let view = resources
            .render_target_view
            .as_ref()
            .context("No target view")?;
        // The next GPUI pass installs its own state. Never leave the user
        // pass's bindings live over a resize, eviction or early return.
        unsafe { devices.device_context.ClearState() };
        let result = pass(texture, view);
        unsafe { devices.device_context.ClearState() };
        result?;
        if present {
            self.present()?;
            if let Some(comp) = &self.direct_composition {
                if reattach {
                    let active = self
                        .resources
                        .as_ref()
                        .context("No surface after present")?;
                    comp.set_swap_chain(&active.swap_chain)?;
                }
                anyhow::ensure!(
                    unsafe { comp.comp_device.CheckDeviceState()?.as_bool() },
                    "Composition device unavailable"
                );
            }
        }
        Ok(())
    }

    /// Disconnect and release the entire flip queue before releasing capture
    /// protection or switching to a different rendering backend.
    pub fn discard_surface(&mut self) -> Result<()> {
        if self.resources.is_none() {
            return Ok(());
        }
        if let Some(devices) = &self.devices {
            unsafe { devices.device_context.ClearState() };
        }
        if let Some(comp) = &self.direct_composition {
            unsafe {
                comp.comp_visual.SetContent(None)?;
                comp.comp_target.SetRoot(None)?;
                comp.comp_device.Commit()?;
                comp.comp_device.WaitForCommitCompletion()?;
            }
        }
        self.resources.take();
        Ok(())
    }
}
