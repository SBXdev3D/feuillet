//! Password protection: what a file's encryption allows, and adding,
//! changing or removing it.
//!
//! PDFium reads encrypted files but cannot write new encryption, so the
//! protection chosen is kept with the open document and applied to the bytes
//! of every save: they are decrypted with `lopdf` and, unless protection is
//! being removed, encrypted again with AES-256 (PDF 2.0, revision 6). The
//! document in memory, and its undo steps, keep the encryption it was opened
//! with, so undo goes on working with the password it was opened with.
//!
//! A file whose owner limited printing, copying or changes can only have its
//! protection changed once it is unlocked with the permissions (owner)
//! password. Signed files are refused: encrypting them again would break
//! their signatures.

use std::collections::BTreeMap;
use std::sync::Arc;

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{EncryptionState, EncryptionVersion, Permissions};
use serde::{Deserialize, Serialize};

use crate::engine::{DocId, Engine, OpenDocument};
use crate::error::{Error, Result};
use crate::history::DocState;
use pdfium_render::raw;

/// Longest password accepted (AES-256 passwords are cut at 127 bytes).
pub const MAX_PASSWORD_BYTES: usize = 127;

/// Protection to write on the next save.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Protection {
    /// Save without any encryption.
    Remove,
    /// Encrypt with AES-256.
    #[serde(rename_all = "camelCase")]
    Set {
        /// Needed to open the file; `None` lets anyone open it.
        open_password: Option<String>,
        /// Needed to lift the limits below. Required when anything is
        /// limited; must differ from the open password.
        permissions_password: Option<String>,
        allow_print: bool,
        allow_copy: bool,
        allow_changes: bool,
    },
}

/// What may be done with the file, as its encryption says.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Allowed {
    pub print: bool,
    pub copy: bool,
    pub changes: bool,
}

/// A document's protection, for the Password dialog.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Security {
    /// The file on disk is encrypted.
    pub encrypted: bool,
    /// Its encryption, such as "AES-256" or "RC4 128-bit".
    pub method: Option<String>,
    /// A password is needed to open it.
    pub open_password: bool,
    pub allowed: Allowed,
    /// Its protection can be changed: it is not encrypted, nothing is
    /// limited, or it was unlocked with the permissions password.
    pub can_change: bool,
    /// The file is digitally signed, so its protection can't change.
    pub signed: bool,
    /// Protection chosen but not saved yet: "set" or "remove".
    pub pending: Option<&'static str>,
}

/// Bits of the PDF permission flags (`/P`), counted from 1 as in the spec.
const PRINT: u32 = 1 << 2;
const MODIFY: u32 = 1 << 3;
const COPY: u32 = 1 << 4;
const ANNOTATE: u32 = 1 << 5;
const FILL: u32 = 1 << 8;
const ASSEMBLE: u32 = 1 << 10;

impl Engine {
    pub fn security(&self, doc: DocId) -> Result<Security> {
        self.call(move |ws| security(ws.pdfium, ws.doc(doc)?))
    }

    /// Unlocks a file's protection with its permissions password, so it can
    /// be changed or removed.
    pub fn unlock_permissions(&self, doc: DocId, password: String) -> Result<Security> {
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            let d = ws.doc_mut(doc)?;
            let bytes = d.pdf.save_to_bytes()?;
            let owner =
                pdfium.load_pdf_from_byte_vec(bytes, Some(&password)).map_err(|_| Error::WrongPassword)?;
            if !owner_rights(&owner) {
                return Err(Error::WrongPassword);
            }
            // The permissions password opens the undo steps too: they are
            // encrypted the same way.
            d.pdf = owner;
            d.password = Some(password);
            d.rev += 1;
            security(pdfium, d)
        })
    }

    /// Chooses the protection the next save writes. The document becomes
    /// unsaved.
    pub fn set_protection(&self, doc: DocId, protection: Protection) -> Result<DocState> {
        check(&protection)?;
        self.call(move |ws| {
            let pdfium = ws.pdfium;
            let d = ws.doc_mut(doc)?;
            let now = security(pdfium, d)?;
            if now.signed {
                return Err(Error::InvalidRequest(
                    "this file is digitally signed; changing its protection would break the signatures"
                        .into(),
                ));
            }
            if !now.can_change {
                return Err(Error::InvalidRequest(
                    "unlock the file with its permissions password before changing its protection".into(),
                ));
            }
            if protection == Protection::Remove && !now.encrypted {
                d.protection = None;
            } else {
                d.protection = Some(protection);
            }
            d.protection_saved = false;
            Ok(d.state(Some(vec![])))
        })
    }
}

fn check(p: &Protection) -> Result<()> {
    let Protection::Set { open_password, permissions_password, allow_print, allow_copy, allow_changes } = p
    else {
        return Ok(());
    };
    let open = open_password.as_deref().filter(|s| !s.is_empty());
    let perms = permissions_password.as_deref().filter(|s| !s.is_empty());
    for pw in [open, perms].into_iter().flatten() {
        if pw.len() > MAX_PASSWORD_BYTES {
            return Err(Error::InvalidRequest(format!(
                "passwords can be at most {MAX_PASSWORD_BYTES} bytes long"
            )));
        }
    }
    let limited = !(allow_print & allow_copy & allow_changes);
    if limited && perms.is_none() {
        return Err(Error::InvalidRequest("limits need a permissions password to lift them".into()));
    }
    if limited && open.is_some() && open == perms {
        return Err(Error::InvalidRequest(
            "the permissions password must differ from the open password".into(),
        ));
    }
    if !limited && open.is_none() {
        return Err(Error::InvalidRequest("choose an open password or a limit".into()));
    }
    Ok(())
}

/// Whether the document was opened with full (owner) rights.
fn owner_rights(pdf: &pdfium_render::prelude::PdfDocument<'_>) -> bool {
    let b = raw::bindings(pdf);
    let h = raw::document(pdf);
    // PDFium reports every permission for unencrypted files and for files
    // opened with the owner password.
    let revision = unsafe { b.FPDF_GetSecurityHandlerRevision(h) };
    // (the two lowest bits are always reported clear).
    revision < 0 || (unsafe { b.FPDF_GetDocPermissions(h) } as u32) | 0b11 == u32::MAX
}

fn allowed_from(p: u32) -> Allowed {
    Allowed {
        print: p & PRINT != 0,
        copy: p & COPY != 0,
        changes: p & (MODIFY | ANNOTATE | FILL | ASSEMBLE) == (MODIFY | ANNOTATE | FILL | ASSEMBLE),
    }
}

fn security(pdfium: &pdfium_render::prelude::Pdfium, d: &OpenDocument<'_>) -> Result<Security> {
    // Protection chosen in this session is what the file gets on saving.
    if let Some(p) = &d.protection {
        let pending = (!d.protection_saved).then_some(match p {
            Protection::Remove => "remove",
            Protection::Set { .. } => "set",
        });
        let signed = d.signed_base.is_some();
        return Ok(match p {
            Protection::Remove => Security {
                encrypted: false,
                method: None,
                open_password: false,
                allowed: Allowed { print: true, copy: true, changes: true },
                can_change: true,
                signed,
                pending,
            },
            Protection::Set { open_password, allow_print, allow_copy, allow_changes, .. } => Security {
                encrypted: true,
                method: Some("AES-256".into()),
                open_password: open_password.as_deref().is_some_and(|s| !s.is_empty()),
                allowed: Allowed { print: *allow_print, copy: *allow_copy, changes: *allow_changes },
                can_change: true,
                signed,
                pending,
            },
        });
    }
    let b = raw::bindings(&d.pdf);
    let h = raw::document(&d.pdf);
    let revision = unsafe { b.FPDF_GetSecurityHandlerRevision(h) };
    let encrypted = revision >= 0;
    let allowed = if encrypted {
        allowed_from(unsafe { b.FPDF_GetDocUserPermissions(h) } as u32)
    } else {
        Allowed { print: true, copy: true, changes: true }
    };
    let open_password = encrypted && {
        let bytes = d.pdf.save_to_bytes()?;
        pdfium.load_pdf_from_byte_vec(bytes, None).is_err()
    };
    let method = encrypted.then(|| {
        match revision {
            2 => "RC4 40-bit",
            3 => "RC4 128-bit",
            4 => "AES-128",
            5 | 6 => "AES-256",
            _ => "unknown",
        }
        .to_string()
    });
    let everything = allowed.print && allowed.copy && allowed.changes;
    Ok(Security {
        encrypted,
        method,
        open_password,
        allowed,
        can_change: !encrypted || everything || owner_rights(&d.pdf),
        signed: d.signed_base.is_some(),
        pending: None,
    })
}

/// `bytes` (as saved, encrypted as the document was opened) with
/// `protection` applied.
pub(crate) fn protect(bytes: &[u8], password: Option<&str>, protection: &Protection) -> Result<Vec<u8>> {
    let mut doc = crate::lowlevel::load(bytes, password)?;
    doc.encryption_state = None;
    if let Ok(id) = doc.trailer.get(b"Encrypt").and_then(lopdf::Object::as_reference) {
        doc.objects.remove(&id);
    }
    doc.trailer.remove(b"Encrypt");
    if let Protection::Set { open_password, permissions_password, allow_print, allow_copy, allow_changes } =
        protection
    {
        let open = open_password.as_deref().unwrap_or("");
        let mut p = Permissions::COPYABLE_FOR_ACCESSIBILITY;
        if *allow_print {
            p |= Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY;
        }
        if *allow_copy {
            p |= Permissions::COPYABLE;
        }
        if *allow_changes {
            p |= Permissions::MODIFIABLE
                | Permissions::ANNOTABLE
                | Permissions::FILLABLE
                | Permissions::ASSEMBLABLE;
        }
        // With nothing limited, the owner password only has to exist: a
        // random one nobody needs.
        let random_owner;
        let owner = match permissions_password.as_deref().filter(|s| !s.is_empty()) {
            Some(pw) => pw,
            None => {
                random_owner = random_hex(16)?;
                &random_owner
            }
        };
        let mut key = [0u8; 32];
        getrandom::fill(&mut key).map_err(|e| Error::InvalidRequest(format!("no randomness: {e}")))?;
        let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
        let version = EncryptionVersion::V5 {
            encrypt_metadata: true,
            crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
            file_encryption_key: &key,
            stream_filter: b"StdCF".to_vec(),
            string_filter: b"StdCF".to_vec(),
            owner_password: owner,
            user_password: open,
            permissions: p,
        };
        let state = EncryptionState::try_from(version).map_err(crate::lowlevel::low)?;
        doc.encrypt(&state).map_err(crate::lowlevel::low)?;
        // AES-256 needs PDF 2.0 (or 1.7 with Adobe's extension level 3).
        if doc.version.as_str() < "1.7" {
            doc.version = "1.7".into();
        }
        if let Ok(root) = doc.trailer.get(b"Root").and_then(lopdf::Object::as_reference)
            && let Ok(catalog) = doc.get_dictionary_mut(root)
        {
            let mut adbe = lopdf::Dictionary::new();
            adbe.set("BaseVersion", lopdf::Object::Name(b"1.7".to_vec()));
            adbe.set("ExtensionLevel", 3);
            let mut ext = lopdf::Dictionary::new();
            ext.set("ADBE", adbe);
            catalog.set("Extensions", ext);
        }
    }
    let mut out = Vec::with_capacity(bytes.len());
    doc.save_to(&mut out).map_err(|e| Error::Pdfium(format!("could not write the file: {e}")))?;
    Ok(out)
}

fn random_hex(n: usize) -> Result<String> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).map_err(|e| Error::InvalidRequest(format!("no randomness: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_the_choices() {
        let set = |open: Option<&str>, perms: Option<&str>, print: bool| Protection::Set {
            open_password: open.map(Into::into),
            permissions_password: perms.map(Into::into),
            allow_print: print,
            allow_copy: true,
            allow_changes: true,
        };
        assert!(check(&set(Some("a"), None, true)).is_ok());
        assert!(check(&set(None, None, true)).is_err(), "nothing to protect");
        assert!(check(&set(None, None, false)).is_err(), "a limit without a permissions password");
        assert!(check(&set(None, Some("o"), false)).is_ok());
        assert!(check(&set(Some("o"), Some("o"), false)).is_err(), "the same password twice");
        assert!(check(&set(Some(&"x".repeat(200)), None, true)).is_err());
        assert!(check(&Protection::Remove).is_ok());
        assert_eq!(allowed_from(PRINT | COPY), Allowed { print: true, copy: true, changes: false });
    }
}
