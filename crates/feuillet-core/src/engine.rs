//! The engine thread.
//!
//! PDFium is not thread-safe, so one dedicated thread owns it and every open
//! document. Other threads queue jobs and wait for the reply.
//!
//! The queue has three lanes, served in this order:
//! 1. **commands**: opening, edits, text, search. These jump ahead of rendering.
//! 2. **previews**: low-resolution page images, so every visible page shows quickly.
//! 3. **renders**: sharp page images and tiles.
//!
//! Render jobs are tagged with their page. The UI says which pages it still
//! wants ([`Engine::set_wanted_pages`]); queued renders for other pages are
//! dropped and their callers get [`Error::Cancelled`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread::JoinHandle;

use pdfium_render::prelude::{PdfDocument, Pdfium};

use crate::error::{Error, Result};
use crate::render::TileCache;

/// Identifies an open document for the lifetime of the engine.
pub type DocId = u32;

/// A unit of work for the engine thread. It receives `None` when it was
/// cancelled before it could run, and must then reply with an error.
type Job = Box<dyn for<'p> FnOnce(Option<&mut Workspace<'p>>) + Send + 'static>;

/// PDFium's bindings are a process-wide global, so only one engine may ever run.
static STARTED: AtomicBool = AtomicBool::new(false);

/// Handle to the engine thread. Share it behind an `Arc`; every method blocks
/// the calling thread until the engine replies.
pub struct Engine {
    queue: Arc<Queue>,
    thread: Mutex<Option<JoinHandle<()>>>,
    pub(crate) tiles: Mutex<TileCache>,
}

/// Everything the engine thread owns. Only reachable from inside a job.
pub(crate) struct Workspace<'p> {
    pub(crate) pdfium: &'p Pdfium,
    pub(crate) docs: HashMap<DocId, OpenDocument<'p>>,
    next_id: DocId,
    /// Written as the author (/T) of new annotations and replies.
    pub(crate) author: Option<String>,
}

pub(crate) struct OpenDocument<'p> {
    pub(crate) pdf: PdfDocument<'p>,
    pub(crate) path: Option<PathBuf>,
    /// Kept so undo and redo can reload encrypted snapshots.
    pub(crate) password: Option<String>,
    /// Bumped by every edit, undo and redo, so the UI can tell which page
    /// images are stale.
    pub(crate) rev: u64,
    pub(crate) history: crate::history::History,
    /// For a digitally signed file: the file as last opened or saved. Saves
    /// are appended to it, so the signatures stay valid.
    pub(crate) signed_base: Option<std::sync::Arc<Vec<u8>>>,
    /// The file was damaged and opened after a repair, with this many pages.
    pub(crate) repaired: Option<u32>,
    /// Protection applied to every save from now on (see `security`).
    pub(crate) protection: Option<crate::security::Protection>,
    /// The protection above has been saved.
    pub(crate) protection_saved: bool,
}

impl OpenDocument<'_> {
    /// Unsaved edits, or protection chosen but not saved.
    pub(crate) fn dirty(&self) -> bool {
        self.history.dirty() || (self.protection.is_some() && !self.protection_saved)
    }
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

    pub(crate) fn doc_mut(&mut self, id: DocId) -> Result<&mut OpenDocument<'p>> {
        self.docs.get_mut(&id).ok_or(Error::UnknownDocument(id))
    }
}

/// Which lane a render job goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RenderLane {
    Preview,
    Sharp,
}

struct RenderJob {
    doc: DocId,
    page: u32,
    job: Job,
}

#[derive(Default)]
struct Lanes {
    commands: VecDeque<Job>,
    previews: VecDeque<RenderJob>,
    renders: VecDeque<RenderJob>,
    /// Pages the UI still wants rendered, per document. No entry: all pages.
    wanted: HashMap<DocId, HashSet<u32>>,
    closed: bool,
}

impl Lanes {
    fn is_wanted(&self, doc: DocId, page: u32) -> bool {
        self.wanted.get(&doc).is_none_or(|pages| pages.contains(&page))
    }

    /// Removes queued renders that are no longer wanted.
    fn take_unwanted(&mut self) -> Vec<Job> {
        let mut dropped = Vec::new();
        for lane in [&mut self.previews, &mut self.renders] {
            let mut kept = VecDeque::with_capacity(lane.len());
            for job in lane.drain(..) {
                let wanted = self.wanted.get(&job.doc).is_none_or(|pages| pages.contains(&job.page));
                if wanted {
                    kept.push_back(job);
                } else {
                    dropped.push(job.job);
                }
            }
            *lane = kept;
        }
        dropped
    }
}

struct Queue {
    lanes: Mutex<Lanes>,
    ready: Condvar,
}

impl Queue {
    fn lock(&self) -> std::sync::MutexGuard<'_, Lanes> {
        // A job never panics while holding this lock, so poisoning can't leave
        // the queue in a half-updated state.
        self.lanes.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn push(&self, f: impl FnOnce(&mut Lanes)) -> Result<()> {
        let mut lanes = self.lock();
        if lanes.closed {
            return Err(Error::EngineStopped);
        }
        f(&mut lanes);
        drop(lanes);
        self.ready.notify_one();
        Ok(())
    }

    /// Blocks until there is a job to run; `None` once the queue is closed.
    fn next(&self) -> Option<Job> {
        let mut lanes = self.lock();
        loop {
            if lanes.closed {
                return None;
            }
            if let Some(job) = lanes.commands.pop_front() {
                return Some(job);
            }
            for lane in [RenderLane::Preview, RenderLane::Sharp] {
                loop {
                    let next = match lane {
                        RenderLane::Preview => lanes.previews.pop_front(),
                        RenderLane::Sharp => lanes.renders.pop_front(),
                    };
                    let Some(job) = next else { break };
                    if lanes.is_wanted(job.doc, job.page) {
                        return Some(job.job);
                    }
                    (job.job)(None);
                }
            }
            lanes = self.ready.wait(lanes).unwrap_or_else(|e| e.into_inner());
        }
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
        let queue = Arc::new(Queue { lanes: Mutex::new(Lanes::default()), ready: Condvar::new() });
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<()>>(1);

        let thread_queue = Arc::clone(&queue);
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

            let mut ws = Workspace { pdfium: &pdfium, docs: HashMap::new(), next_id: 0, author: None };
            while let Some(job) = thread_queue.next() {
                // A panicking job drops its reply sender, so the caller gets
                // `JobFailed`; the engine itself keeps running.
                let _ = catch_unwind(AssertUnwindSafe(|| job(Some(&mut ws))));
            }
            // Documents must close before PDFium shuts down.
            ws.docs.clear();
        })?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Engine {
                queue,
                thread: Mutex::new(Some(thread)),
                tiles: Mutex::new(TileCache::new(crate::render::DEFAULT_CACHE_BYTES)),
            }),
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            Err(_) => Err(Error::EngineStopped),
        }
    }

    /// Runs `f` on the engine thread, ahead of any queued rendering, and waits
    /// for its result.
    pub(crate) fn call<R, F>(&self, f: F) -> Result<R>
    where
        R: Send + 'static,
        F: for<'p> FnOnce(&mut Workspace<'p>) -> Result<R> + Send + 'static,
    {
        let (job, reply) = make_job(f);
        self.queue.push(|lanes| lanes.commands.push_back(job))?;
        reply.recv().map_err(|_| Error::JobFailed)?
    }

    /// Queues a render of one page in the given lane and waits for it. Returns
    /// [`Error::Cancelled`] if the page stops being wanted before it runs.
    pub(crate) fn call_render<R, F>(&self, doc: DocId, page: u32, lane: RenderLane, f: F) -> Result<R>
    where
        R: Send + 'static,
        F: for<'p> FnOnce(&mut Workspace<'p>) -> Result<R> + Send + 'static,
    {
        let (job, reply) = make_job(f);
        let mut cancelled = None;
        self.queue.push(|lanes| {
            if !lanes.is_wanted(doc, page) {
                cancelled = Some(job);
                return;
            }
            let job = RenderJob { doc, page, job };
            match lane {
                RenderLane::Preview => lanes.previews.push_back(job),
                RenderLane::Sharp => lanes.renders.push_back(job),
            }
        })?;
        if let Some(job) = cancelled {
            job(None);
        }
        reply.recv().map_err(|_| Error::JobFailed)?
    }

    /// Tells the engine which pages of `doc` the UI is showing. Queued renders
    /// of any other page are cancelled. `None` means every page is wanted.
    pub fn set_wanted_pages(&self, doc: DocId, pages: Option<HashSet<u32>>) {
        let dropped = {
            let mut lanes = self.queue.lock();
            match pages {
                Some(pages) => lanes.wanted.insert(doc, pages),
                None => lanes.wanted.remove(&doc),
            };
            lanes.take_unwanted()
        };
        for job in dropped {
            job(None);
        }
    }

    /// Forgets a closed document's queue state and cached images.
    pub(crate) fn forget(&self, doc: DocId) {
        self.set_wanted_pages(doc, Some(HashSet::new()));
        self.queue.lock().wanted.remove(&doc);
        self.tiles.lock().unwrap_or_else(|e| e.into_inner()).remove_doc(doc);
    }
}

/// Wraps `f` as a job and returns the receiver for its result.
fn make_job<R, F>(f: F) -> (Job, mpsc::Receiver<Result<R>>)
where
    R: Send + 'static,
    F: for<'p> FnOnce(&mut Workspace<'p>) -> Result<R> + Send + 'static,
{
    let (tx, rx) = mpsc::sync_channel::<Result<R>>(1);
    let job: Job = Box::new(move |ws| {
        let _ = tx.send(match ws {
            Some(ws) => f(ws),
            None => Err(Error::Cancelled),
        });
    });
    (job, rx)
}

impl Drop for Engine {
    fn drop(&mut self) {
        let pending = {
            let mut lanes = self.queue.lock();
            lanes.closed = true;
            let mut pending: Vec<Job> = lanes.commands.drain(..).collect();
            pending.extend(lanes.previews.drain(..).map(|j| j.job));
            pending.extend(lanes.renders.drain(..).map(|j| j.job));
            pending
        };
        self.queue.ready.notify_all();
        for job in pending {
            job(None);
        }
        if let Some(thread) = self.thread.lock().ok().and_then(|mut t| t.take()) {
            let _ = thread.join();
        }
    }
}
