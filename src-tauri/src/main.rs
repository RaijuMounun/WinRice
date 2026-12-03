// Prevents additional console window on Windows in release, DO NOT REMOVE!!
// AGENT NOTE: If debugging an "invisible window" or silent crash, DO NOT comment the line below out.
// This only affects release builds. Invisible windows in dev are caused by `"decorations": false` 
// in tauri.conf.json combined with a React render error (transparent/borderless window).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri_app_lib::run()
}
