//! Hardware and software share the HWND, HRGN and non-activating shadow.
//! Only changes to monitor metrics may move or resize the main HWND.
use super::*;
use windows_sys::Win32::Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*};

mod companion;

#[derive(Default, Clone, Copy, Debug, PartialEq)]
struct Plan {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: f64,
}

/// The bounded pill shadow is shared by the live layer and the offline
/// interaction replay. Its origin is in physical main-client pixels.
pub(crate) fn pill_plan(scale: f64, mut shadow: Shadow) -> ((i32, i32), (i32, i32), Shadow) {
    let width = (152. * scale).ceil() as i32;
    let origin = (
        (shadow.shift * scale - f64::from(width) * 0.5).round() as i32,
        ((shadow.top - 48.) * scale).round() as i32,
    );
    shadow.top = 48.;
    shadow.shift = 0.;
    (origin, (width, (104. * scale).ceil() as i32), shadow)
}

fn plan(width: i32, top: i32, available_height: f64, scale: f64) -> Result<Plan, String> {
    let tokens: serde_json::Value =
        serde_json::from_str(include_str!("../../../src/clinical/tokens.json"))
            .map_err(|e| e.to_string())?;
    let n = |path| {
        tokens
            .pointer(path)
            .and_then(|n| n.as_f64())
            .ok_or("Missing geometry token")
    };
    let pad = (n("/geometry/pixelBoundaryTolerance")? + n("/material/rimWidth")? * scale / 2. + 1.)
        .ceil();
    let expanded = n("/geometry/expanded/preferredMaxWidth")?;
    let max_w = 2. * (n("/geometry/earRadius")? + 44.)
        + expanded
        + (expanded - 96.) * n("/motion/budgets/expand")?;
    let max_h = 480_f64
        .min(available_height * 0.6)
        .max((available_height - 16.).clamp(120., 580.))
        + 38.;
    let w = width.min((max_w * scale + 2. * pad).ceil() as i32);
    Ok(Plan {
        x: (width - w) / 2,
        y: top,
        w,
        h: (max_h * scale + pad).ceil() as i32,
        scale,
    })
}

struct Dib {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    size: SIZE,
}

impl Dib {
    fn new(w: i32, h: i32) -> Result<Self, String> {
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err("Invalid native bitmap size".into());
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as _,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        // SAFETY: a partially initialized DIB is cleaned up by Drop on every failure.
        unsafe {
            let mut dib = Self {
                dc: CreateCompatibleDC(null_mut()),
                bitmap: null_mut(),
                old: null_mut(),
                bits: null_mut(),
                size: SIZE { cx: w, cy: h },
            };
            if dib.dc.is_null() {
                return Err("Cannot allocate native drawing context".into());
            }
            let mut bits = null_mut();
            dib.bitmap = CreateDIBSection(dib.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if dib.bitmap.is_null() || bits.is_null() {
                return Err("Cannot allocate native bitmap".into());
            }
            dib.bits = bits.cast();
            dib.old = SelectObject(dib.dc, dib.bitmap);
            if dib.old.is_null() {
                return Err("Cannot select native bitmap".into());
            }
            Ok(dib)
        }
    }

    fn pixels(&mut self) -> &mut [u32] {
        // SAFETY: BI_RGB with 32 bits has a naturally DWORD-aligned stride.
        // Both dimensions were checked at creation and cannot change.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.size.cx * self.size.cy) as usize) }
    }

    fn upload(&self, h: HWND, position: &POINT) -> Result<(), String> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        let ok = unsafe {
            UpdateLayeredWindow(
                h,
                null_mut(),
                position,
                &self.size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        if ok == 0 {
            return Err(format!(
                "Native layer update: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_null() {
                SelectObject(self.dc, self.old);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
        }
    }
}

struct Region(HRGN);

impl Drop for Region {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

impl Region {
    fn empty() -> Result<Self, String> {
        let r = unsafe { CreateRectRgn(0, 0, 0, 0) };
        if r.is_null() {
            return Err("Cannot allocate native outline".into());
        }
        Ok(Self(r))
    }

    fn install(self, h: HWND) -> Result<(), String> {
        if unsafe { SetWindowRgn(h, self.0, 0) } == 0 {
            return Err("Cannot install native outline".into());
        }
        std::mem::forget(self); // Only success transfers HRGN ownership to Windows.
        Ok(())
    }

    /// Stage previous ∪ next before painting; return any required shrink to
    /// apply immediately after painting. No future callback can install a stale
    /// region: handing off, uploading and committing are synchronous UI work.
    fn prepare(h: HWND, points: &[Vec<[f64; 2]>], scale: f64) -> Result<Option<Self>, String> {
        // The two retracting liquid tips are separate contours. Their
        // gap must stay transparent to both pixels and pointer input.
        if !(1..=4).contains(&points.len()) {
            return Err("Invalid island silhouette".into());
        }
        let next = Self::empty()?;
        for path in points {
            if !(3..=512).contains(&path.len())
                || path
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite() || v.abs() > 8192.)
            {
                return Err("Invalid island path".into());
            }
            // The 2 px fringe is physical at every DPI. The exact same input
            // points go to the path renderer and the original region kernel.
            unsafe {
                clinical_region::add_dilated(next.0, path, 0., scale, 2)?;
            }
        }
        let old = Self::empty()?;
        unsafe {
            if GetWindowRgn(h, old.0) > 0 {
                if EqualRgn(old.0, next.0) != 0 {
                    return Ok(None);
                }
                let union = Self::empty()?;
                if CombineRgn(union.0, old.0, next.0, RGN_OR) == 0 {
                    return Err("Cannot combine native outlines".into());
                }
                if EqualRgn(union.0, next.0) == 0 {
                    if EqualRgn(union.0, old.0) == 0 {
                        union.install(h)?;
                    }
                    return Ok(Some(next));
                }
            }
        }
        next.install(h)?;
        Ok(None)
    }
}

/// Only the final frame needs an exact floating-point key. A near-final
/// spring sample can round to the same pixel dimensions while producing
/// different shadow alpha, and cannot stand in for the resting silhouette.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ShadowKey {
    Moving([i32; 6]),
    Settled(Shadow),
}
impl ShadowKey {
    fn new(s: Shadow, scale: f64) -> Self {
        if s.settled {
            return Self::Settled(s);
        }
        Self::Moving([
            (s.width * scale).round() as i32,
            (s.height * scale).round() as i32,
            (s.radius * scale).round() as i32,
            (s.top * scale).round() as i32,
            (s.alpha * 255.).round() as i32,
            (s.shift * scale).round() as i32,
        ])
    }
}

struct ShadowLayer {
    window: HWND,
    dib: Dib,
    signature: Option<ShadowKey>,
    position: Option<(i32, i32)>,
    margin: i32,
}

impl ShadowLayer {
    fn new(plan: Plan) -> Result<Self, String> {
        let margin = (48. * plan.scale).ceil() as i32;
        let dib = Dib::new(plan.w + 2 * margin, plan.h + margin)?;
        let window = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("STATIC"),
                w!("Samewave Island Shadow"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if window.is_null() {
            return Err("Cannot create native shadow".into());
        }
        Ok(Self {
            window,
            dib,
            signature: None,
            position: None,
            margin,
        })
    }

    fn draw(&mut self, island: HWND, plan: Plan, s: Shadow) -> Result<(), String> {
        let scale = plan.scale;
        let shift = (s.shift * scale).round() as i32;
        let position = (plan.x - self.margin + shift, plan.y);
        let signature = ShadowKey::new(s, scale);
        if self.signature != Some(signature) {
            let spec = shadow_raster::ShadowSpec {
                canvas_width: self.dib.size.cx as usize,
                canvas_height: self.dib.size.cy as usize,
                scale,
                width: s.width,
                height: s.height,
                radius: s.radius,
                top: s.top,
                alpha: s.alpha,
            };
            shadow_raster::render(self.dib.pixels(), &spec)?;
            self.dib.upload(
                self.window,
                &POINT {
                    x: position.0,
                    y: position.1,
                },
            )?;
            self.signature = Some(signature);
            self.position = Some(position);
        }
        unsafe {
            let moved = self.position != Some(position);
            if moved
                || IsWindowVisible(self.window) == 0
                || GetWindow(self.window, GW_HWNDPREV) != island
            {
                if SetWindowPos(
                    self.window,
                    island,
                    position.0,
                    position.1,
                    0,
                    0,
                    SWP_NOACTIVATE
                        | SWP_NOSIZE
                        | SWP_SHOWWINDOW
                        | if moved { 0 } else { SWP_NOMOVE },
                ) == 0
                {
                    return Err("Cannot position shadow".into());
                }
                self.position = Some(position);
            }
        }
        Ok(())
    }
}

impl Drop for ShadowLayer {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Choice {
    Auto,
    #[default]
    Cpu,
    Gpu,
}

impl Choice {
    pub fn from_args(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut chosen = None;
        for arg in args {
            if let Some(value) = arg.strip_prefix("--renderer=") {
                if chosen.is_some() {
                    return Err("Duplicate --renderer".into());
                }
                chosen = Some(match value {
                    "auto" => Self::Auto,
                    "cpu" => Self::Cpu,
                    "gpu" => Self::Gpu,
                    _ => return Err("Expected --renderer=auto, cpu or gpu".into()),
                });
            }
        }
        Ok(chosen.unwrap_or_default())
    }
}

#[derive(Default)]
pub(super) struct Surface {
    companion: Option<Box<companion::Popup>>,
    pill_shadow: Option<ShadowLayer>,
    plan: Plan,
    choice: Choice,
    device: Option<crate::gpu::Window>,
    failure: Option<u32>,
    qa: bool,
    simulate_loss: bool,
    simulate_pill_loss: bool,
    simulate_host_loss: bool,
    dib: Option<Dib>,
    shadow: Option<ShadowLayer>,
    polygons: Vec<Vec<[f64; 2]>>,
    written_pixels: usize,
}

// Preserve the fixed HWND and full-size DIB. Transparent rows untouched
// since the last upload need no swizzling. Always erase a shrinking tail
// before publishing, including when a reader was revoked.
fn write_pixels(dst: &mut [u32], written: &mut usize, pixmap: &tiny_skia::Pixmap) {
    let count = pixmap.pixels().len();
    for (out, rgba) in dst[..count]
        .iter_mut()
        .zip(pixmap.data().as_chunks::<4>().0)
    {
        *out = u32::from_le_bytes([rgba[2], rgba[1], rgba[0], rgba[3]]);
    }
    if count < *written {
        dst[count..*written].fill(0);
    }
    *written = count;
}

impl Surface {
    pub fn new(h: HWND, choice: Choice) -> Result<Self, String> {
        let qa = std::env::args().any(|a| a == "--qa-native");
        let mut surface = Self {
            choice,
            qa,
            simulate_loss: qa && std::env::args().any(|a| a == "--qa-device-loss"),
            simulate_pill_loss: qa && std::env::args().any(|a| a == "--qa-pill-loss"),
            simulate_host_loss: qa && std::env::args().any(|a| a == "--qa-host-loss"),
            ..Default::default()
        };
        if choice != Choice::Cpu {
            let init = if qa && std::env::args().any(|a| a == "--qa-no-device") {
                Err(windows::Win32::Graphics::Dxgi::DXGI_ERROR_UNSUPPORTED.into())
            } else {
                crate::gpu::Window::new(h)
            };
            match init {
                Ok(device) => surface.device = Some(device),
                Err(error) => surface.fallback(h, error)?,
            }
        }
        Ok(surface)
    }

    pub fn hardware(&self) -> bool {
        self.device.is_some()
    }
    pub fn fell_back(&self) -> bool {
        self.failure.is_some()
    }

    pub fn diagnostics(&self, wake: &Wake) {
        if !self.qa {
            return;
        }
        if let Some(child) = &self.companion {
            let frames = child.hardware_frames();
            if frames != 0 {
                wake.diagnostic("Samewave.QA.PillGpuiFrames", frames);
            }
        }
        if let Some(device) = &self.device {
            wake.diagnostic("Samewave.QA.GpuFrames", device.frames);
            wake.diagnostic("Samewave.QA.GpuiFrames", device.body_frames);
            wake.diagnostic("Samewave.QA.FilterFrames", device.filters);
            wake.diagnostic("Samewave.QA.Renderer", 1);
        } else if let Some(reason) = self.failure {
            wake.diagnostic("Samewave.QA.GpuFailure", reason as usize);
            wake.diagnostic("Samewave.QA.Renderer", 3);
        } else {
            wake.diagnostic("Samewave.QA.Renderer", 2);
        }
    }

    fn fallback(&mut self, h: HWND, error: windows::core::Error) -> Result<(), String> {
        if self.choice == Choice::Gpu {
            return Err(format!("Required hardware renderer failed: {error}"));
        }
        self.failure = Some(error.code().0 as u32);
        self.device = None;
        // SAFETY: this is the UI thread's own popup. Keep the same window,
        // region, topmost ordering, activation rules and display affinity.
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
            // NOREDIRECTIONBITMAP is creation-only. Removing it through
            // SetWindowLongPtr returns ERROR_INVALID_PARAMETER, even when
            // Windows has already applied the other requested style bits.
            let output = style | WS_EX_LAYERED;
            if SetWindowLongPtrW(h, GWL_EXSTYLE, output as isize) == 0
                || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 != output
                || SetWindowPos(
                    h,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                ) == 0
            {
                return Err("Cannot switch island to the layered window".into());
            }
        }
        if self.plan.w > 0 {
            self.init_bitmap(self.plan)?;
        }
        Ok(())
    }

    fn init_bitmap(&mut self, target: Plan) -> Result<(), String> {
        self.dib = Some(Dib::new(target.w, target.h)?);
        self.written_pixels = (target.w * target.h) as usize;
        Ok(())
    }

    pub fn dock(&mut self, h: HWND, env: &mut Env) -> Result<(), String> {
        unsafe {
            let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as _,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                return Err("Primary monitor unavailable".into());
            }
            let mut dpi = 0;
            let mut y_dpi = 0;
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut y_dpi) < 0 || dpi == 0 {
                dpi = GetDpiForWindow(h);
            }
            if dpi == 0 {
                return Err("No DPI for island".into());
            }
            let scale = dpi as f64 / 96.;
            let width = info.rcMonitor.right - info.rcMonitor.left;
            let top = info.rcMonitor.top.max(info.rcWork.top);
            env.top_reserved = top > info.rcMonitor.top;
            let mut mode = DEVMODEW {
                dmSize: size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            env.refresh_hz = if EnumDisplaySettingsW(null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
            {
                mode.dmDisplayFrequency
            } else {
                0
            };
            env.available = width as f64 / scale;
            env.available_height = (info.rcWork.bottom - top).max(1) as f64 / scale;
            let mut target = plan(width, top, env.available_height, scale)?;
            target.x += info.rcMonitor.left;
            env.work = Some((
                (info.rcWork.left - target.x) as f64 / scale,
                (info.rcWork.right - target.x) as f64 / scale,
            ));
            let mut rect = RECT::default();
            if GetWindowRect(h, &mut rect) == 0 {
                return Err("Cannot measure island".into());
            }
            if (
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
            ) != (target.x, target.y, target.w, target.h)
                && SetWindowPos(
                    h,
                    HWND_TOPMOST,
                    target.x,
                    target.y,
                    target.w,
                    target.h,
                    SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                ) == 0
            {
                return Err("Cannot dock island".into());
            }
            if GetClientRect(h, &mut rect) == 0 {
                return Err("Cannot measure island client".into());
            }
            target.w = rect.right - rect.left;
            target.h = rect.bottom - rect.top;
            env.width = target.w as u32;
            env.height = target.h as u32;
            env.scale = scale;
            if self.plan != target {
                if !self.hardware() {
                    self.init_bitmap(target)?;
                }
                self.shadow = None;
                self.pill_shadow = None;
                self.polygons.clear();
                self.plan = target;
                // Disable non-client rendering, rounded corners and border.
                // The latter two are optional attributes on older Windows.
                for (attr, value) in [(2, 1_u32), (33, 1_u32), (34, 0xffff_fffe_u32)] {
                    DwmSetWindowAttribute(h, attr, (&value as *const u32).cast(), 4);
                }
            }
        }
        Ok(())
    }

    pub fn present(&mut self, h: HWND, env: &Env, frame: &mut Frame) -> Result<(), String> {
        let mut outside = frame.companion.take().filter(|_| frame.pixmap.is_some());
        if let Some(target) = outside.as_deref_mut() {
            self.show_companion(h, env, target)?;
        }
        let was_hardware = self.hardware();
        self.upload(h, env, frame)?;
        // Either target can be the first to report device removal. Retry
        // both during this handoff, even when a paused clock has no wake.
        if was_hardware && !self.hardware() {
            if let Some(target) = outside.as_deref_mut() {
                self.show_companion(h, env, target)?;
            } else {
                self.companion = None;
            }
        }
        if let Some(shadow) = frame.pill_shadow.filter(|_| frame.pixmap.is_some()) {
            // Use a bounded, click-through layer below both interactive
            // windows. Once its shape is stable a drag only moves it.
            let scale = self.plan.scale;
            let ((x, y), (w, h_px), shadow) = pill_plan(scale, shadow);
            let local = Plan {
                x: self.plan.x + x,
                y: self.plan.y + y,
                w,
                h: h_px,
                scale,
            };
            let after = self
                .shadow
                .as_ref()
                .filter(|s| unsafe { IsWindowVisible(s.window) != 0 })
                .map_or(h, |s| s.window);
            if self.pill_shadow.is_none() {
                self.pill_shadow = ShadowLayer::new(local).ok();
            }
            if let Some(layer) = &mut self.pill_shadow {
                if layer.draw(after, local, shadow).is_err() {
                    self.pill_shadow = None;
                }
            }
        } else {
            self.pill_shadow = None;
        }
        if !frame.separate {
            self.companion = None;
        } else if let Some(child) = self.companion.as_mut() {
            if outside.is_none() {
                child.hide();
            }
        }
        Ok(())
    }

    fn upload(&mut self, h: HWND, env: &Env, frame: &mut Frame) -> Result<(), String> {
        let visible = unsafe { IsWindowVisible(h) != 0 };
        let Some(pixmap) = &frame.pixmap else {
            if visible {
                unsafe {
                    ShowWindow(h, SW_HIDE);
                }
            }
            if let Some(device) = &mut self.device {
                if let Err(e) = device.hide() {
                    self.fallback(h, e)?;
                }
            }
            if let Some(dib) = &mut self.dib {
                if self.written_pixels > 0 {
                    dib.pixels().fill(0);
                    self.written_pixels = 0;
                    dib.upload(
                        h,
                        &POINT {
                            x: self.plan.x,
                            y: self.plan.y,
                        },
                    )?;
                }
            }
            self.polygons.clear();
            self.hide_shadow();
            return Ok(());
        };
        if pixmap.width() != env.width
            || pixmap.height() > env.height
            || (self.plan.w as u32, self.plan.h as u32) != (env.width, env.height)
        {
            return Err("Renderer and native canvas sizes differ".into());
        }
        let commit = if frame.polygons != self.polygons {
            Region::prepare(h, &frame.polygons, env.scale)?
        } else {
            None
        };
        if let Some(device) = &mut self.device {
            let after_pill = self.simulate_host_loss
                && self
                    .companion
                    .as_ref()
                    .is_some_and(|c| c.hardware_frames() >= 2);
            let outcome = if after_pill
                || (self.simulate_loss && device.frames > 0 && frame.panel.is_some())
            {
                Err(windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_REMOVED.into())
            } else {
                device.present((env.width, env.height), frame)
            };
            if let Err(error) = outcome {
                self.fallback(h, error)?;
            }
        }
        if !self.hardware() {
            frame.finish_cpu();
            let dib = self.dib.as_mut().ok_or("Undocked island")?;
            let image = frame.pixmap.as_ref().ok_or("Missing frame pixels")?;
            write_pixels(dib.pixels(), &mut self.written_pixels, image);
            dib.upload(
                h,
                &POINT {
                    x: self.plan.x,
                    y: self.plan.y,
                },
            )?;
        }
        if let Some(region) = commit {
            region.install(h)?;
        }
        self.polygons.clone_from(&frame.polygons);
        if !visible {
            unsafe {
                ShowWindow(h, SW_SHOWNOACTIVATE);
                RedrawWindow(
                    h,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_FRAME | RDW_UPDATENOW,
                );
            }
        }
        if let Some(shadow) = frame.shadow.filter(|s| s.alpha > 0.001) {
            if self.shadow.is_none() {
                self.shadow = ShadowLayer::new(self.plan).ok();
            }
            if let Some(layer) = &mut self.shadow {
                if layer.draw(h, self.plan, shadow).is_err() {
                    self.shadow = None;
                }
            }
        } else {
            self.hide_shadow();
        }
        Ok(())
    }

    fn hide_shadow(&self) {
        if let Some(layer) = &self.shadow {
            unsafe {
                if IsWindowVisible(layer.window) != 0 {
                    ShowWindow(layer.window, SW_HIDE);
                }
            }
        }
    }

    /// Sample only the bounded area below the shadow. No desktop pixels leave
    /// this synchronous call or survive as retained bitmap state.
    pub fn dark(&self, env: &Env) -> Option<bool> {
        let p = self.plan;
        let height = self
            .polygons
            .first()?
            .iter()
            .map(|pt| pt[1])
            .fold(0., f64::max);
        if !(24.0..=622.0).contains(&height) {
            return None;
        }
        let w = (160. * env.scale).ceil() as i32;
        let h = (60. * env.scale).ceil() as i32;
        if w > 1280 || h > 480 {
            return None;
        }
        let mut dib = Dib::new(w, h).ok()?;
        unsafe {
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return None;
            }
            let ok = BitBlt(
                dib.dc,
                0,
                0,
                w,
                h,
                screen,
                p.x + p.w / 2 - w / 2,
                p.y + ((height + 48.) * env.scale).round() as i32,
                SRCCOPY,
            );
            GdiFlush();
            ReleaseDC(null_mut(), screen);
            if ok == 0 {
                return None;
            }
        }
        let linear: [f64; 256] = std::array::from_fn(|i| {
            let x = i as f64 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        });
        let sum: f64 = dib
            .pixels()
            .iter()
            .map(|&c| {
                0.2126 * linear[((c >> 16) & 255) as usize]
                    + 0.7152 * linear[((c >> 8) & 255) as usize]
                    + 0.0722 * linear[(c & 255) as usize]
            })
            .sum();
        Some(sum / ((w * h) as f64) < 0.15)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn final_shadow_cannot_reuse_a_fractional_spring_sample() {
        let final_shape = Shadow {
            width: 372.,
            height: 168.,
            radius: 40.,
            alpha: 1.,
            settled: true,
            ..Default::default()
        };
        let a = Shadow {
            width: 372.08,
            height: 167.91,
            settled: false,
            ..final_shape
        };
        let b = Shadow { width: 372.02, ..a };
        for scale in [1., 1.25, 1.5, 2., 2.25] {
            assert_eq!(ShadowKey::new(a, scale), ShadowKey::new(b, scale));
            assert_ne!(ShadowKey::new(b, scale), ShadowKey::new(final_shape, scale));
            assert_ne!(
                ShadowKey::new(Shadow { settled: true, ..a }, scale),
                ShadowKey::new(final_shape, scale)
            );
        }
    }

    #[test]
    fn resident_uses_cpu_unless_another_renderer_is_requested() {
        let parse = |args: &[&str]| Choice::from_args(args.iter().map(|s| (*s).to_owned()));
        assert_eq!(parse(&[]), Ok(Choice::Cpu));
        assert_eq!(parse(&["--renderer=auto"]), Ok(Choice::Auto));
        assert_eq!(parse(&["--qa-native", "--renderer=cpu"]), Ok(Choice::Cpu));
        assert_eq!(parse(&["--renderer=gpu"]), Ok(Choice::Gpu));
        assert!(parse(&["--renderer=cpu", "--renderer=auto"]).is_err());
        assert!(parse(&["--renderer=warp"]).is_err());
    }

    #[test]
    fn retained_buffer_is_transparent_below_each_new_raster() {
        let mut dst = vec![0xdeadbeef; 19 * 42];
        let mut written = dst.len();
        for rows in [5, 42, 7, 6, 23, 1] {
            let mut raster = tiny_skia::Pixmap::new(19, rows).unwrap();
            raster.fill(tiny_skia::Color::from_rgba8(12, 34, 56, 255));
            write_pixels(&mut dst, &mut written, &raster);
            assert_eq!(written, 19 * rows as usize);
            assert!(dst[..written].iter().all(|v| *v == 0xff0c2238));
            assert!(dst[written..].iter().all(|v| *v == 0));
        }
    }

    #[test]
    fn canvas_matches_reference_reservation_and_is_centered() {
        let p = plan(1920, 0, 1080., 1.).unwrap();
        assert_eq!((p.x, p.y, p.w, p.h), (608, 0, 704, 622));
        for scale in [1., 1.25, 1.5, 1.75, 2., 2.25] {
            let p = plan(2560, 36, 1404. / scale, scale).unwrap();
            assert_eq!(p.y, 36);
            assert!((2560 - p.w - 2 * p.x).abs() <= 1);
            assert!((p.w as f64) >= 695.84 * scale + 8.);
        }
    }
}
