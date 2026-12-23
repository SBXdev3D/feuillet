//! Files embedded in a document: listing, saving, adding, removing, and
//! opening one.
//!
//! Opening is where a PDF can hurt: an attached program, script or installer
//! would run with one click. So a file is opened only from a private folder,
//! never when its name or its first bytes say it runs, and on macOS it is
//! marked as downloaded first, so Gatekeeper checks it as it would a file
//! from the web. Attached PDFs open in Feuillet instead.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use feuillet_core::{Attachment, DocId, DocState, Edited, Error, MAX_ATTACHMENT_BYTES};
use serde::Serialize;
use tauri::State;

use crate::state::AppState;

/// Where opened attachments are written. Emptied at each launch.
pub struct AttachmentDir(pub Option<PathBuf>);

impl AttachmentDir {
    pub fn new(base: Option<PathBuf>) -> AttachmentDir {
        let dir = base.map(|b| b.join("attachments"));
        if let Some(dir) = &dir {
            let _ = std::fs::remove_dir_all(dir);
        }
        AttachmentDir(dir)
    }

    /// Whether `path` is one of the opened attachments (not a file to list
    /// among recent ones).
    pub fn holds(&self, path: &str) -> bool {
        self.0.as_ref().is_some_and(|dir| Path::new(path).starts_with(dir))
    }
}

/// Extensions of files that run, install or carry macros. These are only
/// offered for saving.
const RUNS: &[&str] = &[
    "app",
    "exe",
    "com",
    "bat",
    "cmd",
    "msi",
    "msix",
    "msp",
    "scr",
    "pif",
    "cpl",
    "dll",
    "sys",
    "vbs",
    "vbe",
    "js",
    "jse",
    "mjs",
    "wsf",
    "wsh",
    "hta",
    "ps1",
    "psm1",
    "sh",
    "bash",
    "zsh",
    "csh",
    "ksh",
    "fish",
    "command",
    "tool",
    "py",
    "pyc",
    "pl",
    "rb",
    "php",
    "lua",
    "jar",
    "class",
    "apk",
    "deb",
    "rpm",
    "pkg",
    "mpkg",
    "dmg",
    "iso",
    "img",
    "scpt",
    "scptd",
    "applescript",
    "workflow",
    "action",
    "terminal",
    "webloc",
    "inetloc",
    "fileloc",
    "url",
    "lnk",
    "desktop",
    "appimage",
    "run",
    "bin",
    "so",
    "dylib",
    "kext",
    "plugin",
    "prefpane",
    "saver",
    "service",
    "docm",
    "dotm",
    "xlsm",
    "xltm",
    "xlam",
    "pptm",
    "potm",
    "ppsm",
    "ppam",
    "reg",
    "inf",
    "gadget",
    "msc",
    "jnlp",
    "xpi",
    "crx",
    "vsix",
    "mobileconfig",
];

/// Whether a file with this name and these first bytes could run.
fn runs(name: &str, bytes: &[u8]) -> bool {
    let ext = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
        // No extension: the system may treat it as a program.
        _ => return true,
    };
    if RUNS.contains(&ext.as_str()) {
        return true;
    }
    const MAGIC: &[&[u8]] = &[
        b"\x7fELF",
        b"MZ",
        b"#!",
        &[0xfe, 0xed, 0xfa, 0xce],
        &[0xfe, 0xed, 0xfa, 0xcf],
        &[0xce, 0xfa, 0xed, 0xfe],
        &[0xcf, 0xfa, 0xed, 0xfe],
        &[0xca, 0xfe, 0xba, 0xbe],
    ];
    MAGIC.iter().any(|m| bytes.starts_with(m))
}

/// A file name safe to write: no folders, control or direction-changing
/// characters, nothing hidden, and not too long.
fn safe_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '\0' => '_',
            c if c.is_control() => '_',
            // Bidirectional overrides and isolates can disguise an extension.
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '_',
            c => c,
        })
        .collect();
    out = out.trim().trim_start_matches('.').to_string();
    if out.is_empty() {
        out = "attachment".into();
    }
    if out.chars().count() > 200 {
        // Keep the extension.
        let ext: String = out.rsplit_once('.').map(|(_, e)| format!(".{e}")).unwrap_or_default();
        let ext = if ext.chars().count() > 20 { String::new() } else { ext };
        out = out.chars().take(200 - ext.chars().count()).collect::<String>() + &ext;
    }
    out
}

fn io(err: std::io::Error) -> Error {
    Error::Io(err)
}

#[tauri::command]
pub async fn attachments(state: State<'_, AppState>, doc: DocId) -> Result<Vec<Attachment>, Error> {
    crate::commands::on_engine(state, move |e| e.attachments(doc)).await
}

/// Writes attachment `index` to `path` (chosen in a save dialog).
#[tauri::command]
pub async fn save_attachment(
    state: State<'_, AppState>,
    doc: DocId,
    index: u32,
    path: String,
) -> Result<(), Error> {
    crate::commands::on_engine(state, move |e| {
        let bytes = e.attachment_bytes(doc, index)?;
        std::fs::write(path, bytes).map_err(io)
    })
    .await
}

/// Embeds the file at `path`, as one undo step.
#[tauri::command]
pub async fn add_attachment(
    state: State<'_, AppState>,
    doc: DocId,
    path: String,
) -> Result<Edited<Attachment>, Error> {
    crate::commands::on_engine(state, move |e| {
        let path = PathBuf::from(path);
        let meta = std::fs::metadata(&path).map_err(io)?;
        if !meta.is_file() {
            return Err(Error::InvalidRequest("only files can be attached".into()));
        }
        if meta.len() > MAX_ATTACHMENT_BYTES as u64 {
            return Err(Error::InvalidRequest(format!(
                "the file is too large to attach (over {} MB)",
                MAX_ATTACHMENT_BYTES / (1024 * 1024)
            )));
        }
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let modified =
            meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
        let bytes = std::fs::read(&path).map_err(io)?;
        e.add_attachment(doc, name, bytes, modified)
    })
    .await
}

#[tauri::command]
pub async fn delete_attachment(
    state: State<'_, AppState>,
    doc: DocId,
    index: u32,
) -> Result<DocState, Error> {
    crate::commands::on_engine(state, move |e| e.delete_attachment(doc, index).map(|r| r.state)).await
}

/// What opening an attachment did.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Opened {
    /// A PDF, written here: the UI opens it in a tab.
    Pdf { path: String },
    /// Handed to the default app.
    External,
    /// A file that could run: not opened; it can be saved instead.
    Refused,
}

/// Opens attachment `index`: a PDF in Feuillet, anything else that can't run
/// in its default app, from a private folder and marked as downloaded.
#[tauri::command]
pub async fn open_attachment(
    state: State<'_, AppState>,
    dir: State<'_, AttachmentDir>,
    doc: DocId,
    index: u32,
) -> Result<Opened, Error> {
    let base =
        dir.0.clone().ok_or_else(|| Error::Io(std::io::Error::other("no folder for opened attachments")))?;
    crate::commands::on_engine(state, move |e| {
        let info = e.attachments(doc)?.into_iter().find(|a| a.index == index);
        let info = info.ok_or_else(|| Error::InvalidRequest(format!("there is no attachment {index}")))?;
        let bytes = e.attachment_bytes(doc, index)?;
        let name = safe_name(&info.name);
        let is_pdf = bytes.starts_with(b"%PDF-")
            || (name.to_ascii_lowercase().ends_with(".pdf") && !runs(&name, &bytes));
        if !is_pdf && runs(&name, &bytes) {
            return Ok(Opened::Refused);
        }
        // A folder of its own, so files with the same name don't collide.
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let folder = base.join(format!("{doc}-{index}-{nanos}"));
        std::fs::create_dir_all(&folder).map_err(io)?;
        let name =
            if is_pdf && !name.to_ascii_lowercase().ends_with(".pdf") { format!("{name}.pdf") } else { name };
        let path = folder.join(&name);
        std::fs::write(&path, &bytes).map_err(io)?;
        if is_pdf {
            return Ok(Opened::Pdf { path: path.to_string_lossy().into_owned() });
        }
        quarantine(&path);
        launch(&path).map_err(io)?;
        Ok(Opened::External)
    })
    .await
}

/// Marks a file as downloaded, so the system checks it before it opens.
fn quarantine(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let value = format!("0081;{secs:x};Feuillet;");
        let _ = std::process::Command::new("/usr/bin/xattr")
            .args(["-w", "com.apple.quarantine", &value])
            .arg(path)
            .status();
    }
    // Windows: the Mark of the Web, as a browser would add.
    #[cfg(target_os = "windows")]
    {
        let mut zone = path.as_os_str().to_owned();
        zone.push(":Zone.Identifier");
        let _ = std::fs::write(PathBuf::from(zone), "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = path;
}

fn launch(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("/usr/bin/open");
    #[cfg(target_os = "windows")]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(path).spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{runs, safe_name};

    #[test]
    fn what_runs() {
        for name in
            ["setup.exe", "Install.PKG", "run.sh", "macro.xlsm", "Tool.app", "README", ".bashrc", "x.command"]
        {
            assert!(runs(name, b"hello"), "{name}");
        }
        for name in ["data.csv", "photo.JPG", "report.docx", "notes.txt", "page.html"] {
            assert!(!runs(name, b"hello"), "{name}");
        }
        // Programs under a harmless name.
        assert!(runs("photo.jpg", b"\x7fELF\x02"));
        assert!(runs("notes.txt", b"#!/bin/sh\nrm -rf ~"));
        assert!(runs("data.csv", &[0xcf, 0xfa, 0xed, 0xfe, 7, 0, 0, 1]));
        assert!(runs("invoice.pdf", b"MZ\x90\x00"));
    }

    #[test]
    fn safe_names() {
        assert_eq!(safe_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(safe_name("invoice\u{202e}fdp.exe"), "invoice_fdp.exe");
        assert_eq!(safe_name(".hidden"), "hidden");
        assert_eq!(safe_name("   "), "attachment");
        assert_eq!(safe_name("a:b\u{7}c.txt"), "a_b_c.txt");
        let long = format!("{}.csv", "x".repeat(300));
        let short = safe_name(&long);
        assert_eq!(short.chars().count(), 200);
        assert!(short.ends_with(".csv"));
    }
}
