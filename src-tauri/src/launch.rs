//! Files the system asks Feuillet to open: on the command line, through
//! "Open With" or a double-click (an event on macOS), or from a second launch
//! (Windows and Linux, through the single-instance plugin).
//!
//! Paths wait in a queue until the window takes them, so a file sent before
//! the UI has loaded is not lost.

use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};

/// Event telling the window that files are waiting in the queue.
pub const OPEN_EVENT: &str = "feuillet://open-files";

#[derive(Default)]
pub struct Pending(Mutex<Vec<String>>);

impl Pending {
    /// Queues the launch arguments that name PDFs.
    pub fn from_args(args: impl IntoIterator<Item = String>, cwd: Option<PathBuf>) -> Pending {
        Pending(Mutex::new(pdf_args(args, cwd)))
    }

    fn push(&self, paths: Vec<String>) -> bool {
        if paths.is_empty() {
            return false;
        }
        self.0.lock().unwrap_or_else(|e| e.into_inner()).extend(paths);
        true
    }

    /// Hands out the queued paths, oldest first, and empties the queue.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// Arguments that name PDFs, made absolute against `cwd`.
fn pdf_args(args: impl IntoIterator<Item = String>, cwd: Option<PathBuf>) -> Vec<String> {
    args.into_iter()
        .filter(|a| !a.starts_with('-') && a.to_ascii_lowercase().ends_with(".pdf"))
        .map(|a| match &cwd {
            Some(dir) => dir.join(&a).to_string_lossy().into_owned(),
            None => a,
        })
        .collect()
}

/// Queues `paths` and tells the window, bringing it to the front.
pub fn deliver(app: &AppHandle, paths: Vec<String>) {
    if !app.state::<Pending>().push(paths) {
        return;
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit_to("main", OPEN_EVENT, ());
}

/// A second launch (Windows and Linux) with its arguments and folder.
pub fn second_instance(app: &AppHandle, args: Vec<String>, cwd: String) {
    let cwd = (!cwd.is_empty()).then(|| PathBuf::from(cwd));
    deliver(app, pdf_args(args.into_iter().skip(1), cwd));
}

/// Files opened through the system (macOS "Open With" and double-clicks).
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn opened(app: &AppHandle, urls: &[tauri::Url]) {
    let paths = urls
        .iter()
        .filter_map(|u| u.to_file_path().ok())
        .map(|p| p.to_string_lossy().into_owned())
        .filter(|p| p.to_ascii_lowercase().ends_with(".pdf"))
        .collect();
    deliver(app, paths);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_pdf_arguments_made_absolute() {
        let args = ["--flag", "a.PDF", "notes.txt", "/abs/b.pdf"].map(String::from);
        let got = pdf_args(args, Some(PathBuf::from("/work")));
        assert_eq!(got, ["/work/a.PDF", "/abs/b.pdf"]);
    }

    #[test]
    fn queue_hands_out_each_path_once() {
        let q = Pending::from_args(["x.pdf".to_string()], None);
        assert!(q.push(vec!["y.pdf".into()]));
        assert!(!q.push(vec![]));
        assert_eq!(q.take(), ["x.pdf", "y.pdf"]);
        assert!(q.take().is_empty());
    }
}
