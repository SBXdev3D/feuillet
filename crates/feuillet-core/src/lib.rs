//! Feuillet's PDF engine. Owns every PDF operation; has no UI and no Tauri
//! dependency, so it can be tested from plain Rust or reused in a CLI.
//!
//! Start one [`Engine`] per process with the path to the PDFium library, then
//! call its methods from any thread.

mod document;
mod engine;
mod error;
mod geometry;
mod render;
mod search;
mod text;

pub use document::{DocInfo, Metadata, OutlineItem, PageSize, parse_pdf_date};
pub use engine::{DocId, Engine};
pub use error::{Error, Result};
pub use geometry::{PageGeometry, Rect, ViewRect};
pub use render::{DEFAULT_CACHE_BYTES, PREVIEW_SCALE, RenderRequest, TILE_SIZE, Tile};
pub use search::{MAX_HITS, SearchHit, SearchOptions, SearchResults};
pub use text::{PageText, TextRun};

/// File name of the PDFium shared library on this platform
/// (`libpdfium.dylib`, `libpdfium.so` or `pdfium.dll`).
pub fn pdfium_library_name() -> std::ffi::OsString {
    pdfium_render::prelude::Pdfium::pdfium_platform_library_name()
}
