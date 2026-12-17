use pdfium_render::prelude::{PdfiumError, PdfiumInternalError};
use serde::{Serialize, Serializer, ser::SerializeStruct};

use crate::DocId;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Every error the core can return. The UI gets them as `{ kind, message }`.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not load the PDFium library from {path}: {reason}")]
    PdfiumLoad { path: String, reason: String },

    #[error("the PDF engine is already running in this process")]
    EngineAlreadyStarted,

    #[error("the PDF engine has stopped")]
    EngineStopped,

    #[error("an engine job failed unexpectedly")]
    JobFailed,

    #[error("this document needs a password")]
    PasswordRequired,

    #[error("the password is not correct")]
    WrongPassword,

    #[error("this file is not a PDF or is too damaged to open")]
    InvalidPdf,

    #[error("no open document has id {0}")]
    UnknownDocument(DocId),

    #[error("page {page} does not exist (the document has {count} pages)")]
    PageOutOfRange { page: u32, count: u32 },

    #[error("invalid request: {0}")]
    InvalidRequest(String),

    #[error("the text's font has no {chars}; replace the text in a system font instead")]
    MissingGlyphs { chars: String },
    /// Something in a redaction area cannot be removed object by object;
    /// turning the page into an image can (see `redact_as_image`).
    #[error("{0}")]
    Unremovable(String),

    #[error("cancelled because the page is no longer shown")]
    Cancelled,

    #[error("{0}")]
    Io(#[from] std::io::Error),

    #[error("PDFium error: {0}")]
    Pdfium(String),
}

impl Error {
    /// A stable, machine-readable name for the UI.
    pub fn kind(&self) -> &'static str {
        match self {
            Error::PdfiumLoad { .. } => "pdfiumLoad",
            Error::EngineAlreadyStarted => "engineAlreadyStarted",
            Error::EngineStopped => "engineStopped",
            Error::JobFailed => "jobFailed",
            Error::PasswordRequired => "passwordRequired",
            Error::WrongPassword => "wrongPassword",
            Error::InvalidPdf => "invalidPdf",
            Error::UnknownDocument(_) => "unknownDocument",
            Error::PageOutOfRange { .. } => "pageOutOfRange",
            Error::InvalidRequest(_) => "invalidRequest",
            Error::MissingGlyphs { .. } => "missingGlyphs",
            Error::Unremovable(_) => "unremovable",
            Error::Cancelled => "cancelled",
            Error::Io(_) => "io",
            Error::Pdfium(_) => "pdfium",
        }
    }

    /// Maps a PDFium error raised while opening a document.
    pub(crate) fn from_open(err: PdfiumError, password_given: bool) -> Self {
        match err {
            PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
                if password_given {
                    Error::WrongPassword
                } else {
                    Error::PasswordRequired
                }
            }
            PdfiumError::PdfiumLibraryInternalError(
                PdfiumInternalError::FormatError | PdfiumInternalError::FileError,
            ) => Error::InvalidPdf,
            other => Error::from(other),
        }
    }
}

impl From<PdfiumError> for Error {
    fn from(err: PdfiumError) -> Self {
        Error::Pdfium(format!("{err:?}"))
    }
}

impl Serialize for Error {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut s = serializer.serialize_struct("Error", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}
