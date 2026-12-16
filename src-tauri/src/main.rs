// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod protocol;
mod state;

use tauri::{Emitter, Manager, RunEvent};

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
            commands::list_annots,
            commands::all_annots,
            commands::add_annot,
            commands::update_annot,
            commands::delete_annot,
            commands::undo,
            commands::redo,
            commands::save,
            commands::save_as,
            commands::form_fields,
            commands::set_field,
            commands::rotate_pages,
            commands::delete_pages,
            commands::insert_blank,
            commands::reorder_pages,
            commands::merge,
            commands::extract,
            commands::content_objects,
            commands::add_text,
            commands::edit_text,
            commands::move_object,
            commands::delete_object,
            commands::add_image,
            commands::whiteout,
            commands::redact,
            commands::ui_log,
            commands::smoke_mode,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Feuillet")
        .run(|app, event| {
            // Quitting (⌘Q, or the last window going away) with unsaved changes:
            // stay open and let the window ask what to do. It closes the
            // document and the window itself once the user has decided.
            if let RunEvent::ExitRequested { code: None, api, .. } = &event
                && app.state::<state::AppState>().has_unsaved_changes()
            {
                api.prevent_exit();
                let _ = app.emit_to("main", "feuillet://quit-requested", ());
            }
        });
}
