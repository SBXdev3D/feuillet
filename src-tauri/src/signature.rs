//! The signature saved for reuse: one image in the app's config folder.

use std::fs;
use std::path::PathBuf;

/// Signatures larger than this are refused.
const MAX_BYTES: usize = 8 * 1024 * 1024;

pub struct Signature {
    file: Option<PathBuf>,
}

impl Signature {
    pub fn new(file: Option<PathBuf>) -> Signature {
        Signature { file }
    }

    pub fn get(&self) -> Option<Vec<u8>> {
        self.file.as_deref().and_then(|f| fs::read(f).ok())
    }

    pub fn save(&self, image: &[u8]) -> Result<(), String> {
        if image.is_empty() || image.len() > MAX_BYTES {
            return Err("the signature image must be under 8 MB".into());
        }
        let Some(file) = &self.file else { return Err("no folder to keep the signature in".into()) };
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, image).map_err(|e| e.to_string())?;
        fs::rename(&tmp, file).map_err(|e| e.to_string())
    }

    pub fn forget(&self) {
        if let Some(file) = &self.file {
            let _ = fs::remove_file(file);
        }
    }
}

/// Reads an image file chosen for a signature.
pub fn read_image(path: &str) -> Result<Vec<u8>, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    if meta.len() as usize > MAX_BYTES {
        return Err("the image must be under 8 MB".into());
    }
    fs::read(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_reads_and_forgets() {
        let dir = std::env::temp_dir().join(format!("feuillet-sig-{}", std::process::id()));
        let s = Signature::new(Some(dir.join("sub").join("signature.img")));
        assert_eq!(s.get(), None);
        s.save(b"png bytes").unwrap();
        assert_eq!(s.get().as_deref(), Some(&b"png bytes"[..]));
        assert!(s.save(&[]).is_err());
        s.forget();
        assert_eq!(s.get(), None);
        let _ = fs::remove_dir_all(dir);
    }
}
