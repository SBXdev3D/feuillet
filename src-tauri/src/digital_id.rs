//! Digital IDs for signing: the last one used is remembered by its path,
//! never its password.

use std::fs;
use std::path::PathBuf;

use feuillet_core::{DigitalId, IdSummary};

/// Digital ID files larger than this are refused.
const MAX_BYTES: u64 = 1024 * 1024;

pub struct DigitalIds {
    /// Where the last used ID's path is kept.
    file: Option<PathBuf>,
}

impl DigitalIds {
    pub fn new(file: Option<PathBuf>) -> DigitalIds {
        DigitalIds { file }
    }

    pub fn last(&self) -> Option<String> {
        let path = fs::read_to_string(self.file.as_ref()?).ok()?;
        let path = path.trim();
        (!path.is_empty() && fs::metadata(path).is_ok()).then(|| path.to_string())
    }

    pub fn remember(&self, path: &str) {
        if let Some(file) = &self.file {
            if let Some(dir) = file.parent() {
                let _ = fs::create_dir_all(dir);
            }
            let _ = fs::write(file, path);
        }
    }
}

/// Reads the digital ID at `path`.
pub fn load(path: &str, password: &str) -> Result<DigitalId, String> {
    let size = fs::metadata(path).map_err(|e| format!("could not read {path}: {e}"))?.len();
    if size > MAX_BYTES {
        return Err("this file is too large to be a digital ID".into());
    }
    let bytes = fs::read(path).map_err(|e| format!("could not read {path}: {e}"))?;
    DigitalId::from_pkcs12(&bytes, password).map_err(message)
}

/// The error's message, without the "invalid request" prefix meant for logs.
pub fn message(e: feuillet_core::Error) -> String {
    match e {
        feuillet_core::Error::InvalidRequest(m) => m,
        other => other.to_string(),
    }
}

pub fn summary(path: &str, password: &str) -> Result<IdSummary, String> {
    load(path, password).map(|id| id.summary())
}
