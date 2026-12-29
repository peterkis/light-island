//! Optional interactive check. Never send keys through an overlay or to an
//! unrelated foreground application. Do not move the pointer or use the clipboard.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub(super) fn idle() -> Result<()> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // Do not start interactive automation while the desktop is in use.
    let start = Instant::now();
    loop {
        // Starting the check from a terminal is itself input.
        unsafe {
            ensure!(GetLastInputInfo(&mut info) != 0, "idle state unavailable");
            if GetTickCount().wrapping_sub(info.dwTime) >= 60000 {
                return Ok(());
            }
        }
        ensure!(
            start.elapsed() < Duration::from_secs(80),
            "need an idle desktop for interactive smoke"
        );
        sleep(Duration::from_millis(500));
    }
}

fn send(h: HWND, p: &Probe, keys: &[(u16, u16, u32)]) -> Result<()> {
    let events: Vec<_> = keys
        .iter()
        .map(|&(key, scan, flags)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    wScan: scan,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        })
        .collect();
    // SAFETY: foreground, PID, focus and visible hit target are rechecked per batch.
    unsafe {
        ensure!(
            owner(h) == p.pid()
                && exposed(h)
                && GetForegroundWindow() == h
                && tool(h, "Focus") == 1,
            "input target lost"
        );
        ensure!(
            [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN, VK_LBUTTON, VK_RBUTTON]
                .iter()
                .all(|k| GetAsyncKeyState(*k as i32) >= 0),
            "input already in use"
        );
        ensure!(
            SendInput(
                events.len() as u32,
                events.as_ptr(),
                size_of::<INPUT>() as i32
            ) == events.len() as u32,
            "SendInput failed"
        );
    }
    Ok(())
}
/// Exercise the application's message handling independently of the global
/// keyboard and input method. Only address the focused control of our own host.
fn direct(h: HWND, p: &Probe, msg: u32, value: u16) -> Result<()> {
    unsafe {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let tid = GetWindowThreadProcessId(h, null_mut());
        ensure!(
            tid != 0 && GetGUIThreadInfo(tid, &mut info) != 0,
            "missing GUI thread"
        );
        let control = info.hwndFocus;
        ensure!(
            owner(control) == p.pid() && GetAncestor(control, GA_ROOT) == h && owner(h) == p.pid(),
            "foreign input control"
        );
        let scan = if msg == WM_CHAR {
            0
        } else {
            MapVirtualKeyW(value.into(), MAPVK_VK_TO_VSC)
        };
        let flags = if msg == WM_KEYUP { 0xc0000001 } else { 1 };
        ensure!(
            PostMessageW(
                control,
                msg,
                value as usize,
                (flags | (scan << 16)) as isize
            ) != 0
        );
    }
    Ok(())
}
fn press(h: HWND, p: &Probe, key: u16, physical: bool) -> Result<()> {
    if !physical {
        direct(h, p, WM_KEYDOWN, key)?;
        return direct(h, p, WM_KEYUP, key);
    }

    send(h, p, &[(key, 0, 0), (key, 0, KEYEVENTF_KEYUP)])
}
fn type_text(h: HWND, p: &Probe, text: &str, physical: bool) -> Result<()> {
    if !physical {
        return text
            .encode_utf16()
            .try_for_each(|unit| direct(h, p, WM_CHAR, unit));
    }
    let keys: Vec<_> = text
        .encode_utf16()
        .flat_map(|u| {
            [
                (0, u, KEYEVENTF_UNICODE),
                (0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
            ]
        })
        .collect();
    send(h, p, &keys)
}
fn shortcut(h: HWND, p: &Probe, key: u16, physical: bool) -> Result<()> {
    if !physical {
        return post(
            p.h,
            p.app.0.id(),
            WM_HOTKEY,
            if key == VK_Q { 0x532 } else { 0x533 },
        );
    }
    ensure!(p.qa("Hotkeys") == 7, "shortcut unavailable");
    let up = KEYEVENTF_KEYUP;
    send(
        h,
        p,
        &[
            (VK_CONTROL, 0, 0),
            (VK_MENU, 0, 0),
            (key, 0, 0),
            (key, 0, up),
            (VK_MENU, 0, up),
            (VK_CONTROL, 0, up),
        ],
    )
}
pub(super) fn exercise(p: &Probe, ask: HWND, physical: bool) -> Result<bool> {
    sleep(Duration::from_millis(500));
    if (physical && !exposed(ask))
        || unsafe { GetForegroundWindow() } != ask
        || tool(ask, "Focus") != 1
        || p.qa("Hotkeys") != 7
    {
        println!(
            "{}",
            json!({"input":"SKIPPED","exposed":exposed(ask),"foreground":unsafe{GetForegroundWindow()}==ask,"focus":tool(ask,"Focus"),"hotkeys":p.qa("Hotkeys")})
        );
        return Ok(false);
    }
    type_text(ask, p, "如何拖出计时器", physical)?;
    wait("Chinese input", || tool(ask, "Input") > 0)?;
    press(ask, p, VK_RETURN, physical)?;
    wait("stream", || {
        tool(ask, "Phase") == 2 && tool(ask, "Output") > 0
    })?;
    press(ask, p, VK_ESCAPE, physical)?;
    wait("cancel", || tool(ask, "Phase") == 4)?;
    shortcut(ask, p, VK_L, physical)?;
    let report = p.opened(REPORTS)?;
    wait("report focus", || tool(report, "Focus") == 1)?;
    type_text(report, p, "DEMO-1200", physical)?;
    wait("filtered", || tool(report, "Rows") == 1)?;
    press(report, p, VK_RETURN, physical)?;
    wait("detail", || tool(report, "Items") > 0)?;
    shortcut(report, p, VK_Q, physical)?;
    wait(
        "ask foreground",
        || unsafe { GetForegroundWindow() } == ask && tool(ask, "Focus") == 1,
    )?;
    p.close(report, REPORTS)?;
    Ok(true)
}
