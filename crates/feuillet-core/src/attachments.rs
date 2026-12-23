//! Files embedded in a document (the catalog's EmbeddedFiles name tree):
//! listing them with their size and dates, reading one, adding and removing.
//! File attachment annotations on pages are annotations, not listed here.

use std::ffi::{c_ulong, c_void};

use pdfium_render::prelude::{PdfDocument, PdfiumLibraryBindings};
use pdfium_render::raw::{self, FPDF_ATTACHMENT, FPDF_DOCUMENT};
use serde::Serialize;

use crate::document::parse_pdf_date;
use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::ffi::{pdf_date_at, pdf_date_now, read_utf16, wide};
use crate::history::Edited;

/// The largest file that can be added (undo keeps copies of the document).
pub const MAX_ATTACHMENT_BYTES: usize = 256 * 1024 * 1024;

/// One embedded file.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// Position in the document's list; changes when files are added or removed.
    pub index: u32,
    pub name: String,
    pub description: Option<String>,
    /// Bytes, uncompressed.
    pub size: u64,
    /// ISO 8601, from the file's own parameters when the document has them.
    pub created: Option<String>,
    pub modified: Option<String>,
}

struct Raw<'a> {
    b: &'a dyn PdfiumLibraryBindings,
    doc: FPDF_DOCUMENT,
}

impl<'a> Raw<'a> {
    fn new(pdf: &PdfDocument<'a>) -> Raw<'a> {
        Raw { b: raw::bindings(pdf), doc: raw::document(pdf) }
    }

    fn count(&self) -> u32 {
        unsafe { self.b.FPDFDoc_GetAttachmentCount(self.doc) }.max(0) as u32
    }

    fn get(&self, index: u32) -> Result<FPDF_ATTACHMENT> {
        let count = self.count();
        if index >= count {
            return Err(Error::InvalidRequest(format!(
                "there is no attachment {index} (the document has {count})"
            )));
        }
        let a = unsafe { self.b.FPDFDoc_GetAttachment(self.doc, index as i32) };
        if a.is_null() {
            return Err(Error::Pdfium("could not read the attachment".into()));
        }
        Ok(a)
    }

    fn name(&self, a: FPDF_ATTACHMENT) -> String {
        read_utf16(|buf, len| unsafe { self.b.FPDFAttachment_GetName(a, buf, len) })
    }

    fn value(&self, a: FPDF_ATTACHMENT, key: &str) -> Option<String> {
        let s = read_utf16(|buf, len| unsafe { self.b.FPDFAttachment_GetStringValue(a, key, buf, len) });
        (!s.is_empty()).then_some(s)
    }

    fn bytes(&self, a: FPDF_ATTACHMENT) -> Option<Vec<u8>> {
        let mut len: c_ulong = 0;
        if unsafe { self.b.FPDFAttachment_GetFile(a, std::ptr::null_mut(), 0, &mut len) } == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        let mut out: c_ulong = 0;
        let ok = unsafe { self.b.FPDFAttachment_GetFile(a, buf.as_mut_ptr() as *mut c_void, len, &mut out) };
        if ok == 0 {
            return None;
        }
        buf.truncate(out as usize);
        Some(buf)
    }

    fn info(&self, index: u32) -> Result<Attachment> {
        let a = self.get(index)?;
        let description = read_utf16(|buf, len| unsafe { self.b.FPDFAttachment_GetDescription(a, buf, len) });
        // The declared size when there is one; otherwise the file is read.
        let size = self
            .value(a, "Size")
            .and_then(|s| s.trim().parse::<u64>().ok())
            .or_else(|| self.bytes(a).map(|b| b.len() as u64))
            .unwrap_or(0);
        Ok(Attachment {
            index,
            name: self.name(a),
            description: (!description.is_empty()).then_some(description),
            size,
            created: self.value(a, "CreationDate").as_deref().and_then(parse_pdf_date),
            modified: self.value(a, "ModDate").as_deref().and_then(parse_pdf_date),
        })
    }
}

/// `name`, or `name (2)`, `name (3)`… before the extension, whichever no
/// file in `taken` has yet.
fn unique_name(name: &str, taken: &[String]) -> String {
    if !taken.iter().any(|t| t == name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|candidate| !taken.iter().any(|t| t == candidate))
        .unwrap_or_else(|| name.to_string())
}

impl Engine {
    /// The files embedded in the document, in its order.
    pub fn attachments(&self, doc: DocId) -> Result<Vec<Attachment>> {
        self.call(move |ws| {
            let d = ws.doc(doc)?;
            let r = Raw::new(&d.pdf);
            (0..r.count()).map(|i| r.info(i)).collect()
        })
    }

    /// The contents of attachment `index`.
    pub fn attachment_bytes(&self, doc: DocId, index: u32) -> Result<Vec<u8>> {
        self.call(move |ws| {
            let d = ws.doc(doc)?;
            let r = Raw::new(&d.pdf);
            let a = r.get(index)?;
            r.bytes(a).ok_or_else(|| Error::Pdfium("could not read the attached file".into()))
        })
    }

    /// Embeds a file, as one undo step. A name already in use gets a number
    /// added. `modified` (seconds since 1970) is the file's own date; the
    /// creation date is now. Returns the new file's entry.
    pub fn add_attachment(
        &self,
        doc: DocId,
        name: String,
        bytes: Vec<u8>,
        modified: Option<i64>,
    ) -> Result<Edited<Attachment>> {
        let name = name.trim().replace(['/', '\\', '\0'], "_");
        if name.is_empty() {
            return Err(Error::InvalidRequest("the attachment needs a name".into()));
        }
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(Error::InvalidRequest(format!(
                "the file is too large to attach (over {} MB)",
                MAX_ATTACHMENT_BYTES / (1024 * 1024)
            )));
        }
        self.call(move |ws| {
            ws.edit(doc, move |d| {
                let r = Raw::new(&d.pdf);
                let taken: Vec<String> =
                    (0..r.count()).filter_map(|i| r.get(i).ok()).map(|a| r.name(a)).collect();
                let name = unique_name(&name, &taken);
                let a = unsafe { r.b.FPDFDoc_AddAttachment(r.doc, wide(&name).as_ptr()) };
                if a.is_null() {
                    return Err(Error::Pdfium("could not add the attachment".into()));
                }
                let ok = unsafe {
                    r.b.FPDFAttachment_SetFile(
                        a,
                        r.doc,
                        bytes.as_ptr() as *const c_void,
                        bytes.len() as c_ulong,
                    )
                };
                if ok == 0 {
                    return Err(Error::Pdfium("could not store the attached file".into()));
                }
                unsafe {
                    r.b.FPDFAttachment_SetStringValue(a, "CreationDate", wide(&pdf_date_now()).as_ptr());
                    if let Some(secs) = modified {
                        r.b.FPDFAttachment_SetStringValue(a, "ModDate", wide(&pdf_date_at(secs)).as_ptr());
                    }
                }
                // Names are kept sorted, so find where it went.
                let index = (0..r.count())
                    .rev()
                    .find(|&i| r.get(i).is_ok_and(|x| r.name(x) == name))
                    .ok_or_else(|| Error::Pdfium("the attachment was not added".into()))?;
                Ok((r.info(index)?, Some(Vec::new())))
            })
        })
    }

    /// Removes attachment `index`, as one undo step.
    pub fn delete_attachment(&self, doc: DocId, index: u32) -> Result<Edited<()>> {
        self.call(move |ws| {
            ws.edit(doc, move |d| {
                let r = Raw::new(&d.pdf);
                r.get(index)?;
                if unsafe { r.b.FPDFDoc_DeleteAttachment(r.doc, index as i32) } == 0 {
                    return Err(Error::Pdfium("could not remove the attachment".into()));
                }
                Ok(((), Some(Vec::new())))
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::unique_name;

    #[test]
    fn unique_names() {
        let taken = vec!["data.csv".to_string(), "data (2).csv".to_string(), "README".to_string()];
        assert_eq!(unique_name("other.csv", &taken), "other.csv");
        assert_eq!(unique_name("data.csv", &taken), "data (3).csv");
        assert_eq!(unique_name("README", &taken), "README (2)");
        assert_eq!(unique_name(".env", &[".env".to_string()]), ".env (2)");
    }
}
