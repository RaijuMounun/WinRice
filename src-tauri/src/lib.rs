pub mod file_manager;
pub mod template_engine;
pub mod state;
pub mod commands;
pub mod error;

// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/
#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::new().level(log::LevelFilter::Debug).build())
        .plugin(tauri_plugin_opener::init())
        .manage(state::WinRiceState::new())
        .invoke_handler(tauri::generate_handler![
            commands::get_current_theme,
            commands::update_theme,
            commands::apply_template,
            commands::rollback_system
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| {
            let _ = std::fs::write("tauri_fatal_crash.log", format!("Fatal error: {:?}", err));
        });
}
