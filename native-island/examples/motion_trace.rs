//! Separate Windows QA observer. The caller creates an opaque synthetic plate,
//! starts a fresh app on an isolated synthetic source, and owns both HWNDs.
//! Only the small verified strip over that plate is copied to system RAM.
//! No screenshot, pixel value, external window name or PID is persisted.
use serde_json::json;
use std::{
    io::Write,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows::{
    core::Interface,
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Guard {
    island: HWND,
    app_pid: u32,
    plate: HWND,
    host_pid: u32,
    crop: RECT,
}

fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, &mut pid);
    }
    pid
}

fn rect(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    (unsafe { GetWindowRect(h, &mut r) } != 0).then_some(r)
}

impl Guard {
    fn allowed(&self) -> bool {
        if owner(self.island) != self.app_pid || owner(self.plate) != self.host_pid {
            return false;
        }
        let c = &self.crop;
        let Some(plate) = rect(self.plate) else {
            return false;
        };
        if plate.left > c.left
            || plate.right < c.right
            || plate.top > c.top
            || plate.bottom < c.bottom
        {
            return false;
        }
        let Some(island) = rect(self.island) else {
            return false;
        };
        if island.top != c.top || (island.left + island.right) / 2 != (c.left + c.right) / 2 {
            return false;
        }
        // The crop must be wholly backed by our opaque topmost plate.
        // Fail closed on overlap, window destruction or an unexpected Z order.
        unsafe {
            if IsWindowVisible(self.island) == 0
                || IsWindowVisible(self.plate) == 0
                || (GetWindowLongW(self.plate, GWL_EXSTYLE) as u32 & WS_EX_LAYERED) != 0
            {
                return false;
            }
            let mut cursor = GetTopWindow(null_mut());
            let mut found = false;
            for _ in 0..256 {
                if cursor.is_null() {
                    break;
                }
                if cursor == self.plate {
                    return found;
                }
                if cursor == self.island {
                    found = true
                } else if owner(cursor) == self.app_pid
                    && (GetWindowLongW(cursor, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT) != 0
                {
                } else if IsWindowVisible(cursor) != 0 {
                    let Some(r) = rect(cursor) else { return false };
                    if r.left < c.right && r.right > c.left && r.top < c.bottom && r.bottom > c.top
                    {
                        return false;
                    }
                }
                cursor = GetWindow(cursor, GW_HWNDNEXT);
            }
        }
        false
    }
}

// Performance counter units are shared with LastPresentTime. The probe
// is a developer example, never linked into the island or its startup.
#[link(name = "kernel32")]
extern "system" {
    fn QueryPerformanceFrequency(value: *mut i64) -> i32;
    fn QueryPerformanceCounter(value: *mut i64) -> i32;
}

struct Monitor {
    stream: IDXGIOutputDuplication,
    context: ID3D11DeviceContext,
    row: ID3D11Texture2D,
    source: D3D11_BOX,
    width: usize,
    height: usize,
    stripe: usize,
    previous: Vec<u8>,
}

struct Acquired<'a>(&'a IDXGIOutputDuplication);

impl Drop for Acquired<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.ReleaseFrame();
        }
    }
}

impl Monitor {
    fn new(guard: &Guard, dpi: u32) -> Result<Self> {
        let mut device = None;
        let mut context = None;
        let r = guard.crop;
        let w = (r.right - r.left) as u32;
        let h = (r.bottom - r.top) as u32;
        // SAFETY: this observer supports exactly one unrotated primary
        // monitor. Reject different output sizes before copying any pixel.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_0]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or("No hardware")?;
            let output: IDXGIOutput1 = device
                .cast::<IDXGIDevice>()?
                .GetAdapter()?
                .EnumOutputs(0)?
                .cast()?;
            let stream = output.DuplicateOutput(&device)?;
            let desc = stream.GetDesc();
            if GetSystemMetrics(SM_CMONITORS) != 1
                || desc.Rotation != DXGI_MODE_ROTATION_IDENTITY
                || desc.ModeDesc.Width != GetSystemMetrics(SM_CXSCREEN) as u32
                || desc.ModeDesc.Height != GetSystemMetrics(SM_CYSCREEN) as u32
                || desc.ModeDesc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                || r.left < 0
                || r.right > desc.ModeDesc.Width as i32
                || r.top != 0
                || r.bottom > desc.ModeDesc.Height as i32
            {
                return Err("Requires one unrotated primary BGRA8 monitor".into());
            }
            let mut row = None;
            device.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Width: w,
                    Height: h,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: desc.ModeDesc.Format,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_STAGING,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..Default::default()
                },
                None,
                Some(&mut row),
            )?;
            Ok(Self {
                stream,
                context: context.ok_or("No context")?,
                row: row.ok_or("No scratch texture")?,
                source: D3D11_BOX {
                    left: r.left as u32,
                    right: r.right as u32,
                    bottom: h,
                    back: 1,
                    ..Default::default()
                },
                width: w as usize,
                height: h as usize,
                stripe: ((5 * dpi + 48) / 96) as usize,
                previous: vec![0; (w * h * 4) as usize],
            })
        }
    }

    fn next(&mut self, guard: &Guard) -> Result<Option<(i64, u32, usize, bool)>> {
        let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
        let mut desktop = None;
        // SAFETY: one acquired frame, scoped to this call. Only our
        // bounded rectangle is transferred. Reject a changed Z-order
        // before the copy and again before using the observation.
        unsafe {
            match self.stream.AcquireNextFrame(50, &mut info, &mut desktop) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                Err(e) => return Err(e.into()),
                Ok(()) => {}
            }
            let _lease = Acquired(&self.stream);
            if info.LastPresentTime == 0 {
                return Ok(None);
            }
            if !guard.allowed() {
                return Err("Owned crop obstructed".into());
            }
            let surface: ID3D11Texture2D = desktop.ok_or("Unavailable desktop")?.cast()?;
            self.context.CopySubresourceRegion(
                &self.row,
                0,
                0,
                0,
                0,
                &surface,
                0,
                Some(&self.source),
            );
            let mut data = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.row, 0, D3D11_MAP_READ, 0, Some(&mut data))?;
            let mut changed = false;
            let mut span = 0;
            let width = 4 * self.width;
            let valid = !data.pData.is_null() && data.RowPitch as usize >= width;
            if valid {
                for y in 0..self.height {
                    let src = data.pData.cast::<u8>().add(y * data.RowPitch as usize);
                    let pixels = std::slice::from_raw_parts(src, width);
                    let last = &mut self.previous[width * y..width * (y + 1)];
                    if pixels != last {
                        changed = true;
                        last.copy_from_slice(pixels)
                    }
                    if y == self.stripe {
                        span = pixels
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .filter(|p| p[0] < 60 && p[1] < 60 && p[2] < 60)
                            .count();
                    }
                }
            }
            self.context.Unmap(&self.row, 0);
            if !valid || !guard.allowed() {
                return Err("Invalid or obstructed frame".into());
            }
            Ok(Some((
                info.LastPresentTime,
                info.AccumulatedFrames,
                span,
                changed,
            )))
        }
    }
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 4 {
        return Err("Use the owned Python motion benchmark".into());
    }
    let island = args[0].parse::<usize>()? as HWND;
    let plate = args[2].parse::<usize>()? as HWND;
    let mut rate = 0;
    let dpi = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if QueryPerformanceFrequency(&mut rate) == 0 || rate <= 0 {
            return Err("No QPC clock".into());
        }
        let mut title = [0u16; 64];
        let len = GetWindowTextW(plate, title.as_mut_ptr(), title.len() as i32);
        if String::from_utf16_lossy(&title[..len as usize]) != "Samewave synthetic motion witness" {
            return Err("Unexpected backing plate".into());
        }
        GetDpiForWindow(island)
    };
    if !(96..=288).contains(&dpi) {
        return Err("Unsupported monitor DPI".into());
    }
    let dip = |n: i32| (n * dpi as i32 + 48) / 96;
    let mid = unsafe { GetSystemMetrics(SM_CXSCREEN) } / 2;
    let guard = Guard {
        island,
        app_pid: args[1].parse()?,
        plate,
        host_pid: args[3].parse()?,
        crop: RECT {
            left: mid - dip(218),
            top: 0,
            right: mid + dip(218),
            bottom: dip(192),
        },
    };
    if !guard.allowed() {
        return Err("Initial plate or ownership mismatch".into());
    }
    let mut monitor = Monitor::new(&guard, dpi)?;
    let now = Instant::now();
    let initial = loop {
        if now.elapsed() > Duration::from_secs(2) {
            return Err("No initial desktop presentation".into());
        }
        if let Some((_, _, span, _)) = monitor.next(&guard)? {
            break span;
        }
    };
    let mut start = 0;
    let mut rows = Vec::new();
    let mut merged = 0;
    let mut observed = 0;
    let mut final_width = initial;
    unsafe {
        if QueryPerformanceCounter(&mut start) == 0 {
            return Err("No QPC".into());
        }
    }
    println!("READY {initial}");
    std::io::stdout().flush()?;
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_millis(1280) {
        if let Some((qpc, count, span, changed)) = monitor.next(&guard)? {
            if qpc < start {
                continue;
            }
            observed += 1;
            merged += count.saturating_sub(1);
            final_width = span;
            if changed {
                let micros = ((qpc - start) as f64 * 1e6 / rate as f64).round() as u64;
                rows.push([micros, span as u64, count as u64]);
            }
        }
    }
    println!(
        "{}",
        json!({"initial":initial,"final":final_width,"dpi":dpi,
        "desktopUpdates":observed,"mergedUpdates":merged,"changesUsWidthAccumulated":rows,
        "qpc":start,"frequency":rate})
    );
    Ok(())
}
