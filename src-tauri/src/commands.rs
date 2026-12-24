//! Typed commands the UI calls. Each one hands its work to a blocking thread,
//! which waits on the engine, so the async runtime never stalls.

use feuillet_core::{
    AnnotEdit, AnnotSpec, BlankPage, Bookmark, Color, Compress, CompressReport, Crop, DocId, DocInfo,
    DocState, Edited, Engine, Error, FieldValue, Findings, FormFields, LineCount, LinkTarget, OutlineItem,
    PageAnnotations, PageAreas, PageBoxes, PageContent, PageLinks, PageMarks, PageText, Paragraph, Point,
    Protection, Rect, RedactReport, Sanitize, SanitizeReport, SearchOptions, SearchResults, Security, Sought,
    WordBox,
};
use std::sync::Arc;
use tauri::{Manager, State};

use crate::launch::Pending;
use crate::recent::{Recent, RecentFile};
use crate::signature::Signature;
use crate::state::AppState;

pub(crate) async fn on_engine<R, F>(state: State<'_, AppState>, f: F) -> Result<R, Error>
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

/// PDFs waiting to be opened: from the command line, "Open With", a
/// double-click or a second launch. Each path is handed out once.
#[tauri::command]
pub fn launch_files(pending: State<'_, Pending>) -> Vec<String> {
    pending.take()
}

#[tauri::command]
pub fn recent_files(recent: State<'_, Recent>) -> Vec<RecentFile> {
    recent.list()
}

/// The page and zoom `path` was left at, if it was opened before.
#[tauri::command]
pub fn recent_view(recent: State<'_, Recent>, path: String) -> Option<RecentFile> {
    recent.get(&path)
}

#[tauri::command]
pub fn remember_file(
    recent: State<'_, Recent>,
    attachments: State<'_, crate::attachments::AttachmentDir>,
    entry: RecentFile,
) {
    // Opened attachments live in a folder emptied at launch.
    if attachments.holds(&entry.path) {
        return;
    }
    recent.remember(entry);
}

/// Drops `path` from the list, or every file when `path` is missing.
#[tauri::command]
pub fn forget_recent(recent: State<'_, Recent>, path: Option<String>) {
    recent.forget(path.as_deref());
}

#[tauri::command]
pub async fn page_text(state: State<'_, AppState>, doc: DocId, page: u32) -> Result<PageText, Error> {
    on_engine(state, move |e| e.page_text(doc, page)).await
}

#[tauri::command]
pub async fn page_words(state: State<'_, AppState>, doc: DocId, page: u32) -> Result<Vec<WordBox>, Error> {
    on_engine(state, move |e| e.page_words(doc, page)).await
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

// ---- Annotations ------------------------------------------------------------

#[tauri::command]
pub async fn list_annots(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
) -> Result<PageAnnotations, Error> {
    on_engine(state, move |e| e.annotations(doc, page)).await
}

#[tauri::command]
pub async fn all_annots(state: State<'_, AppState>, doc: DocId) -> Result<Vec<PageAnnotations>, Error> {
    on_engine(state, move |e| e.all_annotations(doc)).await
}

#[tauri::command]
pub async fn add_annot(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    spec: AnnotSpec,
) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.add_annotation(doc, page, spec)).await
}

#[tauri::command]
pub async fn update_annot(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
    edit: AnnotEdit,
) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.update_annotation(doc, page, index, edit)).await
}

#[tauri::command]
pub async fn delete_annot(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
) -> Result<Edited<()>, Error> {
    on_engine(state, move |e| e.delete_annotation(doc, page, index)).await
}

// ---- History and saving -----------------------------------------------------

#[tauri::command]
pub async fn undo(state: State<'_, AppState>, doc: DocId) -> Result<DocState, Error> {
    on_engine(state, move |e| e.undo(doc)).await
}

#[tauri::command]
pub async fn redo(state: State<'_, AppState>, doc: DocId) -> Result<DocState, Error> {
    on_engine(state, move |e| e.redo(doc)).await
}

#[tauri::command]
pub async fn save(state: State<'_, AppState>, doc: DocId) -> Result<DocState, Error> {
    on_engine(state, move |e| e.save(doc)).await
}

#[tauri::command]
pub async fn save_as(state: State<'_, AppState>, doc: DocId, path: String) -> Result<DocInfo, Error> {
    on_engine(state, move |e| e.save_as(doc, path)).await
}

/// Forwards UI errors to the terminal, where `tauri dev` and logs can see them.
#[tauri::command]
pub fn ui_log(level: String, message: String) {
    eprintln!("feuillet ui [{level}]: {message}");
}

/// Debug builds only: the value of FEUILLET_SMOKE, which names the scripted
/// smoke test the UI should run (see src/lib/smoke.ts). `None` otherwise.
#[tauri::command]
pub fn smoke_mode() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("FEUILLET_SMOKE").ok()
}

#[tauri::command]
pub async fn form_fields(state: State<'_, AppState>, doc: DocId) -> Result<FormFields, Error> {
    on_engine(state, move |e| e.form_fields(doc)).await
}

#[tauri::command]
pub async fn set_field(
    state: State<'_, AppState>,
    doc: DocId,
    name: String,
    value: FieldValue,
) -> Result<Edited<()>, Error> {
    on_engine(state, move |e| e.set_field(doc, name, value)).await
}

#[tauri::command]
pub async fn rotate_pages(
    state: State<'_, AppState>,
    doc: DocId,
    pages: Vec<u32>,
    degrees: i32,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.rotate_pages(doc, pages, degrees)).await
}

#[tauri::command]
pub async fn delete_pages(
    state: State<'_, AppState>,
    doc: DocId,
    pages: Vec<u32>,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.delete_pages(doc, pages)).await
}

#[tauri::command]
pub async fn insert_blank(
    state: State<'_, AppState>,
    doc: DocId,
    at: u32,
    size: Option<BlankPage>,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.insert_blank(doc, at, size)).await
}

#[tauri::command]
pub async fn reorder_pages(
    state: State<'_, AppState>,
    doc: DocId,
    order: Vec<u32>,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.reorder_pages(doc, order)).await
}

#[tauri::command]
pub async fn merge(
    state: State<'_, AppState>,
    doc: DocId,
    path: String,
    at: u32,
    password: Option<String>,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.merge(doc, path, at, password)).await
}

#[tauri::command]
pub async fn extract(
    state: State<'_, AppState>,
    doc: DocId,
    pages: Vec<u32>,
    path: String,
) -> Result<(), Error> {
    on_engine(state, move |e| e.extract(doc, pages, path)).await
}

#[tauri::command]
pub async fn content_objects(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
) -> Result<PageContent, Error> {
    on_engine(state, move |e| e.content_objects(doc, page)).await
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn add_text(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    at: Point,
    text: String,
    size: f32,
    color: Color,
) -> Result<Edited<Rect>, Error> {
    on_engine(state, move |e| e.add_text(doc, page, at, text, size, color)).await
}

#[tauri::command]
pub async fn edit_text(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
    text: String,
    replace_font: bool,
) -> Result<Edited<()>, Error> {
    on_engine(state, move |e| e.edit_text(doc, page, index, text, replace_font)).await
}

#[tauri::command]
pub async fn move_object(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
    rect: Rect,
) -> Result<Edited<()>, Error> {
    on_engine(state, move |e| e.move_object(doc, page, index, rect)).await
}

#[tauri::command]
pub async fn delete_object(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
) -> Result<Edited<()>, Error> {
    on_engine(state, move |e| e.delete_object(doc, page, index)).await
}

#[tauri::command]
pub async fn add_image(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    path: String,
    rect: Rect,
) -> Result<Edited<Rect>, Error> {
    on_engine(state, move |e| e.add_image(doc, page, path, rect)).await
}

#[tauri::command]
pub async fn whiteout(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    rect: Rect,
) -> Result<Edited<()>, Error> {
    on_engine(state, move |e| e.whiteout(doc, page, rect)).await
}

#[tauri::command]
pub async fn redact(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    rect: Rect,
) -> Result<Edited<RedactReport>, Error> {
    on_engine(state, move |e| e.redact(doc, page, rect)).await
}

#[tauri::command]
pub async fn paragraph_at(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
) -> Result<Paragraph, Error> {
    on_engine(state, move |e| e.paragraph_at(doc, page, index)).await
}

#[tauri::command]
pub async fn edit_paragraph(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    indices: Vec<u32>,
    text: String,
    replace_font: bool,
) -> Result<Edited<LineCount>, Error> {
    on_engine(state, move |e| e.edit_paragraph(doc, page, indices, text, replace_font)).await
}

#[tauri::command]
pub async fn add_page_marks(
    state: State<'_, AppState>,
    doc: DocId,
    marks: PageMarks,
) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.add_page_marks(doc, marks)).await
}

/// Bates-numbers `inputs` in order into `folder`, under the same names.
#[tauri::command]
pub async fn bates_files(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    inputs: Vec<String>,
    folder: String,
    marks: PageMarks,
) -> Result<Vec<feuillet_core::BatesDone>, Error> {
    use tauri::Emitter;
    let folder = std::path::PathBuf::from(folder);
    let jobs = inputs
        .iter()
        .map(|i| {
            let input = std::path::PathBuf::from(i);
            let name =
                input.file_name().ok_or_else(|| Error::InvalidRequest(format!("{i} is not a file")))?;
            Ok(feuillet_core::BatesJob { output: folder.join(name), input, password: None })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    if jobs.iter().any(|j| j.output == j.input) {
        return Err(Error::InvalidRequest("choose a folder other than the files' own".into()));
    }
    let total = jobs.len();
    on_engine(state, move |e| {
        e.bates_files(jobs, marks, |done| drop(app.emit("feuillet://bates-progress", (done, total))))
    })
    .await
}

#[tauri::command]
pub async fn page_scales(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
) -> Result<Vec<feuillet_core::PageScale>, Error> {
    on_engine(state, move |e| e.page_scales(doc, page)).await
}

#[tauri::command]
pub async fn remove_page_marks(state: State<'_, AppState>, doc: DocId) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.remove_page_marks(doc)).await
}

#[tauri::command]
pub async fn add_signature(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    rect: Rect,
    image: Vec<u8>,
) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.add_signature(doc, page, rect, image)).await
}

#[tauri::command]
pub async fn add_reply(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    parent: u32,
    text: String,
) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.add_reply(doc, page, parent, text)).await
}

#[tauri::command]
pub async fn set_author(state: State<'_, AppState>, author: Option<String>) -> Result<(), Error> {
    on_engine(state, move |e| e.set_author(author)).await
}

/// The account's full name, or its login name, as a default author.
#[tauri::command]
pub fn user_name() -> Option<String> {
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("/usr/bin/id").arg("-F").output()
        && out.status.success()
    {
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !name.is_empty() {
            return Some(name);
        }
    }
    std::env::var("USER").or_else(|_| std::env::var("USERNAME")).ok().filter(|n| !n.is_empty())
}

/// Writes an export (comments as Markdown or CSV) to a file the user chose.
#[tauri::command]
pub fn write_text_file(path: String, text: String) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_outline(
    state: State<'_, AppState>,
    doc: DocId,
    items: Vec<Bookmark>,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.set_outline(doc, items).map(|r| r.state)).await
}

#[tauri::command]
pub async fn links(state: State<'_, AppState>, doc: DocId, page: u32) -> Result<PageLinks, Error> {
    on_engine(state, move |e| e.links(doc, page)).await
}

#[tauri::command]
pub async fn add_field(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    rect: Rect,
    spec: feuillet_core::FieldSpec,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.add_field(doc, page, rect, spec).map(|r| r.state)).await
}

#[tauri::command]
pub async fn update_field(
    state: State<'_, AppState>,
    doc: DocId,
    name: String,
    spec: feuillet_core::FieldSpec,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.update_field(doc, name, spec).map(|r| r.state)).await
}

#[tauri::command]
pub async fn delete_field(state: State<'_, AppState>, doc: DocId, name: String) -> Result<DocState, Error> {
    on_engine(state, move |e| e.delete_field(doc, name).map(|r| r.state)).await
}

#[tauri::command]
pub async fn add_link(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    rect: Rect,
    target: LinkTarget,
) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.add_link(doc, page, rect, target)).await
}

#[tauri::command]
pub async fn update_link(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
    rect: Option<Rect>,
    target: Option<LinkTarget>,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.update_link(doc, page, index, rect, target).map(|r| r.state)).await
}

#[tauri::command]
pub async fn delete_link(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    index: u32,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.delete_link(doc, page, index).map(|r| r.state)).await
}

/// Opens a link's web address or e-mail in the default app. Only http,
/// https and mailto are opened; the address is passed as one argument, never
/// through a shell.
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let lower = url.trim().to_ascii_lowercase();
    let allowed = ["https://", "http://", "mailto:"].iter().any(|s| lower.starts_with(s));
    if !allowed || url.len() > 8_192 || url.chars().any(char::is_control) {
        return Err("only web and e-mail links can be opened".into());
    }
    let url = url.trim();
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("/usr/bin/open");
    #[cfg(target_os = "windows")]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler");
        c
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(url).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Prints `pages` (in that order), with or without annotations. With `to`,
/// prints into that PDF file without showing anything (used by smoke runs).
#[tauri::command]
pub async fn print(
    window: tauri::WebviewWindow,
    state: State<'_, AppState>,
    doc: DocId,
    pages: Vec<u32>,
    annotations: bool,
    title: String,
    to: Option<std::path::PathBuf>,
) -> Result<crate::print::Printed, String> {
    let pdf =
        on_engine(state, move |e| e.print_pdf(doc, pages, annotations)).await.map_err(|e| e.to_string())?;
    crate::print::print(window, pdf, title, to).await
}

#[tauri::command]
pub async fn flatten(state: State<'_, AppState>, doc: DocId, pages: Vec<u32>) -> Result<Edited<u32>, Error> {
    on_engine(state, move |e| e.flatten(doc, pages)).await
}

/// The digital ID used last, if its file is still there.
#[tauri::command]
pub fn digital_id_last(ids: State<'_, crate::digital_id::DigitalIds>) -> Option<String> {
    ids.last()
}

/// Who the digital ID at `path` belongs to; fails on a wrong password.
#[tauri::command]
pub async fn digital_id_info(path: String, password: String) -> Result<feuillet_core::IdSummary, String> {
    tauri::async_runtime::spawn_blocking(move || crate::digital_id::summary(&path, &password))
        .await
        .map_err(|e| e.to_string())?
}

/// Creates a self-signed digital ID and saves it at `path`.
#[tauri::command]
pub async fn digital_id_create(
    ids: State<'_, crate::digital_id::DigitalIds>,
    path: String,
    name: String,
    email: Option<String>,
    password: String,
) -> Result<feuillet_core::IdSummary, String> {
    let file = path.clone();
    let summary = tauri::async_runtime::spawn_blocking(move || {
        let bytes = feuillet_core::DigitalId::create(&name, email.as_deref(), &password)
            .map_err(crate::digital_id::message)?;
        std::fs::write(&file, bytes).map_err(|e| format!("could not save the digital ID: {e}"))?;
        crate::digital_id::summary(&file, &password)
    })
    .await
    .map_err(|e| e.to_string())??;
    ids.remember(&path);
    Ok(summary)
}

/// Signs the document with the digital ID at `id_path` and writes the
/// signed copy to `out_path`. The open document is left as it is.
#[tauri::command]
pub async fn sign_document(
    state: State<'_, AppState>,
    ids: State<'_, crate::digital_id::DigitalIds>,
    doc: DocId,
    id_path: String,
    password: String,
    options: feuillet_core::SignOptions,
    out_path: String,
) -> Result<(), String> {
    let engine = state.engine().map_err(|e| e.to_string())?;
    let path = id_path.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = crate::digital_id::load(&path, &password)?;
        let bytes = engine.sign(doc, &id, options).map_err(crate::digital_id::message)?;
        let tmp = format!("{out_path}.feuillet-signing");
        std::fs::write(&tmp, bytes).map_err(|e| format!("could not save the signed copy: {e}"))?;
        std::fs::rename(&tmp, &out_path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("could not save the signed copy: {e}")
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    ids.remember(&id_path);
    Ok(())
}

/// The digital signatures in the document's file, checked.
#[tauri::command]
pub async fn signatures(
    state: State<'_, AppState>,
    doc: DocId,
) -> Result<Vec<feuillet_core::SignatureInfo>, Error> {
    on_engine(state, move |e| e.signatures(doc)).await
}

/// Checks the document against PDF/A-2b.
#[tauri::command]
pub async fn pdfa_check(state: State<'_, AppState>, doc: DocId) -> Result<feuillet_core::PdfaReport, Error> {
    on_engine(state, move |e| e.pdfa_check(doc)).await
}

/// Converts the document to PDF/A-2b, as one undoable edit.
#[tauri::command]
pub async fn pdfa_convert(
    state: State<'_, AppState>,
    doc: DocId,
) -> Result<Edited<feuillet_core::PdfaReport>, Error> {
    on_engine(state, move |e| e.pdfa_convert(doc)).await
}

/// Set to stop the comparison running, if any.
#[derive(Default)]
pub struct CompareCancel(Arc<std::sync::atomic::AtomicBool>);

/// Compares document `old` with `new`; progress arrives as
/// `feuillet://compare-progress`.
#[tauri::command]
pub async fn compare_documents(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    cancel: State<'_, CompareCancel>,
    old: DocId,
    new: DocId,
) -> Result<feuillet_core::Comparison, Error> {
    use tauri::Emitter;
    let flag = cancel.0.clone();
    flag.store(false, std::sync::atomic::Ordering::Relaxed);
    on_engine(state, move |e| {
        e.compare(old, new, |p| drop(app.emit("feuillet://compare-progress", p)), &flag)
    })
    .await
}

#[tauri::command]
pub fn compare_cancel(cancel: State<'_, CompareCancel>) {
    cancel.0.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Off the main thread: asking the system which languages it reads can
/// take a while the first time.
#[tauri::command]
pub async fn ocr_status(app: tauri::AppHandle) -> Result<crate::ocr::ModelStatus, String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<crate::ocr::Ocr>().status())
        .await
        .map_err(|e| e.to_string())
}

/// Downloads the OCR models; progress arrives as `feuillet://ocr-progress`.
#[tauri::command]
pub async fn ocr_download(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || app.state::<crate::ocr::Ocr>().download(&app))
        .await
        .map_err(|e| e.to_string())?
}

/// Recognizes `pages` and lays their text over them, as one edit.
#[tauri::command]
pub async fn ocr_run(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    doc: DocId,
    pages: Vec<u32>,
    skip_text: bool,
    language: Option<String>,
) -> Result<crate::ocr::OcrReport, String> {
    let engine = state.engine().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<crate::ocr::Ocr>().run(&app, &engine, doc, pages, skip_text, language)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn ocr_cancel(ocr: State<'_, crate::ocr::Ocr>) {
    ocr.cancel();
}

/// The signature saved for reuse, if any.
#[tauri::command]
pub fn saved_signature(signature: State<'_, Signature>) -> Option<Vec<u8>> {
    signature.get()
}

#[tauri::command]
pub fn save_signature(signature: State<'_, Signature>, image: Vec<u8>) -> Result<(), String> {
    signature.save(&image)
}

#[tauri::command]
pub fn forget_signature(signature: State<'_, Signature>) {
    signature.forget();
}

#[tauri::command]
pub fn read_image_file(path: String) -> Result<Vec<u8>, String> {
    crate::signature::read_image(&path)
}

#[tauri::command]
pub async fn compress(
    state: State<'_, AppState>,
    doc: DocId,
    options: Compress,
) -> Result<Edited<CompressReport>, Error> {
    on_engine(state, move |e| e.compress(doc, options)).await
}

#[tauri::command]
pub async fn split(
    state: State<'_, AppState>,
    doc: DocId,
    parts: Vec<(Vec<u32>, std::path::PathBuf)>,
) -> Result<u32, Error> {
    on_engine(state, move |e| e.split(doc, parts)).await
}

#[tauri::command]
pub async fn hidden_data(state: State<'_, AppState>, doc: DocId) -> Result<SanitizeReport, Error> {
    on_engine(state, move |e| e.hidden_data(doc)).await
}

#[tauri::command]
pub async fn sanitize(
    state: State<'_, AppState>,
    doc: DocId,
    what: Sanitize,
) -> Result<Edited<SanitizeReport>, Error> {
    on_engine(state, move |e| e.sanitize(doc, what)).await
}

#[tauri::command]
pub async fn find_for_redaction(
    state: State<'_, AppState>,
    doc: DocId,
    sought: Vec<Sought>,
) -> Result<Findings, Error> {
    on_engine(state, move |e| e.find_for_redaction(doc, sought)).await
}

#[tauri::command]
pub async fn redact_areas(
    state: State<'_, AppState>,
    doc: DocId,
    areas: Vec<PageAreas>,
) -> Result<Edited<RedactReport>, Error> {
    on_engine(state, move |e| e.redact_areas(doc, areas)).await
}

#[tauri::command]
pub async fn redact_as_image(
    state: State<'_, AppState>,
    doc: DocId,
    page: u32,
    rects: Vec<Rect>,
) -> Result<Edited<RedactReport>, Error> {
    on_engine(state, move |e| e.redact_as_image(doc, page, rects)).await
}

#[tauri::command]
pub async fn security(state: State<'_, AppState>, doc: DocId) -> Result<Security, Error> {
    on_engine(state, move |e| e.security(doc)).await
}

#[tauri::command]
pub async fn unlock_permissions(
    state: State<'_, AppState>,
    doc: DocId,
    password: String,
) -> Result<Security, Error> {
    on_engine(state, move |e| e.unlock_permissions(doc, password)).await
}

#[tauri::command]
pub async fn set_protection(
    state: State<'_, AppState>,
    doc: DocId,
    protection: Protection,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.set_protection(doc, protection)).await
}

#[tauri::command]
pub async fn crop_pages(
    state: State<'_, AppState>,
    doc: DocId,
    pages: Vec<u32>,
    crop: Crop,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.crop_pages(doc, pages, crop)).await
}

#[tauri::command]
pub async fn content_box(state: State<'_, AppState>, doc: DocId, page: u32) -> Result<Option<Rect>, Error> {
    on_engine(state, move |e| e.content_box(doc, page)).await
}

#[tauri::command]
pub async fn page_boxes(state: State<'_, AppState>, doc: DocId, page: u32) -> Result<PageBoxes, Error> {
    on_engine(state, move |e| e.page_boxes(doc, page)).await
}

/// Makes the system's panels and standard menu items use `code` from the
/// next launch on (macOS reads the app's AppleLanguages setting at start).
/// Scripted runs, which have their own settings folder, leave it alone.
#[tauri::command]
pub fn native_language(code: String) -> Result<(), Error> {
    let valid = (2..=12).contains(&code.len()) && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !valid {
        return Err(Error::InvalidRequest(format!("{code} is not a language code")));
    }
    if std::env::var_os("FEUILLET_CONFIG_DIR").is_some() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSArray, NSString, NSUserDefaults};
        let defaults = NSUserDefaults::standardUserDefaults();
        let languages = NSArray::from_retained_slice(&[NSString::from_str(&code)]);
        unsafe { defaults.setObject_forKey(Some(&languages), &NSString::from_str("AppleLanguages")) };
    }
    Ok(())
}
