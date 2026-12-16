//! Feuillet's PDF engine. Owns every PDF operation; has no UI and no Tauri
//! dependency, so it can be tested from plain Rust or reused in a CLI.
//!
//! Start one [`Engine`] per process with the path to the PDFium library, then
//! call its methods from any thread.

mod document;
mod engine;
mod error;

pub use document::{DocInfo, Metadata, OutlineItem, PageSize, parse_pdf_date};
pub use engine::{DocId, Engine};
pub use error::{Error, Result};

/// File name of the PDFium shared library on this platform
/// (`libpdfium.dylib`, `libpdfium.so` or `pdfium.dll`).
pub fn pdfium_library_name() -> std::ffi::OsString {
    pdfium_render::prelude::Pdfium::pdfium_platform_library_name()
}
