//! Thin Tauri shell: typed IPC commands, window and entry points. No logic here (ADR 0009).

#[tauri::command]
fn app_version() -> &'static str {
    winrice_core::VERSION
}

/// Starts the desktop app.
///
/// # Panics
/// If the Tauri runtime fails to start; there is nothing useful to do then.
#[allow(clippy::expect_used)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_version])
        .run(tauri::generate_context!())
        .expect("error while running the WinRice app");
}
