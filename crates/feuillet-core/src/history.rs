//! Undo/redo, dirty state and saving.
//!
//! Undo keeps whole-document snapshots: before each edit the engine saves the
//! document to bytes and pushes them on the undo stack. Undo reloads the bytes
//! from before the edit, redo the bytes from after it. This is always correct,
//! whatever the edit did. Snapshots share their unchanged parts (see
//! `snapshot`), so on a large file each step costs about what it changed.
//!
//! Saving writes to a temporary file next to the original and renames it over
//! the original, so a crash never leaves a half-written PDF.

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::document::DocInfo;
use crate::engine::{DocId, Engine, OpenDocument, Workspace};
use crate::error::{Error, Result};
use crate::snapshot::{ChunkStore, Snapshot};

/// Undo steps kept per document.
pub const MAX_UNDO_STEPS: usize = 30;
/// Snapshot bytes kept per document, shared parts counted once; the oldest
/// steps go first.
pub const MAX_UNDO_BYTES: usize = 512 * 1024 * 1024;

/// A document's edit state, returned by every edit, undo and redo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocState {
    pub rev: u64,
    /// Pages whose images changed. `None` means every page, and possibly the
    /// page count: the UI should fetch [`DocInfo`] again.
    pub changed: Option<Vec<u32>>,
    pub dirty: bool,
    pub can_undo: bool,
    pub can_redo: bool,
}

/// The result of an edit that also returns a value, such as the index of a new
/// annotation.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Edited<T> {
    pub state: DocState,
    pub value: T,
}

struct Step {
    bytes: Snapshot,
    /// The state id these bytes belong to.
    state: u64,
    /// Pages that differ between this step and its neighbour.
    changed: Option<Vec<u32>>,
}

#[derive(Default)]
pub(crate) struct History {
    undo: VecDeque<Step>,
    redo: Vec<Step>,
    /// Identifies the document's current content. Every edit gets a new one;
    /// undo and redo go back to earlier ones.
    state: u64,
    next_state: u64,
    /// The state that matches the file on disk, if any.
    saved: Option<u64>,
    chunks: ChunkStore,
}

impl History {
    pub(crate) fn new() -> History {
        History { saved: Some(0), next_state: 1, ..Default::default() }
    }

    /// Nothing on disk matches the document (it was made in memory).
    pub(crate) fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    pub(crate) fn dirty(&self) -> bool {
        self.saved != Some(self.state)
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn record(&mut self, before: &[u8], changed: Option<Vec<u32>>) {
        self.redo.clear();
        let bytes = self.chunks.snapshot(before);
        self.undo.push_back(Step { bytes, state: self.state, changed });
        self.state = self.next_state;
        self.next_state += 1;
        while self.undo.len() > MAX_UNDO_STEPS
            || (self.undo.len() > 1 && self.chunks.held_bytes() > MAX_UNDO_BYTES)
        {
            self.undo.pop_front();
        }
    }

    /// Memory the undo and redo steps hold, shared parts counted once.
    pub(crate) fn held_bytes(&self) -> usize {
        self.chunks.held_bytes()
    }
}

impl OpenDocument<'_> {
    pub(crate) fn state(&self, changed: Option<Vec<u32>>) -> DocState {
        DocState {
            rev: self.rev,
            changed,
            dirty: self.dirty(),
            can_undo: self.history.can_undo(),
            can_redo: self.history.can_redo(),
        }
    }
}

impl<'p> Workspace<'p> {
    /// Runs one edit on `id`. `f` returns its value and the pages it changed
    /// (`None`: all of them). The document is snapshotted first; if `f` fails,
    /// it is restored from the snapshot, so a failed edit changes nothing.
    pub(crate) fn edit<R>(
        &mut self,
        id: DocId,
        f: impl FnOnce(&mut OpenDocument<'p>) -> Result<(R, Option<Vec<u32>>)>,
    ) -> Result<Edited<R>> {
        let pdfium = self.pdfium;
        let doc = self.doc_mut(id)?;
        let before = doc.pdf.save_to_bytes()?;
        match f(doc) {
            Ok((value, changed)) => {
                doc.history.record(&before, changed.clone());
                doc.rev += 1;
                Ok(Edited { state: doc.state(changed), value })
            }
            Err(err) => {
                // The edit may have got halfway; put the document back.
                doc.pdf = pdfium.load_pdf_from_byte_vec(before, doc.password.as_deref())?;
                doc.rev += 1;
                Err(err)
            }
        }
    }

    fn step(&mut self, id: DocId, back: bool) -> Result<DocState> {
        let pdfium = self.pdfium;
        let doc = self.doc_mut(id)?;
        let h = &mut doc.history;
        let step = if back { h.undo.pop_back() } else { h.redo.pop() };
        let Some(step) = step else {
            return Err(Error::InvalidRequest(format!("nothing to {}", if back { "undo" } else { "redo" })));
        };
        let current = match doc.pdf.save_to_bytes() {
            Ok(bytes) => bytes,
            Err(err) => {
                // Leave the history as it was.
                if back {
                    doc.history.undo.push_back(step)
                } else {
                    doc.history.redo.push(step)
                }
                return Err(err.into());
            }
        };
        let pdf = match pdfium.load_pdf_from_byte_vec(step.bytes.to_vec(), doc.password.as_deref()) {
            Ok(pdf) => pdf,
            Err(err) => {
                if back {
                    doc.history.undo.push_back(step)
                } else {
                    doc.history.redo.push(step)
                }
                return Err(err.into());
            }
        };
        let h = &mut doc.history;
        let here = Step { bytes: h.chunks.snapshot(&current), state: h.state, changed: step.changed.clone() };
        if back {
            h.redo.push(here)
        } else {
            h.undo.push_back(here)
        }
        h.state = step.state;
        doc.pdf = pdf;
        doc.rev += 1;
        Ok(doc.state(step.changed))
    }
}

impl Engine {
    pub fn undo(&self, doc: DocId) -> Result<DocState> {
        self.call(move |ws| ws.step(doc, true))
    }

    pub fn redo(&self, doc: DocId) -> Result<DocState> {
        self.call(move |ws| ws.step(doc, false))
    }

    /// The current edit state, with nothing marked as changed.
    pub fn doc_state(&self, doc: DocId) -> Result<DocState> {
        self.call(move |ws| Ok(ws.doc(doc)?.state(Some(vec![]))))
    }

    /// Saves over the file the document was opened from.
    pub fn save(&self, doc: DocId) -> Result<DocState> {
        let (bytes, path, state) = self.call(move |ws| {
            let d = ws.doc(doc)?;
            let path = d
                .path
                .clone()
                .ok_or_else(|| Error::InvalidRequest("this document has no file yet; use Save As".into()))?;
            Ok((protected_bytes(ws.pdfium, d)?, path, d.history.state))
        })?;
        // Write on the calling thread, so the engine keeps rendering meanwhile.
        write_atomic(&path, &bytes)?;
        self.call(move |ws| {
            let d = ws.doc_mut(doc)?;
            d.history.saved = Some(state);
            d.protection_saved = true;
            rebase(d, bytes);
            Ok(d.state(Some(vec![])))
        })
    }

    /// Saves to a new file, which becomes the document's file from now on.
    pub fn save_as(&self, doc: DocId, path: impl AsRef<Path>) -> Result<DocInfo> {
        let path = path.as_ref().to_path_buf();
        let (bytes, state) = self.call(move |ws| {
            let d = ws.doc(doc)?;
            Ok((protected_bytes(ws.pdfium, d)?, d.history.state))
        })?;
        write_atomic(&path, &bytes)?;
        self.call(move |ws| {
            let d = ws.doc_mut(doc)?;
            d.path = Some(path);
            d.history.saved = Some(state);
            d.protection_saved = true;
            rebase(d, bytes);
            crate::document::doc_info(doc, d)
        })
    }

    /// Open documents with unsaved changes.
    pub fn dirty_documents(&self) -> Result<Vec<DocId>> {
        self.call(|ws| Ok(ws.docs.iter().filter(|(_, d)| d.dirty()).map(|(id, _)| *id).collect()))
    }

    /// Memory held by the document's undo and redo steps, in bytes. For
    /// diagnostics and tests.
    #[doc(hidden)]
    pub fn undo_memory(&self, doc: DocId) -> Result<usize> {
        self.call(move |ws| Ok(ws.doc(doc)?.history.held_bytes()))
    }

    /// The document as it is now, as PDF bytes: what Save would write.
    pub fn to_bytes(&self, doc: DocId) -> Result<Vec<u8>> {
        self.call(move |ws| saved_bytes(ws.pdfium, ws.doc(doc)?))
    }
}

/// The file to write for `d`. Objects nothing refers to any more, such as a
/// deleted page or a removed image, are left out. A signed file gets its
/// changes appended instead, so its signatures stay valid.
fn saved_bytes(pdfium: &pdfium_render::prelude::Pdfium, d: &OpenDocument<'_>) -> Result<Vec<u8>> {
    let current = d.pdf.save_to_bytes()?;
    if let Some(base) = &d.signed_base
        && let Ok(bytes) = crate::incremental::update(base, &current, d.password.as_deref())
    {
        return Ok(bytes);
    }
    Ok(crate::lowlevel::cleaned(pdfium, current, d.password.as_deref()))
}

/// What Save writes: the saved bytes with the chosen protection applied.
fn protected_bytes(pdfium: &pdfium_render::prelude::Pdfium, d: &OpenDocument<'_>) -> Result<Vec<u8>> {
    let bytes = saved_bytes(pdfium, d)?;
    match &d.protection {
        Some(p) => crate::security::protect(&bytes, d.password.as_deref(), p),
        None => Ok(bytes),
    }
}

/// After saving a signed file, later saves are appended to what was written.
fn rebase(d: &mut OpenDocument<'_>, bytes: Vec<u8>) {
    if d.signed_base.is_some() || crate::incremental::has_signature(&bytes) {
        d.signed_base = Some(std::sync::Arc::new(bytes));
    }
}

/// Writes `bytes` to a temporary file in `path`'s folder, flushes it to disk,
/// then renames it over `path`. Keeps the original file's permissions.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| Error::InvalidRequest(format!("{} is not a file path", path.display())))?;
    let dir = match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let tmp = (0..100)
        .map(|n| dir.join(format!(".{}.feuillet-{}-{n}.tmp", name.to_string_lossy(), std::process::id())))
        .find(|p| !p.exists())
        .ok_or_else(|| Error::InvalidRequest("could not pick a temporary file name".into()))?;

    let result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create_new(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        if let Ok(meta) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, meta.permissions())?;
        }
        std::fs::rename(&tmp, path)?;
        // Make the rename itself durable.
        #[cfg(unix)]
        if let Ok(d) = std::fs::File::open(&dir) {
            let _ = d.sync_all();
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(result?)
}
