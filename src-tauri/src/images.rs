//! Reading image files for "New PDF from Images" and "Insert Images". HEIC
//! and AVIF photos (what iPhones take) are converted to JPEG first with
//! macOS's own `sips`; elsewhere they are refused with a message.

use std::path::Path;

use feuillet_core::{DocId, DocInfo, DocState, Error, ImageLayout};
use tauri::State;

use crate::commands::on_engine;
use crate::state::AppState;

/// Largest image file read.
const MAX_FILE: u64 = 100 << 20;

#[tauri::command]
pub async fn images_to_pdf(
    state: State<'_, AppState>,
    paths: Vec<String>,
    layout: ImageLayout,
) -> Result<DocInfo, Error> {
    on_engine(state, move |e| e.images_to_pdf(read_all(&paths)?, layout)).await
}

#[tauri::command]
pub async fn insert_images(
    state: State<'_, AppState>,
    doc: DocId,
    at: u32,
    paths: Vec<String>,
    layout: ImageLayout,
) -> Result<DocState, Error> {
    on_engine(state, move |e| e.insert_images(doc, at, read_all(&paths)?, layout)).await
}

fn read_all(paths: &[String]) -> Result<Vec<Vec<u8>>, Error> {
    if paths.len() > feuillet_core::MAX_IMAGES {
        return Err(Error::InvalidRequest(format!("at most {} images at a time", feuillet_core::MAX_IMAGES)));
    }
    paths.iter().map(|p| read_image(Path::new(p))).collect()
}

fn read_image(path: &Path) -> Result<Vec<u8>, Error> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if std::fs::metadata(path)?.len() > MAX_FILE {
        return Err(Error::InvalidRequest(format!("{name}: images are limited to 100 MB")));
    }
    let bytes = std::fs::read(path)?;
    if is_heif(&bytes) {
        return to_jpeg(path).map_err(|e| match e {
            Error::InvalidRequest(m) => Error::InvalidRequest(format!("{name}: {m}")),
            other => other,
        });
    }
    Ok(bytes)
}

/// HEIF containers: HEIC photos and AVIF images.
fn is_heif(b: &[u8]) -> bool {
    b.len() >= 12
        && &b[4..8] == b"ftyp"
        && matches!(
            &b[8..12],
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis"
        )
}

#[cfg(target_os = "macos")]
fn to_jpeg(path: &Path) -> Result<Vec<u8>, Error> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("feuillet-heic-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let out = dir.join("image.jpg");
    let result = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "92"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output();
    let bytes = match result {
        Ok(o) if o.status.success() => std::fs::read(&out).map_err(Error::from),
        _ => Err(Error::InvalidRequest("this HEIC image could not be converted".into())),
    };
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

#[cfg(not(target_os = "macos"))]
fn to_jpeg(_path: &Path) -> Result<Vec<u8>, Error> {
    Err(Error::InvalidRequest("HEIC images can be read on macOS only; convert it to JPEG first".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_heif() {
        assert!(is_heif(b"\0\0\0\x18ftypheic\0\0\0\0"));
        assert!(is_heif(b"\0\0\0\x18ftypmif1\0\0\0\0"));
        assert!(!is_heif(b"\x89PNG\r\n\x1a\n\0\0\0\0"));
        assert!(!is_heif(b"\0\0\0\x18ftypisom\0\0\0\0"), "an MP4 video is not an image");
    }
}
