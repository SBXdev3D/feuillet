//! Typed commands the UI calls. Each one hands its work to a blocking thread,
//! which waits on the engine, so the async runtime never stalls.

use feuillet_core::{DocId, DocInfo, Engine, Error, OutlineItem, PageText, SearchOptions, SearchResults};
use std::sync::Arc;
use tauri::State;

use crate::state::AppState;

async fn on_engine<R, F>(state: State<'_, AppState>, f: F) -> Result<R, Error>
where
    R: Send + 'static,
    F: FnOnce(&Engine) -> Result<R, Error> + Send + 'static,
{
    let engine: Arc<Engine> = state.engine()?;
    tauri::async_runtime::spawn_blocking(move || f(&engine)).await.map_err(|_| Error::JobFailed)?
}

#[tauri::command]
pub async fn open(
    state: State<'_, AppState>,
    path: String,
    password: Option<String>,
) -> Result<DocInfo, Error> {
    on_engine(state, move |e| e.open(path, password)).await
}

#[tauri::command]
pub async fn close(state: State<'_, AppState>, doc: DocId) -> Result<(), Error> {
    on_engine(state, move |e| e.close(doc)).await
}

#[tauri::command]
pub async fn info(state: State<'_, AppState>, doc: DocId) -> Result<DocInfo, Error> {
    on_engine(state, move |e| e.info(doc)).await
}

#[tauri::command]
pub async fn outline(state: State<'_, AppState>, doc: DocId) -> Result<Vec<OutlineItem>, Error> {
    on_engine(state, move |e| e.outline(doc)).await
}

/// PDF paths passed on the command line, for example by "Open with".
#[tauri::command]
pub fn launch_files() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-') && a.to_ascii_lowercase().ends_with(".pdf"))
        .collect()
}

#[tauri::command]
pub async fn page_text(state: State<'_, AppState>, doc: DocId, page: u32) -> Result<PageText, Error> {
    on_engine(state, move |e| e.page_text(doc, page)).await
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    doc: DocId,
    query: String,
    options: Option<SearchOptions>,
) -> Result<SearchResults, Error> {
    on_engine(state, move |e| e.search(doc, &query, options.unwrap_or_default())).await
}

/// The pages the viewer and thumbnails are showing. Queued renders of other
/// pages are dropped. Never waits on the engine thread.
#[tauri::command]
pub fn set_wanted_pages(
    state: State<'_, AppState>,
    doc: DocId,
    pages: Option<Vec<u32>>,
) -> Result<(), Error> {
    state.engine()?.set_wanted_pages(doc, pages.map(|p| p.into_iter().collect()));
    Ok(())
}

/// Forwards UI errors to the terminal, where `tauri dev` and logs can see them.
#[tauri::command]
pub fn ui_log(level: String, message: String) {
    eprintln!("feuillet ui [{level}]: {message}");
}

/// Debug builds only: true when FEUILLET_SMOKE is set, so the UI runs its
/// scripted smoke test (see src/lib/smoke.ts).
#[tauri::command]
pub fn smoke_mode() -> bool {
    cfg!(debug_assertions) && std::env::var_os("FEUILLET_SMOKE").is_some()
}
