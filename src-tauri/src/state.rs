//! App state: the PDF engine, started once at launch.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use feuillet_core::{Engine, Error, pdfium_library_name};
use tauri::{AppHandle, Manager};

pub struct AppState {
    /// The app still opens when PDFium is missing, so the UI can say why
    /// nothing works instead of crashing at launch.
    engine: Result<Arc<Engine>, StartError>,
}

#[derive(Clone)]
struct StartError {
    path: String,
    reason: String,
}

impl AppState {
    pub fn start(app: &AppHandle) -> AppState {
        let candidates = pdfium_candidates(app);
        let engine = match candidates.iter().find(|p| p.is_file()) {
            Some(path) => Engine::start(path).map(Arc::new).map_err(|err| match err {
                Error::PdfiumLoad { path, reason } => StartError { path, reason },
                other => StartError { path: path.display().to_string(), reason: other.to_string() },
            }),
            None => Err(StartError {
                path: candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "),
                reason: "file not found".into(),
            }),
        };
        if let Err(err) = &engine {
            eprintln!("feuillet: PDF engine unavailable ({}): {}", err.path, err.reason);
        }
        AppState { engine }
    }

    pub fn engine(&self) -> Result<Arc<Engine>, Error> {
        self.engine.clone().map_err(|e| Error::PdfiumLoad { path: e.path, reason: e.reason })
    }

    /// Whether any open document has unsaved changes. Errs on the side of
    /// "no" when the engine cannot answer, so a broken engine never blocks
    /// quitting.
    pub fn has_unsaved_changes(&self) -> bool {
        self.engine.as_ref().is_ok_and(|e| e.dirty_documents().is_ok_and(|docs| !docs.is_empty()))
    }
}

/// Where PDFium may live, in order: an explicit override, next to the
/// executable (Windows), the macOS Frameworks folder, the bundle's resources
/// (Linux), and in debug builds the repo's vendor/pdfium folder.
fn pdfium_candidates(app: &AppHandle) -> Vec<PathBuf> {
    let name = pdfium_library_name();
    let mut out = Vec::new();

    if let Some(path) = std::env::var_os("FEUILLET_PDFIUM") {
        out.push(PathBuf::from(path));
    }
    if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        out.push(dir.join(&name));
        out.push(dir.join("../Frameworks").join(&name));
    }
    if let Ok(dir) = app.path().resource_dir() {
        out.push(dir.join(&name));
    }
    if cfg!(debug_assertions) {
        out.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../vendor/pdfium").join(&name));
    }
    out
}
