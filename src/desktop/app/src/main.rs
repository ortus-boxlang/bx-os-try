// The Try BxOS app: the window, and the one command the interface uses to reach the BoxLang core.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bx;

use tauri::Manager;

/// Runs a core command (bx/App.bxs) with the app's data folder and returns its envelope.
#[tauri::command]
async fn bx(app: tauri::AppHandle, command: String, json: String) -> Result<String, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.to_string_lossy().to_string();
    tauri::async_runtime::spawn_blocking(move || bx::call(&dir, &command, &json).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![bx])
        .run(tauri::generate_context!())
        .expect("error while running Try BxOS");
}
