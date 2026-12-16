//! The engine thread.
//!
//! PDFium is not thread-safe, so one dedicated thread owns it and every open
//! document. Other threads send it jobs through a queue and wait for the reply.
//! Jobs run strictly in order.

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;

use pdfium_render::prelude::{PdfDocument, Pdfium};

use crate::error::{Error, Result};

/// Identifies an open document for the lifetime of the engine.
pub type DocId = u32;

/// A unit of work run on the engine thread.
type Job = Box<dyn for<'p> FnOnce(&mut Workspace<'p>) + Send + 'static>;

/// PDFium's bindings are a process-wide global, so only one engine may ever run.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Handle to the engine thread. Cheap to share behind an `Arc`; every method
/// blocks the calling thread until the engine replies.
pub struct Engine {
    queue: mpsc::Sender<Job>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// Everything the engine thread owns. Only reachable from inside a job.
pub(crate) struct Workspace<'p> {
    #[allow(dead_code)] // used from Phase 2 on (rendering, new documents)
    pub(crate) pdfium: &'p Pdfium,
    pub(crate) docs: HashMap<DocId, OpenDocument<'p>>,
    next_id: DocId,
}

pub(crate) struct OpenDocument<'p> {
    pub(crate) pdf: PdfDocument<'p>,
    pub(crate) path: Option<PathBuf>,
    /// Bumped by every edit, so the UI can tell which page images are stale.
    pub(crate) rev: u64,
}

impl<'p> Workspace<'p> {
    pub(crate) fn insert(&mut self, doc: OpenDocument<'p>) -> DocId {
        self.next_id += 1;
        self.docs.insert(self.next_id, doc);
        self.next_id
    }

    pub(crate) fn doc(&self, id: DocId) -> Result<&OpenDocument<'p>> {
        self.docs.get(&id).ok_or(Error::UnknownDocument(id))
    }
}

impl Engine {
    /// Loads the PDFium shared library at `library` and starts the engine thread.
    ///
    /// Can succeed only once per process.
    pub fn start(library: impl AsRef<Path>) -> Result<Engine> {
        if STARTED.swap(true, Ordering::SeqCst) {
            return Err(Error::EngineAlreadyStarted);
        }

        let library = library.as_ref().to_path_buf();
        let (queue, jobs) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);

        let thread = std::thread::Builder::new().name("feuillet-engine".into()).spawn(move || {
            let bindings = match Pdfium::bind_to_library(&library) {
                Ok(bindings) => bindings,
                Err(err) => {
                    let _ = ready_tx.send(Err(Error::PdfiumLoad {
                        path: library.display().to_string(),
                        reason: format!("{err:?}"),
                    }));
                    return;
                }
            };
            let pdfium = Pdfium::new(bindings);
            let _ = ready_tx.send(Ok(()));

            let mut ws = Workspace { pdfium: &pdfium, docs: HashMap::new(), next_id: 0 };
            // Ends when every Engine handle is gone and the queue closes.
            for job in jobs {
                // A panicking job drops its reply sender, so the caller gets
                // `JobFailed`; the engine itself keeps running.
                let _ = catch_unwind(AssertUnwindSafe(|| job(&mut ws)));
            }
            // Documents must close before PDFium shuts down.
            ws.docs.clear();
        })?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Engine { queue, thread: Mutex::new(Some(thread)) }),
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            Err(_) => Err(Error::EngineStopped),
        }
    }

    /// Runs `f` on the engine thread and waits for its result.
    pub(crate) fn call<R, F>(&self, f: F) -> Result<R>
    where
        R: Send + 'static,
        F: for<'p> FnOnce(&mut Workspace<'p>) -> Result<R> + Send + 'static,
    {
        let (reply_tx, reply_rx) = mpsc::sync_channel::<Result<R>>(1);
        let job: Job = Box::new(move |ws| {
            let _ = reply_tx.send(f(ws));
        });
        self.queue.send(job).map_err(|_| Error::EngineStopped)?;
        reply_rx.recv().map_err(|_| Error::JobFailed)?
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // Close the queue by swapping in a dead sender, then wait for the thread.
        let (dead, _) = mpsc::channel();
        drop(std::mem::replace(&mut self.queue, dead));
        if let Some(thread) = self.thread.lock().ok().and_then(|mut t| t.take()) {
            let _ = thread.join();
        }
    }
}
