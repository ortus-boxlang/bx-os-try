//! Runs QEMU from the core's LaunchPlan and watches it: QMP for start and stop, the guest's `status` port for its hello and report. Every
//! guest message goes through the core's `status check` before anyone sees it, because the guest is untrusted.
use crate::link::{read_line, Link, MAX_LINE};
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The core's `status check`: takes one guest message as JSON and returns the core's envelope.
pub type Check = Arc<dyn Fn(&str) -> Result<Value> + Send + Sync>;

/// Where the machine's changes go (the Tauri events in the app, a recorder in the tests).
pub trait Events: Send + Sync {
    /// The state changed.
    fn state(&self, state: &MachineState);
    /// A checked status report arrived.
    fn status(&self, report: &Value);
}

/// How the machine ended.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
pub struct ExitInfo {
    pub code: Option<i32>,
    pub reason: String,
}

/// What the guest said, after the core's checks.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Guest {
    pub hello: Value,
    pub status: Value,
}

/// The machine as the interface sees it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MachineState {
    /// stopped, starting, running, stopping or crashed.
    pub state: String,
    pub pid: Option<u32>,
    pub started_at: Option<u64>,
    pub exit: Option<ExitInfo>,
    pub guest: Guest,
}

impl Default for MachineState {
    fn default() -> Self {
        MachineState { state: "stopped".into(), pid: None, started_at: None, exit: None, guest: Guest::default() }
    }
}

/// The host's hello on the status port.
fn host_hello() -> Value {
    json!({ "v": 1, "type": "hello", "side": "host", "app": env!("CARGO_PKG_VERSION"), "protocols": { "status": [1] } })
}

struct Shared {
    state: Mutex<MachineState>,
    child: Mutex<Option<Child>>,
    qmp: Mutex<Option<Link>>,
    status: Mutex<Option<Link>>,
    shutdown_reason: Mutex<String>,
    stopping: AtomicBool,
    qmp_open: AtomicBool,
    generation: AtomicU64,
    /// The QMP and status watchers of the current start, joined before a retry so a stale one cannot take the new QEMU's port.
    watchers: Mutex<Vec<thread::JoinHandle<()>>>,
    events: Arc<dyn Events>,
    check: Check,
    powerdown_wait: Duration,
}

/// One virtual machine. Cheap to clone; every clone is the same machine.
#[derive(Clone)]
pub struct Machine {
    shared: Arc<Shared>,
}

impl Machine {
    /// Creates a stopped machine.
    ///
    /// * `events` - Where state changes and status reports go.
    /// * `check` - The core's `status check`.
    /// * `powerdown_wait` - How long a clean stop waits for the guest before it quits QEMU.
    pub fn new(events: Arc<dyn Events>, check: Check, powerdown_wait: Duration) -> Machine {
        Machine {
            shared: Arc::new(Shared {
                state: Mutex::new(MachineState::default()),
                child: Mutex::new(None),
                qmp: Mutex::new(None),
                status: Mutex::new(None),
                shutdown_reason: Mutex::new(String::new()),
                stopping: AtomicBool::new(false),
                qmp_open: AtomicBool::new(false),
                generation: AtomicU64::new(0),
                watchers: Mutex::new(Vec::new()),
                events,
                check,
                powerdown_wait,
            }),
        }
    }

    /// The machine now.
    pub fn state(&self) -> MachineState {
        self.shared.state.lock().unwrap().clone()
    }

    /// Starts QEMU from a LaunchPlan: copies the files in `prepare`, starts `program` with `args` in `workDir`, then connects to QMP
    /// and the status port in the background.
    ///
    /// * `plan` - The `data` of the core's `launch plan`.
    pub fn start(&self, plan: &Value) -> Result<()> {
        let shared = &self.shared;
        {
            let current = shared.state.lock().unwrap();
            if matches!(current.state.as_str(), "starting" | "running" | "stopping") {
                bail!("BxOS is already {}", current.state);
            }
        }
        self.spawn(plan)
    }

    /// Starts QEMU from the plan and the threads that watch it. The state becomes (or stays) "starting".
    ///
    /// * `plan` - The LaunchPlan from the core.
    fn spawn(&self, plan: &Value) -> Result<()> {
        let shared = &self.shared;
        let work = plan["workDir"].as_str().ok_or_else(|| anyhow!("the plan has no workDir"))?;
        let program = plan["program"].as_str().ok_or_else(|| anyhow!("the plan has no program"))?;
        let args: Vec<String> = plan["args"].as_array().ok_or_else(|| anyhow!("the plan has no args"))?
            .iter().map(|a| a.as_str().unwrap_or_default().to_string()).collect();
        fs::create_dir_all(work)?;
        for p in plan["prepare"].as_array().into_iter().flatten() {
            let (from, to) = (p["from"].as_str().unwrap_or_default(), p["to"].as_str().unwrap_or_default());
            if !to.is_empty() && !Path::new(to).exists() {
                fs::copy(from, to).map_err(|e| anyhow!("could not copy {from}: {e}"))?;
            }
        }
        for name in ["qmp", "status"] {
            if plan["sockets"][name]["kind"] == "unix" {
                let _ = fs::remove_file(plan["sockets"][name]["path"].as_str().unwrap_or_default());
            }
        }
        let log = File::create(Path::new(work).join("qemu.log"))?;
        let mut cmd = Command::new(program);
        cmd.args(&args).current_dir(work).stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no console window behind QEMU
        }
        let child = cmd.spawn().map_err(|e| anyhow!("could not start {program}: {e}"))?;
        let generation = shared.generation.fetch_add(1, Ordering::SeqCst) + 1;
        shared.stopping.store(false, Ordering::SeqCst);
        *shared.shutdown_reason.lock().unwrap() = String::new();
        let pid = child.id();
        *shared.child.lock().unwrap() = Some(child);
        self.update(|current| {
            *current = MachineState {
                state: "starting".into(),
                pid: Some(pid),
                started_at: Some(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)),
                exit: None,
                guest: Guest::default(),
            }
        });
        let (machine, socket) = (self.clone(), plan["sockets"]["qmp"].clone());
        let qmp = thread::spawn(move || machine.watch_qmp(generation, socket));
        let (machine, socket) = (self.clone(), plan["sockets"]["status"].clone());
        let status = thread::spawn(move || machine.watch_status(generation, socket));
        *shared.watchers.lock().unwrap() = vec![qmp, status];
        let (machine, plan) = (self.clone(), plan.clone());
        thread::spawn(move || machine.wait_exit(generation, plan));
        Ok(())
    }

    /// Stops the machine. A clean stop asks the guest to power off (QMP system_powerdown) and quits QEMU when it has not after
    /// powerdown_wait; `force` quits at once. Returns at once; the state follows.
    ///
    /// * `force` - Quit QEMU now instead of asking the guest.
    pub fn stop(&self, force: bool) -> Result<()> {
        let shared = &self.shared;
        if !matches!(self.state().state.as_str(), "starting" | "running" | "stopping") {
            return Ok(());
        }
        shared.stopping.store(true, Ordering::SeqCst);
        self.update(|current| current.state = "stopping".into());
        let generation = shared.generation.load(Ordering::SeqCst);
        let asked = !force && self.qmp(json!({ "execute": "system_powerdown" })).is_ok();
        let machine = self.clone();
        let wait = if asked { shared.powerdown_wait } else { Duration::ZERO };
        thread::spawn(move || {
            if machine.exited_within(generation, wait) {
                return;
            }
            let _ = machine.qmp(json!({ "execute": "quit" }));
            if machine.exited_within(generation, Duration::from_secs(5)) {
                return;
            }
            if let Some(c) = machine.shared.child.lock().unwrap().as_mut() {
                let _ = c.kill();
            }
        });
        Ok(())
    }

    /// Changes the state and tells the events.
    fn update(&self, f: impl FnOnce(&mut MachineState)) {
        let snapshot = {
            let mut current = self.shared.state.lock().unwrap();
            f(&mut current);
            current.clone()
        };
        self.shared.events.state(&snapshot);
    }

    /// Whether the run that started as `generation` is still the current one and QEMU has not exited.
    fn alive(&self, generation: u64) -> bool {
        self.shared.generation.load(Ordering::SeqCst) == generation && self.shared.child.lock().unwrap().is_some()
    }

    /// Waits up to `wait` for QEMU to exit.
    fn exited_within(&self, generation: u64, wait: Duration) -> bool {
        let end = Instant::now() + wait;
        loop {
            if !self.alive(generation) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }

    /// Sends one QMP command.
    fn qmp(&self, command: Value) -> Result<()> {
        match self.shared.qmp.lock().unwrap().as_mut() {
            Some(link) => link.send(&command),
            None => bail!("QMP is not connected"),
        }
    }

    /// Connects to QMP, negotiates, marks the machine running, then reads events until QEMU goes.
    fn watch_qmp(&self, generation: u64, socket: Value) {
        let Some(link) = self.connect(generation, &socket, Duration::from_secs(60)) else { return };
        let Ok(writer) = link.try_clone() else { return };
        let mut reader = BufReader::new(link);
        // QEMU greets first; then capabilities negotiation must succeed before any other command.
        if !matches!(read_line(&mut reader, MAX_LINE), Ok(Some(l)) if l.contains("\"QMP\"")) {
            return;
        }
        *self.shared.qmp.lock().unwrap() = Some(writer);
        self.shared.qmp_open.store(true, Ordering::SeqCst);
        if self.qmp(json!({ "execute": "qmp_capabilities" })).is_err() {
            return;
        }
        while let Ok(Some(line)) = read_line(&mut reader, MAX_LINE) {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if v.get("return").is_some() && self.state().state == "starting" {
                self.update(|current| current.state = "running".into());
            }
            if v["event"] == "SHUTDOWN" {
                *self.shared.shutdown_reason.lock().unwrap() = v["data"]["reason"].as_str().unwrap_or("shutdown").to_string();
            }
        }
        self.shared.qmp_open.store(false, Ordering::SeqCst);
    }

    /// Connects to the status port and passes each checked message on; connects again when the port closes while QEMU runs.
    fn watch_status(&self, generation: u64, socket: Value) {
        while self.alive(generation) {
            let Some(link) = self.connect(generation, &socket, Duration::from_secs(3600)) else { return };
            let Ok(writer) = link.try_clone() else { return };
            *self.shared.status.lock().unwrap() = Some(writer);
            let mut reader = BufReader::new(link);
            while let Ok(Some(line)) = read_line(&mut reader, MAX_LINE) {
                if self.shared.generation.load(Ordering::SeqCst) != generation {
                    return;
                }
                let Ok(envelope) = (self.shared.check)(&line) else { continue };
                if envelope["ok"] != true {
                    continue;
                }
                let data = envelope["data"].clone();
                match data["kind"].as_str() {
                    Some("hello") => {
                        if data["status"] == 1 {
                            if let Some(w) = self.shared.status.lock().unwrap().as_mut() {
                                let _ = w.send(&host_hello());
                            }
                        }
                        self.update(|current| current.guest.hello = data);
                    }
                    Some("status") => {
                        self.shared.events.status(&data);
                        self.update(|current| current.guest.status = data);
                    }
                    _ => {}
                }
            }
            thread::sleep(Duration::from_millis(250));
        }
    }

    /// Connects to a socket QEMU listens on, trying again until it answers, QEMU exits or `limit` passes.
    fn connect(&self, generation: u64, socket: &Value, limit: Duration) -> Option<Link> {
        let end = Instant::now() + limit;
        while self.alive(generation) && Instant::now() < end {
            if let Ok(link) = Link::connect(socket) {
                return Some(link);
            }
            thread::sleep(Duration::from_millis(100));
        }
        None
    }

    /// Waits for QEMU to exit, then records how: stopped when asked to or when the guest powered off, crashed otherwise.
    fn wait_exit(&self, generation: u64, plan: Value) {
        let work = plan["workDir"].as_str().unwrap_or_default().to_string();
        let code = loop {
            {
                let mut guard = self.shared.child.lock().unwrap();
                match guard.as_mut().map(|c| c.try_wait()) {
                    Some(Ok(Some(status))) => {
                        *guard = None;
                        break status.code();
                    }
                    Some(Ok(None)) => {}
                    _ => {
                        *guard = None;
                        break None;
                    }
                }
            }
            thread::sleep(Duration::from_millis(100));
        };
        if self.shared.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        // let the QMP reader take QEMU's last words (the SHUTDOWN event and its reason) before the connection is closed
        let end = Instant::now() + Duration::from_secs(1);
        while self.shared.qmp_open.load(Ordering::SeqCst) && Instant::now() < end {
            thread::sleep(Duration::from_millis(20));
        }
        for slot in [&self.shared.qmp, &self.shared.status] {
            if let Some(l) = slot.lock().unwrap().take() {
                l.shutdown();
            }
        }
        let reason = self.shared.shutdown_reason.lock().unwrap().clone();
        let clean = code == Some(0) || self.shared.stopping.load(Ordering::SeqCst);
        if !clean && self.state().state == "starting" {
            if let Some(retry) = retry_plan(&plan, &Path::new(&work).join("qemu.log")) {
                // QEMU is gone, so the watchers stop; wait for them: on Windows a connect to a closed port can take about 2 seconds
                // and would otherwise land on the new QEMU, which listens on the same port
                let watchers: Vec<_> = self.shared.watchers.lock().unwrap().drain(..).collect();
                for watcher in watchers {
                    let _ = watcher.join();
                }
                if self.spawn(&retry).is_ok() {
                    return;
                }
            }
        }
        let reason = if !reason.is_empty() {
            reason
        } else if clean {
            "stopped".to_string()
        } else {
            last_line(&Path::new(&work).join("qemu.log")).unwrap_or_else(|| "QEMU exited".into())
        };
        self.update(|current| {
            current.state = if clean { "stopped".into() } else { "crashed".into() };
            current.pid = None;
            current.exit = Some(ExitInfo { code, reason });
        });
    }
}

/// The last line of a file that is not blank.
/// The plan to start again with, when QEMU failed at start in the way the plan's retry names (for example WHPX refusing nested
/// virtualization). The retry plan has no retry of its own, so QEMU is started again at most once.
///
/// * `plan` - The plan QEMU was started with.
/// * `log` - QEMU's output.
fn retry_plan(plan: &Value, log: &Path) -> Option<Value> {
    let when = plan["retry"]["when"].as_str().filter(|w| !w.is_empty())?;
    let args = plan["retry"]["args"].as_array()?;
    if !fs::read_to_string(log).ok()?.contains(when) {
        return None;
    }
    let mut retry = plan.clone();
    retry["args"] = Value::Array(args.clone());
    retry["retry"] = json!({});
    Some(retry)
}

fn last_line(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    text.lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.chars().take(300).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, Write};

    /// Records what the machine reports.
    #[derive(Default)]
    struct Recorder {
        states: Mutex<Vec<MachineState>>,
        reports: Mutex<Vec<Value>>,
    }

    impl Events for Recorder {
        fn state(&self, state: &MachineState) {
            self.states.lock().unwrap().push(state.clone());
        }
        fn status(&self, report: &Value) {
            self.reports.lock().unwrap().push(report.clone());
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("tbx-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// A plan whose program is this test binary running fake_qemu_entry in the work folder.
    fn fake_plan(work: &Path, mode: &str) -> Value {
        let (qmp, status) = if cfg!(unix) {
            (json!({ "kind": "unix", "path": work.join("qmp.sock") }), json!({ "kind": "unix", "path": work.join("status.sock") }))
        } else {
            let [qmp, status] = [unique_port(), unique_port()];
            (json!({ "kind": "tcp", "host": "127.0.0.1", "port": qmp }), json!({ "kind": "tcp", "host": "127.0.0.1", "port": status }))
        };
        fs::write(work.join("fake-qemu.json"), json!({ "qmp": qmp, "status": status, "mode": mode }).to_string()).unwrap();
        json!({
            "program": std::env::current_exe().unwrap(),
            "args": ["machine::tests::fake_qemu_entry", "--exact", "--ignored", "--nocapture", "--test-threads=1", "-q"],
            "workDir": work, "prepare": [], "sockets": { "qmp": qmp, "status": status }
        })
    }

    /// A free port no other test in this process has been given: tests run in parallel, and a port released by one can be handed
    /// to another, which then talks to the wrong fake QEMU.
    fn unique_port() -> u16 {
        static GIVEN: Mutex<Vec<u16>> = Mutex::new(Vec::new());
        let mut given = GIVEN.lock().unwrap();
        loop {
            let [a, b] = crate::host::free_ports();
            for port in [a, b] {
                if port != 0 && !given.contains(&port) {
                    given.push(port);
                    return port;
                }
            }
        }
    }

    fn machine(work: &Path, wait: Duration) -> (Machine, Arc<Recorder>) {
        let recorder = Arc::new(Recorder::default());
        let dir = work.join("data").to_string_lossy().to_string();
        let check: Check = Arc::new(move |line: &str| Ok(serde_json::from_str(&crate::bx::call(&dir, "status check", line)?)?));
        (Machine::new(recorder.clone(), check, wait), recorder)
    }

    fn wait_for(m: &Machine, what: &str, f: impl Fn(&MachineState) -> bool) -> MachineState {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let current = m.state();
            if f(&current) {
                return current;
            }
            assert!(Instant::now() < end, "timed out waiting for {what}: {current:?}");
            thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn starts_meets_the_guest_and_stops_cleanly() {
        let work = scratch("clean");
        let (m, recorder) = machine(&work, Duration::from_secs(20));
        // one plan: on Windows each fake_plan() picks new ports and rewrites fake-qemu.json under the running fake
        let plan = fake_plan(&work, "normal");
        m.start(&plan).unwrap();
        assert!(m.start(&plan).is_err(), "a second start is refused");
        let current = wait_for(&m, "the status report", |s| s.state == "running" && s.guest.status["kind"] == "status");
        assert_eq!(current.guest.hello["package"], "1.0.1-1");
        assert_eq!(current.guest.status["desktop"], "ready");
        assert_eq!(recorder.reports.lock().unwrap().len(), 1);
        assert!(fs::read_to_string(work.join("fake.log")).unwrap().contains("\"side\":\"host\""), "the host said hello");
        m.stop(false).unwrap();
        let current = wait_for(&m, "stopped", |s| s.state == "stopped");
        assert_eq!(current.exit, Some(ExitInfo { code: Some(0), reason: "guest-shutdown".into() }));
        let seen: Vec<String> = recorder.states.lock().unwrap().iter().map(|s| s.state.clone()).collect();
        for want in ["starting", "running", "stopping", "stopped"] {
            assert!(seen.contains(&want.to_string()), "{want} in {seen:?}");
        }
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn the_guest_report_is_checked_by_the_core() {
        let work = scratch("untrusted");
        let (m, _) = machine(&work, Duration::from_secs(20));
        m.start(&fake_plan(&work, "lies")).unwrap();
        let current = wait_for(&m, "the status report", |s| s.state == "running" && s.guest.status["kind"] == "status");
        assert_eq!(current.guest.status["desktop"], "");
        assert_eq!(current.guest.status["bxos"], "");
        assert!(current.guest.status["dropped"].as_array().unwrap().len() >= 2);
        m.stop(true).unwrap();
        wait_for(&m, "stopped", |s| s.state == "stopped");
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn a_crash_is_reported_with_its_code_and_last_words() {
        let work = scratch("crash");
        let (m, _) = machine(&work, Duration::from_secs(20));
        m.start(&fake_plan(&work, "crash")).unwrap();
        let current = wait_for(&m, "crashed", |s| s.state == "crashed");
        let exit = current.exit.unwrap();
        assert_eq!(exit.code, Some(3));
        assert!(exit.reason.contains("fake qemu crashed"), "{}", exit.reason);
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn a_start_refused_as_the_plan_foresaw_is_retried_once() {
        let work = scratch("nested");
        let (m, recorder) = machine(&work, Duration::from_secs(20));
        let mut plan = fake_plan(&work, "nested");
        let mut args = plan["args"].as_array().unwrap().clone();
        args.push(json!("--color=never"));
        plan["retry"] = json!({ "when": "Failed to enable nested virtualization", "args": args });
        m.start(&plan).unwrap();
        let current = wait_for(&m, "the status report", |s| s.state == "running" && s.guest.status["kind"] == "status");
        assert_eq!(current.guest.hello["package"], "1.0.1-1");
        let seen: Vec<String> = recorder.states.lock().unwrap().iter().map(|s| s.state.clone()).collect();
        assert!(!seen.iter().any(|s| s == "crashed" || s == "stopped"), "the retry is quiet: {seen:?}");
        m.stop(true).unwrap();
        wait_for(&m, "stopped", |s| s.state == "stopped");
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn a_refused_start_without_a_retry_is_a_crash() {
        let work = scratch("nested-once");
        let (m, _) = machine(&work, Duration::from_secs(20));
        m.start(&fake_plan(&work, "nested")).unwrap();
        let current = wait_for(&m, "crashed", |s| s.state == "crashed");
        assert!(current.exit.unwrap().reason.contains("nested virtualization"));
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn a_guest_that_ignores_powerdown_is_quit() {
        let work = scratch("stubborn");
        let (m, _) = machine(&work, Duration::from_millis(500));
        m.start(&fake_plan(&work, "stubborn")).unwrap();
        wait_for(&m, "running", |s| s.state == "running");
        m.stop(false).unwrap();
        let current = wait_for(&m, "stopped", |s| s.state == "stopped");
        assert_eq!(current.exit.unwrap().reason, "host-qmp-quit");
        let _ = fs::remove_dir_all(&work);
    }

    #[test]
    fn a_missing_program_is_an_error() {
        let work = scratch("missing");
        let (m, _) = machine(&work, Duration::from_secs(1));
        let mut plan = fake_plan(&work, "normal");
        plan["program"] = json!(work.join("no-such-qemu"));
        assert!(m.start(&plan).unwrap_err().to_string().contains("could not start"));
        assert_eq!(m.state().state, "stopped");
        let _ = fs::remove_dir_all(&work);
    }

    /// Real QEMU with the core's own plan: QEMU accepts every argument, QMP answers, the status port opens, and a stop ends it. The
    /// disk is blank, so there is no guest to power off and the stop falls back to quit. Linux: CI installs qemu-system-x86 and ovmf
    /// and runs it under xvfb-run for the display. Windows and macOS: the bundled runtime, after scripts/fetch-runtime.sh, with TCG
    /// when the host has no hypervisor (most CI runners). Run with `cargo test -- --ignored real_qemu`.
    #[test]
    #[ignore]
    fn real_qemu_runs_the_launch_plan() {
        let work = scratch("real");
        let data = work.join("data");
        let d = data.to_string_lossy().to_string();
        let image = work.join("blank.img");
        File::create(&image).unwrap().set_len(64 << 20).unwrap();
        let save = json!({ "image": image, "memoryMb": 2048, "cpus": 2, "gpu": "cpu", "ssh": true, "sshPort": unique_port() });
        let e: Value = serde_json::from_str(&crate::bx::call(&d, "settings save", &save.to_string()).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        // the app folder holds qemu/ once scripts/fetch-runtime.sh ran (Windows, macOS); Linux uses the system QEMU
        let host = crate::host::info(Path::new(env!("CARGO_MANIFEST_DIR")));
        let e: Value = serde_json::from_str(&crate::bx::call(&d, "launch plan", &host.to_string()).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        let (m, _) = machine(&work, Duration::from_secs(2));
        m.start(&e["data"]).unwrap();
        wait_for(&m, "running", |s| s.state == "running" || s.state == "crashed");
        thread::sleep(Duration::from_secs(2));
        assert_eq!(m.state().state, "running", "{}", fs::read_to_string(data.join("machine/qemu.log")).unwrap_or_default());
        assert!(m.shared.status.lock().unwrap().is_some(), "the app is connected to the status port");
        m.stop(false).unwrap();
        let current = wait_for(&m, "stopped", |s| s.state == "stopped" || s.state == "crashed");
        assert_eq!(current.state, "stopped", "{current:?}");
        let _ = fs::remove_dir_all(&work);
    }

    /// A real Try image, the whole way: the app's settings and launch plan boot it under KVM, the guest's bxos-try says hello and sends
    /// its status report, then a screenshot and a clean power off. A published image stops at first boot (it asks for the name and the
    /// password), so its report says `desktop: "login"`; "ready" counts too. The nightly workflow (.github/workflows/nightly.yml)
    /// downloads the newest snapshot image and sets BXOS_TRY_IMAGE to it; without it the test does nothing. BXOS_TRY_OUT, when set, gets the
    /// screenshot, the report and QEMU's log. Run with `BXOS_TRY_IMAGE=disk.img cargo test -- --ignored real_image --nocapture`.
    #[test]
    #[ignore]
    fn real_image_boots_and_meets_the_guest() {
        let Ok(image) = std::env::var("BXOS_TRY_IMAGE") else {
            eprintln!("BXOS_TRY_IMAGE is not set: no image to boot");
            return;
        };
        let out = std::env::var("BXOS_TRY_OUT").map(std::path::PathBuf::from).unwrap_or_else(|_| scratch("image-out"));
        fs::create_dir_all(&out).unwrap();
        let work = scratch("image");
        let data = work.join("data");
        let d = data.to_string_lossy().to_string();
        let save = json!({ "image": image, "memoryMb": 4096, "cpus": 2, "gpu": "cpu", "ssh": false });
        let e: Value = serde_json::from_str(&crate::bx::call(&d, "settings save", &save.to_string()).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        let host = crate::host::info(Path::new(env!("CARGO_MANIFEST_DIR")));
        assert_eq!(host["hypervisor"], true, "the nightly needs KVM: {host}");
        let e: Value = serde_json::from_str(&crate::bx::call(&d, "launch plan", &host.to_string()).unwrap()).unwrap();
        assert_eq!(e["ok"], true, "{e}");
        let (m, recorder) = machine(&work, Duration::from_secs(120));
        let started = Instant::now();
        m.start(&e["data"]).unwrap();
        // up to 15 minutes: the first boot of an image grows the disk and starts every service once
        let end = started + Duration::from_secs(900);
        let current = loop {
            let current = m.state();
            if current.state == "crashed" || current.state == "stopped" || current.guest.status["kind"] == "status" || Instant::now() > end {
                break current;
            }
            thread::sleep(Duration::from_secs(2));
        };
        let log = fs::read_to_string(data.join("machine/qemu.log")).unwrap_or_default();
        let _ = fs::write(out.join("qemu.log"), &log);
        let _ = fs::write(out.join("report.json"), serde_json::to_string_pretty(&json!({
            "seconds": started.elapsed().as_secs(), "state": current, "reports": recorder.reports.lock().unwrap().clone()
        })).unwrap());
        // a picture of where it got to: the report comes as soon as the guest is up, so give the first-boot screen a moment to draw
        thread::sleep(Duration::from_secs(45));
        let shot = out.join("desktop.png");
        let _ = m.qmp(json!({ "execute": "screendump", "arguments": { "filename": shot, "format": "png" } }));
        thread::sleep(Duration::from_secs(3));
        assert_eq!(current.state, "running", "QEMU ended: {current:?}\n{log}");
        assert_eq!(current.guest.hello["side"], "guest", "no hello from bxos-try within 15 minutes: {current:?}");
        assert_eq!(current.guest.status["kind"], "status", "no status report within 15 minutes: {current:?}");
        let desktop = current.guest.status["desktop"].as_str().unwrap_or_default().to_string();
        assert!(desktop == "login" || desktop == "ready", "the report has no desktop state: {current:?}");
        eprintln!("bxos-try {} reported desktop {desktop} {} s after the start", current.guest.hello["package"], started.elapsed().as_secs());
        m.stop(false).unwrap();
        let end = Instant::now() + Duration::from_secs(180);
        while !matches!(m.state().state.as_str(), "stopped" | "crashed") && Instant::now() < end {
            thread::sleep(Duration::from_secs(1));
        }
        assert_eq!(m.state().state, "stopped", "the machine did not power off: {:?}", m.state());
        let _ = fs::remove_dir_all(&work);
    }

    /// A fake QEMU: the tests start this test binary with only this test selected, in a folder holding fake-qemu.json. It listens on
    /// the QMP and status sockets like QEMU with server=on, speaks enough QMP, and plays a guest on the status port. Modes: normal,
    /// lies (a report with bad values), crash (exits 3 after the report), stubborn (ignores system_powerdown).
    #[test]
    #[ignore]
    fn fake_qemu_entry() {
        let Ok(text) = fs::read_to_string("fake-qemu.json") else { return };
        let configuration: Value = serde_json::from_str(&text).unwrap();
        let mode = configuration["mode"].as_str().unwrap().to_string();
        // like WHPX on a host that offers nested virtualization and then refuses it: fails unless started with the retry arguments
        if mode == "nested" && !std::env::args().any(|a| a == "--color=never") {
            eprintln!("whpx: Failed to enable nested virtualization");
            std::process::exit(1);
        }
        let qmp = listen(&configuration["qmp"]);
        let status = listen(&configuration["status"]);
        let log = Arc::new(Mutex::new(File::create("fake.log").unwrap()));
        let (status_mode, status_log) = (mode.clone(), log.clone());
        thread::spawn(move || {
            let mut conn = status();
            conn.send(&json!({ "v": 1, "type": "hello", "side": "guest", "package": "1.0.1-1", "protocols": { "status": [1] } })).unwrap();
            let mut r = BufReader::new(conn.try_clone().unwrap());
            let mut host = String::new();
            r.read_line(&mut host).unwrap();
            writeln!(status_log.lock().unwrap(), "{}", host.trim()).unwrap();
            let report = if status_mode == "lies" {
                json!({ "v": 1, "type": "status", "bxos": "<b>", "desktop": "pwned", "kernel": { "running": "6.1" } })
            } else {
                json!({ "v": 1, "type": "status", "bxos": "1.0.0", "package": "1.0.1-1", "arch": "x86_64", "desktop": "ready", "ports": ["status"] })
            };
            conn.send(&report).unwrap();
            if status_mode == "crash" {
                thread::sleep(Duration::from_millis(300));
                eprintln!("fake qemu crashed: on purpose");
                std::process::exit(3);
            }
            thread::sleep(Duration::from_secs(3600));
        });
        let mut conn = qmp();
        conn.send(&json!({ "QMP": { "version": { "qemu": { "major": 9, "minor": 2, "micro": 0 } }, "capabilities": [] } })).unwrap();
        let mut r = BufReader::new(conn.try_clone().unwrap());
        let mut line = String::new();
        while r.read_line(&mut line).unwrap_or(0) > 0 {
            let v: Value = serde_json::from_str(line.trim()).unwrap_or(Value::Null);
            line.clear();
            match v["execute"].as_str() {
                Some("system_powerdown") if mode == "stubborn" => conn.send(&json!({ "return": {} })).unwrap(),
                Some("system_powerdown") => {
                    conn.send(&json!({ "return": {} })).unwrap();
                    conn.send(&json!({ "event": "SHUTDOWN", "data": { "guest": true, "reason": "guest-shutdown" } })).unwrap();
                    std::process::exit(0);
                }
                Some("quit") => {
                    conn.send(&json!({ "return": {} })).unwrap();
                    conn.send(&json!({ "event": "SHUTDOWN", "data": { "guest": false, "reason": "host-qmp-quit" } })).unwrap();
                    std::process::exit(0);
                }
                Some(_) => conn.send(&json!({ "return": {} })).unwrap(),
                None => {}
            }
        }
        std::process::exit(0);
    }

    /// Binds a socket now (so the client can connect as soon as the program runs) and returns a function that accepts one client.
    fn listen(socket: &Value) -> Box<dyn FnOnce() -> Link + Send> {
        match socket["kind"].as_str() {
            #[cfg(unix)]
            Some("unix") => {
                let l = std::os::unix::net::UnixListener::bind(socket["path"].as_str().unwrap()).unwrap();
                Box::new(move || Link::Unix(l.accept().unwrap().0))
            }
            _ => {
                let l = std::net::TcpListener::bind(("127.0.0.1", socket["port"].as_u64().unwrap() as u16)).unwrap();
                Box::new(move || Link::Tcp(l.accept().unwrap().0))
            }
        }
    }
}
