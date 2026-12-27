//! One supervised child and two private, bounded anonymous pipes. Neither
//! spawning, encoding, pipe I/O nor waiting for exit happens on the HWND thread.
use super::{Config, Wake};
use crate::business_wire::{self as wire, Backend, Command, Signal};
use std::{
    env,
    io::{self, BufReader},
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::PathBuf,
    process::{Command as Process, Stdio},
    ptr::null,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{sync_channel, Receiver, SyncSender, TryRecvError},
        Arc,
    },
    thread,
};
use windows_sys::Win32::System::{JobObjects::*, Threading::CREATE_NO_WINDOW};

const CAPACITY: usize = 24;

pub(super) enum Event {
    Started(u32),
    Message(Signal),
    Stopped,
}

struct Lifetime {
    job: OwnedHandle,
    stop: AtomicBool,
}
impl Lifetime {
    fn new() -> io::Result<Self> {
        // SAFETY: this job has no name or inheritable handle. It contains
        // only the child created by this invocation, never another instance.
        unsafe {
            let h = CreateJobObjectW(null(), null());
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(h);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                job,
                stop: AtomicBool::new(false),
            })
        }
    }

    fn abort(&self) {
        self.stop.store(true, Ordering::Release);
        // SAFETY: always targets this launch's job, even if a PID was recycled.
        unsafe {
            TerminateJobObject(self.job.as_raw_handle(), 1);
        }
    }
}

pub(super) struct Link {
    life: Arc<Lifetime>,
    output: SyncSender<Command>,
    input: Receiver<Event>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.life.abort();
    }
}

fn executable() -> io::Result<PathBuf> {
    let island = env::current_exe()?;
    let sibling = island.with_file_name("samewave-business.exe");
    if sibling.is_file() {
        return Ok(sibling);
    }
    // A deployed binary must never search PATH or a developer's source tree.
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for profile in ["release", "debug"] {
        if island.parent() == Some(base.join("target").join(profile).as_path()) {
            let path = base
                .join("../business-host/target")
                .join(profile)
                .join("samewave-business.exe");
            if path.is_file() {
                return Ok(path);
            }
        }
    }
    Err(io::ErrorKind::NotFound.into())
}

impl Link {
    pub(super) fn start(config: Config, backend: Backend, wake: Wake) -> io::Result<Self> {
        let life = Arc::new(Lifetime::new()?);
        let (output, outbox) = sync_channel(CAPACITY);
        let (inbox, input) = sync_channel(CAPACITY);
        let job = life.clone();
        thread::Builder::new()
            .name("island-business".into())
            .spawn(move || {
                let publish = |event| {
                    let ok = inbox.try_send(event).is_ok();
                    wake.wake();
                    ok
                };
                let _ = run(&config, backend, &job, outbox, &publish);
                // Always wake the owner even if a failed launch never wrote a frame.
                drop(inbox);
                wake.wake();
            })?;
        Ok(Self {
            life,
            output,
            input,
        })
    }
    pub(super) fn send(&self, message: Command) -> bool {
        if self.output.try_send(message).is_ok() {
            true
        } else {
            self.life.abort();
            false
        }
    }
    pub(super) fn poll(&self) -> Option<Event> {
        match self.input.try_recv() {
            Ok(status) => Some(status),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Event::Stopped),
        }
    }
}

fn run(
    config: &Config,
    backend: Backend,
    job: &Arc<Lifetime>,
    outbox: Receiver<Command>,
    publish: &impl Fn(Event) -> bool,
) -> io::Result<()> {
    let exe = executable()?;
    let mut host = Process::new(&exe);
    host.current_dir(exe.parent().ok_or(io::ErrorKind::InvalidInput)?)
        .arg("--island-child")
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if backend == Backend::Software {
        host.arg("--software");
    }
    if config.qa {
        host.arg("--qa-native");
        if backend == Backend::Gpu {
            if let Some(fault) = config.fault {
                host.arg(fault);
            }
        }
    }
    let mut child = host.spawn()?;
    // SAFETY: both handles are live. If membership cannot be guaranteed,
    // the child receives no opening or report commands.
    if unsafe { AssignProcessToJobObject(job.job.as_raw_handle(), child.as_raw_handle()) } == 0
        || job.stop.load(Ordering::Acquire)
        || !publish(Event::Started(child.id()))
    {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::ErrorKind::Interrupted.into());
    }
    let result = (|| {
        let mut stdin = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut stdout = BufReader::new(child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?);
        let write_guard = job.clone();
        thread::Builder::new()
            .name("island-business-send".into())
            .spawn(move || {
                for command in outbox {
                    if write_guard.stop.load(Ordering::Acquire) {
                        return;
                    }
                    if wire::send(&mut stdin, &command).is_err() {
                        write_guard.abort();
                        return;
                    }
                }
            })?;
        while let Some(signal) = wire::receive(&mut stdout)? {
            if !publish(Event::Message(signal)) {
                return Err(io::ErrorKind::WouldBlock.into());
            }
        }
        Ok(())
    })();
    if result.is_err() {
        job.abort();
    }
    let _ = child.wait();
    result
}
