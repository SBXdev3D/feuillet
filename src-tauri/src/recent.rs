//! Recently opened files, with the page and zoom each was left at. Kept as
//! JSON in the app's config folder.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How many files the list keeps.
const LIMIT: usize = 12;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentFile {
    pub path: String,
    /// Zero-based page shown when the file was last closed.
    pub page: u32,
    /// "auto", "fit-width", "fit-page" or "custom".
    pub zoom_mode: String,
    /// The zoom, used when `zoom_mode` is "custom".
    pub zoom: f64,
    /// Seconds since 1970.
    pub opened_at: u64,
}

pub struct Recent {
    file: Option<PathBuf>,
    list: Mutex<Vec<RecentFile>>,
}

impl Recent {
    /// Loads the list from `file`; a missing or unreadable file gives an
    /// empty list. `None` keeps the list in memory only.
    pub fn load(file: Option<PathBuf>) -> Recent {
        let list = file
            .as_deref()
            .and_then(|f| fs::read(f).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        Recent { file, list: Mutex::new(list) }
    }

    /// The files that still exist, most recent first.
    pub fn list(&self) -> Vec<RecentFile> {
        self.lock().iter().filter(|r| Path::new(&r.path).is_file()).cloned().collect()
    }

    /// The saved view for `path`, if any.
    pub fn get(&self, path: &str) -> Option<RecentFile> {
        self.lock().iter().find(|r| r.path == path).cloned()
    }

    /// Puts `entry` first, replacing any older entry for the same path.
    pub fn remember(&self, mut entry: RecentFile) {
        entry.opened_at = now();
        let mut list = self.lock();
        list.retain(|r| r.path != entry.path);
        list.insert(0, entry);
        list.truncate(LIMIT);
        self.save(&list);
    }

    pub fn forget(&self, path: Option<&str>) {
        let mut list = self.lock();
        match path {
            Some(p) => list.retain(|r| r.path != p),
            None => list.clear(),
        }
        self.save(&list);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<RecentFile>> {
        self.list.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes through a temporary file, so a crash never leaves half a list.
    fn save(&self, list: &[RecentFile]) {
        let Some(file) = &self.file else { return };
        let write = || -> std::io::Result<()> {
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir)?;
            }
            let tmp = file.with_extension("json.tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(list)?)?;
            fs::rename(&tmp, file)
        };
        if let Err(err) = write() {
            eprintln!("feuillet: couldn't save the recent files list: {err}");
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &Path, page: u32) -> RecentFile {
        RecentFile {
            path: path.to_string_lossy().into_owned(),
            page,
            zoom_mode: "custom".into(),
            zoom: 1.5,
            opened_at: 0,
        }
    }

    #[test]
    fn remembers_views_across_loads() {
        let dir = std::env::temp_dir().join(format!("feuillet-recent-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.pdf"), dir.join("b.pdf"));
        fs::write(&a, b"%PDF").unwrap();
        fs::write(&b, b"%PDF").unwrap();
        let store = dir.join("cfg/recent.json");

        let recent = Recent::load(Some(store.clone()));
        recent.remember(entry(&a, 3));
        recent.remember(entry(&b, 0));
        recent.remember(entry(&a, 7)); // reopened: moves to the front

        let again = Recent::load(Some(store));
        let paths: Vec<_> = again.list().into_iter().map(|r| (r.path, r.page)).collect();
        assert_eq!(paths, [(a.to_string_lossy().into(), 7), (b.to_string_lossy().into(), 0)]);

        fs::remove_file(&b).unwrap(); // gone from disk: not listed
        assert_eq!(again.list().len(), 1);
        again.forget(None);
        assert!(again.list().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn keeps_a_limited_number() {
        let recent = Recent::load(None);
        for i in 0..20 {
            recent.remember(entry(Path::new(&format!("/x/{i}.pdf")), 0));
        }
        assert_eq!(recent.lock().len(), LIMIT);
        assert_eq!(recent.lock()[0].path, "/x/19.pdf");
    }
}
