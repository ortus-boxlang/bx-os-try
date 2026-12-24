// The Try BxOS app: the window, the core command, and the machine (QEMU) commands and events.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bx;
mod host;
mod link;
mod machine;

use machine::{Check, Events, Machine, MachineState};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

/// Sends the machine's changes to the interface as events.
struct WindowEvents(tauri::AppHandle);

impl Events for WindowEvents {
    fn state(&self, state: &MachineState) {
        let _ = self.0.emit("machine://state", state);
    }
    fn status(&self, report: &Value) {
        let _ = self.0.emit("guest://status", report);
    }
}

/// The app's data folder, the core's first argument.
fn data_dir(app: &tauri::AppHandle) -> Result<String, String> {
    Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.to_string_lossy().to_string())
}

/// Runs a core command off the interface thread.
async fn core(dir: String, command: &'static str, json: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || bx::call(&dir, command, &json).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Runs a core command (bx/App.bxs) with the app's data folder and returns its envelope.
#[tauri::command]
async fn bx(app: tauri::AppHandle, command: String, json: String) -> Result<String, String> {
    let dir = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || bx::call(&dir, &command, &json).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Asks the core for the LaunchPlan and starts QEMU with it. Returns the plan's envelope, so the interface shows its warnings, or the
/// core's error when the machine cannot start (no image, no QEMU).
#[tauri::command]
async fn machine_start(app: tauri::AppHandle, machine: tauri::State<'_, Machine>) -> Result<String, String> {
    let resources = app.path().resource_dir().unwrap_or_default();
    let envelope = core(data_dir(&app)?, "launch plan", host::info(&resources).to_string()).await?;
    let e: Value = serde_json::from_str(&envelope).map_err(|e| e.to_string())?;
    if e["ok"] == true {
        machine.start(&e["data"]).map_err(|e| e.to_string())?;
    }
    Ok(envelope)
}

/// Whether QEMU can use this computer's hypervisor, and the fix when it cannot: the core's `host check` envelope, for the start screen.
#[tauri::command]
async fn host_check(app: tauri::AppHandle) -> Result<String, String> {
    let resources = app.path().resource_dir().unwrap_or_default();
    core(data_dir(&app)?, "host check", host::info(&resources).to_string()).await
}

/// Stops the machine: the guest powers off, or QEMU quits at once with `force`.
#[tauri::command]
fn machine_stop(machine: tauri::State<'_, Machine>, force: bool) -> Result<(), String> {
    machine.stop(force).map_err(|e| e.to_string())
}

/// The machine now.
#[tauri::command]
fn machine_state(machine: tauri::State<'_, Machine>) -> MachineState {
    machine.state()
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let dir = data_dir(app.handle())?;
            let check: Check = Arc::new(move |line: &str| Ok(serde_json::from_str(&bx::call(&dir, "status check", line)?)?));
            app.manage(Machine::new(Arc::new(WindowEvents(app.handle().clone())), check, Duration::from_secs(30)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![bx, host_check, machine_start, machine_stop, machine_state])
        .build(tauri::generate_context!())
        .expect("error while building Try BxOS");
    app.run(|handle, event| {
        // Closing the app quits QEMU: nothing should keep running without a window to stop it from.
        if let tauri::RunEvent::Exit = event {
            let m = handle.state::<Machine>();
            if m.stop(true).is_ok() {
                let end = std::time::Instant::now() + Duration::from_secs(6);
                while matches!(m.state().state.as_str(), "starting" | "running" | "stopping") && std::time::Instant::now() < end {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    });
}
