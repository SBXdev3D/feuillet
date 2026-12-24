// Hide the console window on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod attachments;
mod commands;
mod digital_id;
mod images;
mod launch;
mod ocr;
mod print;
mod protocol;
mod recent;
mod signature;
mod state;
mod system_ocr;

use tauri::{Emitter, Manager, RunEvent};

fn main() {
    let mut builder = tauri::Builder::default();
    // First, so a second launch hands over its files before anything starts.
    // Scripted debug runs skip it, so they can run beside an open Feuillet.
    if !(cfg!(debug_assertions) && std::env::var_os("FEUILLET_SMOKE").is_some()) {
        builder = builder.plugin(tauri_plugin_single_instance::init(launch::second_instance));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        // Managed before setup: macOS can send "open this file" that early.
        .manage(commands::CompareCancel::default())
        .manage(launch::Pending::from_args(std::env::args().skip(1), std::env::current_dir().ok()))
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, protocol::handle)
        .setup(|app| {
            let state = state::AppState::start(app.handle());
            app.manage(state);
            let config = config_dir(app);
            let store = config.as_ref().map(|dir| dir.join("recent.json"));
            app.manage(recent::Recent::load(store));
            let sig = config.as_ref().map(|dir| dir.join("signature.img"));
            app.manage(signature::Signature::new(sig));
            let models = app.path().app_data_dir().ok().map(|dir| dir.join("ocr-models-1"));
            app.manage(ocr::Ocr::new(models));
            let ids = config.as_ref().map(|dir| dir.join("digital-id.txt"));
            app.manage(digital_id::DigitalIds::new(ids));
            // Opened attachments: beside the settings in debug runs that
            // move them, so scripted runs stay in their own folder.
            let opened = if cfg!(debug_assertions) && std::env::var_os("FEUILLET_CONFIG_DIR").is_some() {
                config.clone()
            } else {
                app.path().app_cache_dir().ok()
            };
            app.manage(attachments::AttachmentDir::new(opened));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::open,
            commands::close,
            commands::info,
            commands::outline,
            commands::launch_files,
            commands::recent_files,
            commands::recent_view,
            commands::remember_file,
            commands::forget_recent,
            commands::page_text,
            commands::page_words,
            commands::security,
            commands::unlock_permissions,
            commands::set_protection,
            commands::crop_pages,
            commands::content_box,
            commands::page_boxes,
            images::images_to_pdf,
            images::insert_images,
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
            commands::find_for_redaction,
            commands::redact_areas,
            commands::redact_as_image,
            commands::paragraph_at,
            commands::edit_paragraph,
            commands::add_page_marks,
            commands::remove_page_marks,
            commands::bates_files,
            commands::page_scales,
            commands::native_language,
            commands::add_signature,
            commands::add_reply,
            commands::print,
            commands::digital_id_last,
            commands::digital_id_info,
            commands::digital_id_create,
            commands::sign_document,
            commands::signatures,
            commands::ocr_status,
            commands::ocr_download,
            commands::ocr_run,
            commands::ocr_cancel,
            commands::flatten,
            commands::set_outline,
            commands::links,
            commands::add_field,
            commands::update_field,
            commands::delete_field,
            commands::pdfa_check,
            commands::pdfa_convert,
            commands::compare_documents,
            commands::compare_cancel,
            commands::add_link,
            commands::update_link,
            commands::delete_link,
            commands::open_url,
            attachments::attachments,
            attachments::save_attachment,
            attachments::add_attachment,
            attachments::delete_attachment,
            attachments::open_attachment,
            commands::set_author,
            commands::user_name,
            commands::write_text_file,
            commands::saved_signature,
            commands::save_signature,
            commands::forget_signature,
            commands::read_image_file,
            commands::compress,
            commands::split,
            commands::hidden_data,
            commands::sanitize,
            commands::ui_log,
            commands::smoke_mode,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Feuillet")
        .run(|app, event| {
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            if let RunEvent::Opened { urls } = &event {
                launch::opened(app, urls);
            }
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

/// Where settings are kept: the app's config folder, or in debug builds the
/// folder `FEUILLET_CONFIG_DIR` names, so scripted runs (scripts/smoke.sh)
/// leave the real recent files, signature and digital IDs alone.
fn config_dir(app: &tauri::App) -> Option<std::path::PathBuf> {
    if cfg!(debug_assertions)
        && let Some(dir) = std::env::var_os("FEUILLET_CONFIG_DIR")
    {
        return Some(dir.into());
    }
    app.path().app_config_dir().ok()
}
