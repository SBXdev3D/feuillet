//! OCR in the app: the recognition models, downloaded on first use from
//! Feuillet's GitHub release and checked against their SHA-256, and the job
//! that recognizes pages one by one, reporting progress, until done or
//! cancelled.

use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use feuillet_core::{DocId, DocState, Engine, OcrModels};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

const BASE: &str = "https://github.com/SBXdev3D/feuillet/releases/download/ocr-models-1/";

/// The two model files: name, SHA-256, size in bytes.
const FILES: [(&str, &str, u64); 2] = [
    ("text-detection.onnx", "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe", 2_499_479),
    ("text-recognition.onnx", "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5", 9_713_177),
];

pub struct Ocr {
    dir: Option<PathBuf>,
    models: Mutex<Option<Arc<OcrModels>>>,
    languages: OnceLock<Vec<String>>,
    busy: AtomicBool,
    cancel: AtomicBool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub installed: bool,
    /// Download size of both files.
    pub bytes: u64,
    /// Languages the system's own engine reads, needing no download.
    pub languages: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    /// "download" or "recognize".
    stage: &'static str,
    done: u64,
    total: u64,
    /// The page being recognized, zero-based.
    page: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrReport {
    /// Pages that got a text layer.
    pub pages: u32,
    /// Pages left alone because they already had text.
    pub skipped: u32,
    pub words: u32,
    /// The document's state after the edit; none when nothing was written.
    pub state: Option<DocState>,
}

impl Ocr {
    pub fn new(dir: Option<PathBuf>) -> Ocr {
        Ocr {
            dir,
            models: Mutex::new(None),
            languages: OnceLock::new(),
            busy: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        }
    }

    fn dir(&self) -> Result<&PathBuf, String> {
        self.dir.as_ref().ok_or_else(|| "no folder to keep the OCR models in".to_string())
    }

    pub fn status(&self) -> ModelStatus {
        let installed = self.dir.as_ref().is_some_and(|d| {
            FILES.iter().all(|(name, _, size)| fs::metadata(d.join(name)).is_ok_and(|m| m.len() == *size))
        });
        let languages = self.languages.get_or_init(crate::system_ocr::languages).clone();
        ModelStatus { installed, bytes: FILES.iter().map(|f| f.2).sum(), languages }
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    /// Downloads the models that are missing or damaged.
    pub fn download(&self, app: &AppHandle) -> Result<(), String> {
        let dir = self.dir()?.clone();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let _guard = self.start()?;
        let total: u64 = FILES.iter().map(|f| f.2).sum();
        let mut done = 0;
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
            .build()
            .into();
        for (name, sha, size) in FILES {
            let path = dir.join(name);
            if fs::metadata(&path).is_ok_and(|m| m.len() == size) && hash_file(&path).as_deref() == Ok(sha) {
                done += size;
                continue;
            }
            let tmp = dir.join(format!("{name}.part"));
            let result = (|| {
                let mut response = agent
                    .get(&format!("{BASE}{name}"))
                    .call()
                    .map_err(|e| format!("could not download {name}: {e}"))?;
                let mut reader = response.body_mut().as_reader();
                let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
                let mut hasher = Sha256::new();
                let mut buf = vec![0u8; 64 * 1024];
                let mut got = 0u64;
                loop {
                    if self.cancel.load(Ordering::SeqCst) {
                        return Err("cancelled".to_string());
                    }
                    let n = reader.read(&mut buf).map_err(|e| format!("could not download {name}: {e}"))?;
                    if n == 0 {
                        break;
                    }
                    got += n as u64;
                    if got > size {
                        return Err(format!("{name} is larger than expected"));
                    }
                    hasher.update(&buf[..n]);
                    file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                    let _ = app.emit(
                        "feuillet://ocr-progress",
                        Progress { stage: "download", done: done + got, total, page: None },
                    );
                }
                file.sync_all().map_err(|e| e.to_string())?;
                if hex(&hasher.finalize()) != sha {
                    return Err(format!("{name} did not match its checksum; try again"));
                }
                fs::rename(&tmp, &path).map_err(|e| e.to_string())
            })();
            if result.is_err() {
                let _ = fs::remove_file(&tmp);
            }
            result?;
            done += size;
        }
        Ok(())
    }

    /// Recognizes `pages` of `doc` and lays the text over them, as one edit:
    /// with the system's engine reading `language` when one is given, with
    /// the downloaded Latin models otherwise.
    pub fn run(
        &self,
        app: &AppHandle,
        engine: &Engine,
        doc: DocId,
        pages: Vec<u32>,
        skip_text: bool,
        language: Option<String>,
    ) -> Result<OcrReport, String> {
        let _guard = self.start()?;
        let models = if language.is_none() { Some(self.models()?) } else { None };
        let total = pages.len() as u64;
        let mut found = Vec::new();
        let mut skipped = 0;
        for (i, &page) in pages.iter().enumerate() {
            if self.cancel.load(Ordering::SeqCst) {
                return Err("cancelled".to_string());
            }
            let _ = app.emit(
                "feuillet://ocr-progress",
                Progress { stage: "recognize", done: i as u64, total, page: Some(page) },
            );
            if skip_text && engine.page_has_text(doc, page).map_err(|e| e.to_string())? {
                skipped += 1;
                continue;
            }
            let image = engine.ocr_image(doc, page).map_err(|e| e.to_string())?;
            let words = match (&models, &language) {
                (Some(models), _) => models.recognize(&image).map_err(|e| e.to_string())?,
                (None, Some(language)) => crate::system_ocr::recognize(&image, language)?,
                (None, None) => unreachable!("models are loaded when no language is given"),
            };
            if !words.is_empty() {
                found.push((page, words));
            }
        }
        if self.cancel.load(Ordering::SeqCst) {
            return Err("cancelled".to_string());
        }
        let _ = app
            .emit("feuillet://ocr-progress", Progress { stage: "recognize", done: total, total, page: None });
        let pages_done = found.len() as u32;
        if found.is_empty() {
            return Ok(OcrReport { pages: 0, skipped, words: 0, state: None });
        }
        let edited = engine.add_text_layer(doc, found).map_err(|e| e.to_string())?;
        Ok(OcrReport { pages: pages_done, skipped, words: edited.value, state: Some(edited.state) })
    }

    /// The models, loaded on first use after checking the files.
    fn models(&self) -> Result<Arc<OcrModels>, String> {
        let mut slot = self.models.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = slot.as_ref() {
            return Ok(m.clone());
        }
        let dir = self.dir()?;
        for (name, sha, _) in FILES {
            if hash_file(&dir.join(name)).as_deref() != Ok(sha) {
                return Err("the OCR models are missing or damaged: download them again".into());
            }
        }
        let m = Arc::new(
            OcrModels::load(&dir.join(FILES[0].0), &dir.join(FILES[1].0)).map_err(|e| e.to_string())?,
        );
        *slot = Some(m.clone());
        Ok(m)
    }

    /// Marks a job as running until the guard drops; one at a time.
    fn start(&self) -> Result<Busy<'_>, String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("OCR is already running".into());
        }
        self.cancel.store(false, Ordering::SeqCst);
        Ok(Busy(&self.busy))
    }
}

struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn hash_file(path: &std::path::Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    Ok(hex(&Sha256::digest(&bytes)))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
