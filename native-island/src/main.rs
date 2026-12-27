#![cfg_attr(
    all(not(debug_assertions), not(feature = "qa")),
    windows_subsystem = "windows"
)]

mod blur;
mod business;
#[path = "../../shared/business_wire.rs"]
mod business_wire;
mod content;
mod draw;
mod gpu;
mod icon_atlas;
mod input;
mod lighting;
mod motion;
mod network;
#[cfg(feature = "qa")]
mod parity;
mod reader_window;
mod scene;
mod silhouette;
mod state;
mod strokes;
mod tether;
mod typeface;
mod window;
#[cfg(test)]
pub(crate) use window::{performance_reference, shadow_raster};

use motion::{Layout, Surface};
use state::{Action, Effect, State};
use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
    process::Command,
};
use window::{Client, Env, Event, Wake};

fn preference_file() -> Option<PathBuf> {
    Some(
        PathBuf::from(env::var_os("APPDATA")?)
            .join("local.samewave.island.prototype/motion-preference.json"),
    )
}
fn preference() -> &'static str {
    let read = || {
        let path = preference_file()?;
        if fs::metadata(&path).ok()?.len() > 64 {
            return None;
        }
        serde_json::from_slice::<String>(&fs::read(path).ok()?).ok()
    };
    match read().as_deref() {
        Some("full") => "full",
        Some("reduced") => "reduced",
        _ => "system",
    }
}
fn save_preference(value: &str) -> io::Result<()> {
    let path = preference_file().ok_or(io::ErrorKind::NotFound)?;
    let temp = path.with_extension("tmp");
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut file = fs::File::create(&temp)?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

struct Island {
    state: State,
    input: input::Input,
    scene: scene::Scene,
    reader: reader_window::ReaderWindow,
    business: business::Business,
    wake: Wake,
    network: Option<network::Network>,
    capture: bool,
    qa: bool,
    epoch: u64,
}

fn content_revision(s: &State) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut key = DefaultHasher::new();
    s.key().hash(&mut key);
    key.finish()
}

/// A newly arrived neighbour can change the meaning of a pointer target
/// without changing the primary surface. Invalidate held input separately
/// so an unchanged primary panel keeps its animation and reveal clock.
fn hit_revision(s: &State, env: &Env, content: u64) -> u64 {
    if env.fusion && s.surface() == "compact" {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        (content, s.dock_revision()).hash(&mut h);
        h.finish()
    } else {
        content
    }
}

fn surface(s: &State) -> Surface {
    match s.surface() {
        "compact" => Surface::Compact,
        "alert" if s.lab.stage == "alert" => Surface::LabAlert,
        "alert" => Surface::Alert,
        "rich" => Surface::Rich,
        "stack" => Surface::Stack,
        "lab-sum" => Surface::LabSum,
        "lab-read" => Surface::LabRead,
        "lab-done" => Surface::LabDone,
        _ => Surface::Idle,
    }
}
fn reduced(s: &State, animations: bool) -> bool {
    s.settings["reduced"] == true
        || match s.motion_preference {
            "full" => false,
            "system" => !animations,
            _ => true,
        }
}

impl Island {
    fn new(wake: Wake, config: business::Config) -> Self {
        let notify = wake.clone();
        let network = network::Network::start(network::source_port(), move || notify.wake()).ok();
        let mut state = State::default();
        state.motion_preference = preference();
        if network.is_none() {
            state.connection("offline");
        }
        Self {
            state,
            business: business::Business::new(config, wake.clone()),
            wake,
            network,
            scene: Default::default(),
            reader: Default::default(),
            input: Default::default(),
            capture: false,
            qa: env::args().any(|a| a == "--qa-native"),
            epoch: 0,
        }
    }
    fn effects(&mut self) {
        let s = &mut self.state;
        while !s.effects.is_empty() {
            for effect in std::mem::take(&mut s.effects) {
                match effect {
                    Effect::Send(msg) => {
                        if msg["type"] == "clinical:lab-read" && !self.capture {
                            continue;
                        }
                        if self
                            .network
                            .as_ref()
                            .is_none_or(|n| n.send(msg.clone()).is_err())
                        {
                            s.send_failed(&msg);
                        }
                    }
                    Effect::Capture(on) => {
                        self.capture = self.wake.capture(on) && on;
                        if on && !self.capture {
                            s.capture_failed();
                        }
                    }
                    Effect::OpenSource => {
                        if !self.reader.open(self.wake.clone(), s) {
                            s.action(Action::CloseSource);
                        }
                    }
                    Effect::CloseSource => self.reader.close(),
                    Effect::MotionPreference(pref) => {
                        if save_preference(pref).is_err() {
                            s.motion_preference = preference();
                        }
                    }
                }
            }
        }
        if self.epoch != s.epoch {
            self.epoch = s.epoch;
            self.scene.invalidate();
            self.input = Default::default();
            s.action(Action::Hover(false));
        }
    }
    fn prepare(&mut self, env: &Env) {
        let s = &mut self.state;
        s.reduced = reduced(s, env.animations);
        s.tick(env.now, env.wall);
        self.input.tick(s, env.now);
        self.effects();
    }
    fn diagnostics(&self) {
        self.wake
            .diagnostic("Samewave.QA.Reentry", self.scene.reentry_status());
        let s = &self.state;
        self.wake.diagnostic(
            "Samewave.QA.Online",
            match s.connection {
                "online" => 1,
                "incompatible" => 3,
                _ => 2,
            },
        );
        self.wake
            .diagnostic("Samewave.QA.Motion", if s.reduced { 2 } else { 1 });
        self.wake.diagnostic(
            "Samewave.QA.Timer",
            match s.timer.status {
                "running" => 2,
                "paused" => 3,
                _ => 1,
            },
        );
        self.wake.diagnostic(
            "Samewave.QA.Deadline",
            s.timer.deadline.unwrap_or_default() as usize,
        );
        self.wake.diagnostic(
            "Samewave.QA.Report",
            if s.lab.loading {
                2
            } else if s.lab.report.is_some() {
                3
            } else if !s.lab.error.is_empty() {
                4
            } else {
                1
            },
        );
        self.wake.diagnostic(
            "Samewave.QA.Settled",
            if self.scene.frame.settled && self.scene.frame.interactive && !self.scene.frame.active
            {
                1
            } else {
                2
            },
        );
        self.wake.diagnostic(
            "Samewave.QA.Lab",
            match s.lab.stage {
                "alert" => 2,
                "sum" => 3,
                "read" => 4,
                "burn" => 5,
                "done" => 6,
                _ => 1,
            },
        );
        self.wake.diagnostic(
            "Samewave.QA.Scene",
            match self.scene.frame.surface {
                Surface::Idle => 1,
                Surface::Compact => 2,
                Surface::Alert => 3,
                Surface::Rich => 4,
                Surface::Stack => 5,
                _ => 6,
            },
        );
    }
}

impl Client for Island {
    fn event(&mut self, event: Event, env: &Env) {
        self.prepare(env);
        if env.private() {
            // Even a lock and an unlock in the same message batch must
            // terminate the old sessions before another frame can arrive.
            self.business.refresh(&self.state, env);
            self.state.platform_private();
            self.effects();
        }
        if matches!(event, Event::Wake) {
            if self.reader.take_closed() {
                self.state.action(Action::CloseSource);
            }
            while let Some(e) = self.network.as_mut().and_then(network::Network::try_recv) {
                match e {
                    network::Event::Connection(c) => {
                        self.state.connection(c);
                        self.business.refresh(&self.state, env);
                    }
                    network::Event::Wire(msg) => {
                        self.state.receive(&msg);
                        self.business.source(&self.state, env, &msg);
                    }
                }
                self.effects();
            }
        }
        if let Event::Business(tool) = event {
            self.business.poll(&self.state, env, self.network.as_ref());
            self.business.open(tool, &self.state, env);
        }
        let revision = hit_revision(&self.state, env, content_revision(&self.state));
        self.input.bind(&mut self.scene, revision);
        if self.scene.tether.event(&mut self.state, event, env) {
            self.input.grab(&mut self.state);
            self.effects();
            return;
        }
        self.input
            .event(&mut self.state, &self.scene, event, env.now);
        self.effects();
    }
    fn frame(&mut self, env: &Env) -> window::Frame {
        self.prepare(env);
        let private = env.private();
        if private {
            self.state.platform_private();
            self.effects();
        }
        self.business.poll(&self.state, env, self.network.as_ref());
        let s = &mut self.state;
        let hidden = s.hidden()
            || private
            || (matches!(env.notification, 2 | 3 | 6)
                && !s.primary().is_some_and(|a| a["priority"] == "important"));
        if hidden {
            self.input = Default::default();
            s.action(Action::Hover(false));
        }
        self.reader.sync(s);
        let key = content_revision(s);
        self.input.bind(&mut self.scene, hit_revision(s, env, key));
        let mut layout = Layout {
            key,
            surface: surface(s),
            available: env.available,
            height: env.available_height,
            canvas_width: env.width as f64 / env.scale,
            text_scale: s.settings["textScale"].as_f64().unwrap_or(1.),
            floating: s.settings["dock"] == "floating",
            top_reserved: env.top_reserved,
            reduced: s.reduced,
            hidden,
            satellite: s.satellite(),
            ..Layout::default()
        };
        self.input.sync(layout.surface, s, &self.scene);
        let ink = self.input.apply(&mut layout, env.now);
        let mut result = self.scene.paint(s, env, layout, ink);
        if self.scene.frame.settled && !hidden {
            s.action(Action::Settled);
        }
        result.business_status = self.business.status;
        result.next_ms = [
            result.next_ms,
            self.input.next_ms(env.now),
            s.next_ms(),
            self.business.next_ms(s),
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min);
        if self.qa {
            self.business.diagnostics();
            self.wake
                .diagnostic("Samewave.QA.Private", private as usize);
            self.wake.diagnostic(
                "Samewave.QA.Liquid",
                if !env.liquid {
                    1
                } else if s.reduced {
                    3
                } else {
                    2
                },
            );
            self.wake
                .diagnostic("Samewave.QA.Tether", self.scene.tether.status());
            self.diagnostics();
        }
        result
    }
}

fn launch(name: &str, development: &str) -> Result<(), Box<dyn std::error::Error>> {
    let sibling = env::current_exe()?.with_file_name(name);
    let exe = if sibling.is_file() {
        sibling
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(development)
    };
    Command::new(exe)
        .args(env::args_os().skip(1).filter(|arg| arg != "--studio"))
        .spawn()?;
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if env::args().any(|a| a == "--studio") {
        return launch(
            "samewave-workbench.exe",
            "../workbench/src-tauri/target/release/samewave-workbench.exe",
        );
    }
    if env::args().any(|a| a == "--legacy") {
        return launch(
            "samewave-island-legacy.exe",
            "../src-tauri/target/release/samewave-island.exe",
        );
    }
    let _graphics = typeface::initialize()?;
    #[cfg(feature = "qa")]
    if env::args().nth(1).as_deref() == Some("--render-parity") {
        let args: Vec<_> = env::args_os().skip(2).map(PathBuf::from).collect();
        if let [input, out] = &args[..] {
            return parity::render(input, out);
        }
        return Err("expected timeline and output directory".into());
    }
    let config = business::Config::parse(env::args().skip(1))?;
    window::run(|wake| Island::new(wake, config))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_override_precedence_and_system_fallback() {
        let mut s = State::default();
        assert!(reduced(&s, false));
        assert!(!reduced(&s, true));
        s.motion_preference = "full";
        assert!(!reduced(&s, false));
        s.settings["reduced"] = true.into();
        assert!(reduced(&s, true));
    }
}
