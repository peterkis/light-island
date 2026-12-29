#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! No standalone launch, public control socket or shared simulator state.
//! The island supplies a private pipe pair and owns the lifetime of the child.
mod assistant;
#[path = "../../shared/business_wire.rs"]
mod business_wire;
mod model;
mod native;
mod reports;
mod software;
mod ui;
use business_wire::{Command, Signal};
use std::{
    io::{self, BufReader},
    sync::{
        mpsc::{sync_channel, SyncSender},
        OnceLock,
    },
    thread,
};

static WRITER: OnceLock<SyncSender<Signal>> = OnceLock::new();
static QA: OnceLock<bool> = OnceLock::new();

fn now() -> u64 {
    // SAFETY: same boot-time clock used by both ends of the link.
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}
fn qa() -> bool {
    *QA.get().unwrap_or(&false)
}
fn send(signal: Signal) {
    if WRITER.get().is_none_or(|tx| tx.try_send(signal).is_err()) {
        std::process::exit(3);
    }
}

fn reader(handle: impl Fn(Command) -> bool + Send + 'static) {
    thread::spawn(move || {
        let mut input = BufReader::new(io::stdin().lock());
        while let Ok(Some(cmd)) = business_wire::receive(&mut input) {
            let end = matches!(cmd, Command::Quit {});
            if !handle(cmd) {
                break;
            }
            if end {
                return;
            }
        }
        // Parent loss must not leave an open data window, even if the
        // dispatcher is busy. The island also owns a kill-on-close job.
        std::process::exit(0);
    });
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let provided = |key: &str| args.iter().any(|s| s == key);
    if !provided("--island-child") {
        return;
    }
    let _ = QA.set(provided("--qa-native"));
    let (tx, rx) = sync_channel(24);
    let _ = WRITER.set(tx);
    thread::spawn(move || {
        let mut output = io::stdout().lock();
        for note in rx {
            if business_wire::send(&mut output, &note).is_err() {
                std::process::exit(3);
            }
        }
    });
    if provided("--software") {
        software::run();
    } else if qa() && provided("--qa-no-device") {
        std::process::exit(5);
    } else {
        ui::run(qa() && provided("--qa-device-loss"));
    }
}
