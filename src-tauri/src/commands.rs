//! Typed commands the UI calls. Each one hands its work to a blocking thread,
//! which waits on the engine, so the async runtime never stalls.

use feuillet_core::{DocId, DocInfo, Engine, Error, OutlineItem};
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
