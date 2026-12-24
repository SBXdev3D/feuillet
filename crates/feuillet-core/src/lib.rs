//! Feuillet's PDF engine. Owns every PDF operation; has no UI and no Tauri
//! dependency, so it can be tested from plain Rust or reused in a CLI.
//!
//! Start one [`Engine`] per process with the path to the PDFium library, then
//! call its methods from any thread.

mod annotate;
mod attachments;
mod bookmarks;
mod colours;
mod compare;
mod compress;
mod content;
mod crop;
mod document;
mod engine;
mod error;
mod ffi;
mod fields;
mod fonts;
mod forms;
mod geometry;
mod history;
mod images;
mod incremental;
mod links;
mod lowlevel;
mod marks;
mod measure;
mod ocr;
mod pages;
mod paragraph;
mod pdfa;
mod print;
mod redaction;
mod render;
mod repair;
mod sanitize;
mod search;
mod security;
mod shape;
mod signing;
mod snapshot;
mod subset;
mod text;

pub use annotate::{AnnotEdit, AnnotSpec, Annotation, MarkupStyle, PageAnnotations, ShapeKind};
pub use attachments::{Attachment, MAX_ATTACHMENT_BYTES};
pub use bookmarks::Bookmark;
pub use compare::{Change, ChangeKind, ChangeSide, CompareProgress, Comparison, PageArea};
pub use compress::{Compress, CompressReport};
pub use content::{ContentObject, ObjectKind, PageContent, RedactReport};
pub use crop::{Crop, MIN_CROPPED, PageBoxes};
pub use document::{DocInfo, Metadata, OutlineItem, PageSize, parse_pdf_date};
pub use engine::{DocId, Engine};
pub use error::{Error, Result, Unremovable};
pub use ffi::Color;
pub use fields::{FieldSpec, NewField};
pub use forms::{FieldKind, FieldValue, FormField, FormFields, Widget};
pub use geometry::{PageGeometry, Point, Rect, ViewRect};
pub use history::{DocState, Edited, MAX_UNDO_BYTES, MAX_UNDO_STEPS};
pub use images::{Fit, IMAGE_PPI, ImageLayout, MAX_IMAGES, PageSize as ImagePageSize};
pub use links::{Link, LinkTarget, PageLinks};
pub use marks::{Band, Bates, BatesDone, BatesJob, PageMarks, Watermark};
pub use measure::{MAX_MEASURE_POINTS, MeasureMode, PageScale, Scale, format_measure, measure};
pub use ocr::{OCR_SCALE, OcrImage, OcrModels, OcrWord};
pub use pages::BlankPage;
pub use paragraph::{LineCount, Paragraph};
pub use pdfa::{PdfaIssue, PdfaReport};
pub use redaction::{Finding, Findings, MAX_FINDINGS, PageAreas, Sought};
pub use render::{DEFAULT_CACHE_BYTES, PREVIEW_SCALE, PageColors, RenderRequest, TILE_SIZE, Tile};
pub use sanitize::{Sanitize, SanitizeReport};
pub use search::{MAX_HITS, SearchHit, SearchOptions, SearchResults};
pub use security::{Allowed, MAX_PASSWORD_BYTES, Protection, Security};
pub use signing::{
    DigitalId, IdSummary, SignLabels, SignOptions, SignatureInfo, SignatureStatus, verify_pdf,
};
pub use text::{PageText, TextRun, WordBox};

/// File name of the PDFium shared library on this platform
/// (`libpdfium.dylib`, `libpdfium.so` or `pdfium.dll`).
pub fn pdfium_library_name() -> std::ffi::OsString {
    pdfium_render::prelude::Pdfium::pdfium_platform_library_name()
}
