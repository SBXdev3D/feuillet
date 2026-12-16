// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod protocol;
mod state;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .setup(|app| {
            let state = state::AppState::start(app.handle());
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::open,
            commands::close,
            commands::info,
            commands::outline,
            commands::launch_files,
            commands::page_text,
            commands::search,
            commands::set_wanted_pages,
            commands::ui_log,
            commands::smoke_mode,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Feuillet");
}
