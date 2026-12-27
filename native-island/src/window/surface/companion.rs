//! The secondary target never participates in focus or capture. A desktop
//! grab always belongs to the fixed main HWND, including during handoff.
use super::*;

const CLASS: *const u16 = w!("Samewave.NativePill");

unsafe extern "system" fn pill_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_ERASEBKGND => 1,
        WM_CLOSE => 0,
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | MOUSE_LEAVE => {
            let owner = GetWindow(h, GW_OWNER);
            if !owner.is_null() {
                let mut p = POINT {
                    x: l as i16 as i32,
                    y: (l >> 16) as i16 as i32,
                };
                // Convert immediately. The two targets can hand off before
                // the owner drains its posted input.
                MapWindowPoints(h, owner, &mut p, 1);
                if msg == WM_MOUSEMOVE {
                    let mut tracker = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                        dwFlags: TME_LEAVE,
                        hwndTrack: h,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tracker);
                }
                let pos = p.x as u16 as LPARAM | ((p.y as u16 as LPARAM) << 16);
                PostMessageW(owner, WM_APP + msg, w, pos);
            }
            0
        }
        _ => DefWindowProcW(h, msg, w, l),
    }
}

struct Handle(HWND);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a popup is created, used and destroyed by the UI thread.
        unsafe {
            DestroyWindow(self.0);
            UnregisterClassW(CLASS, GetModuleHandleW(null()));
        }
    }
}

impl Handle {
    fn create(owner: HWND, hardware: bool) -> Result<Self, String> {
        unsafe {
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(pill_proc),
                hInstance: module,
                hCursor: LoadCursorW(null_mut(), IDC_HAND),
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassW(&class) == 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let output = if hardware {
                WS_EX_NOREDIRECTIONBITMAP
            } else {
                WS_EX_LAYERED
            };
            let h = CreateWindowExW(
                output | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("Samewave Island · 悬浮单元"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner,
                null_mut(),
                module,
                null(),
            );
            if h.is_null() {
                let err = std::io::Error::last_os_error();
                UnregisterClassW(CLASS, module);
                return Err(err.to_string());
            }
            for (attr, value) in [(2, 1_u32), (33, 1_u32), (34, 0xffff_fffe_u32)] {
                DwmSetWindowAttribute(h, attr, (&value as *const u32).cast(), 4);
            }
            Ok(Self(h))
        }
    }
}

pub(super) struct Popup {
    // Release the composition target before the window. Never attach a
    // transport, timer, independent app state or nested message loop here.
    surface: Surface,
    handle: Handle,
}

impl Popup {
    pub(super) fn hardware_frames(&self) -> usize {
        self.surface.device.as_ref().map_or(0, |d| d.body_frames)
    }

    pub fn hide(&self) {
        unsafe {
            if IsWindowVisible(self.handle.0) != 0 {
                ShowWindow(self.handle.0, SW_HIDE);
            }
        }
    }

    fn move_to(&mut self, plan: Plan) -> Result<(), String> {
        let changed = (self.surface.plan.w, self.surface.plan.h) != (plan.w, plan.h);
        if changed {
            self.surface.polygons.clear();
            if !self.surface.hardware() {
                self.surface.init_bitmap(plan)?;
            }
        }
        if self.surface.plan != plan && self.surface.hardware() {
            // CPU upload supplies its own position. Do not resize the
            // swap chain on pointer moves or touch the stable main HWND.
            let ok = unsafe {
                SetWindowPos(
                    self.handle.0,
                    null_mut(),
                    plan.x,
                    plan.y,
                    plan.w,
                    plan.h,
                    SWP_NOACTIVATE
                        | SWP_NOZORDER
                        | SWP_NOOWNERZORDER
                        | if changed { 0 } else { SWP_NOSIZE },
                )
            };
            if ok == 0 {
                return Err("Cannot position floating unit".into());
            }
        }
        self.surface.plan = plan;
        Ok(())
    }
}

impl Surface {
    pub(super) fn show_companion(
        &mut self,
        h: HWND,
        env: &Env,
        target: &mut Companion,
    ) -> Result<(), String> {
        let pixmap = target
            .frame
            .pixmap
            .as_ref()
            .ok_or("Missing floating unit")?;
        let (width, height) = (pixmap.width(), pixmap.height());
        if self.companion.is_none() {
            let handle = Handle::create(h, self.hardware())?;
            let mut child = Surface {
                choice: self.choice,
                ..Default::default()
            };
            if let Some(device) = &self.device {
                match device.companion(handle.0) {
                    Ok(renderer) => child.device = Some(renderer),
                    Err(e) => {
                        child.fallback(handle.0, e.clone())?;
                        self.fallback(h, e)?;
                    }
                }
            }
            self.companion = Some(Box::new(Popup {
                surface: child,
                handle,
            }));
        }
        let child = self.companion.as_mut().ok_or("Missing floating target")?;
        let simulate = self.simulate_pill_loss && child.hardware_frames() != 0;
        if (self.device.is_none() || simulate) && child.surface.hardware() {
            child.surface.fallback(
                child.handle.0,
                windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED.into(),
            )?;
        }
        child.move_to(Plan {
            x: self.plan.x + target.origin.0,
            y: self.plan.y + target.origin.1,
            w: width as i32,
            h: height as i32,
            scale: env.scale,
        })?;
        let child_env = Env {
            width,
            height,
            ..*env
        };
        child
            .surface
            .upload(child.handle.0, &child_env, &mut target.frame)?;
        if let Some(failure) = child.surface.failure.filter(|_| self.device.is_some()) {
            self.fallback(h, windows::core::HRESULT(failure as i32).into())?;
        }
        Ok(())
    }
}
