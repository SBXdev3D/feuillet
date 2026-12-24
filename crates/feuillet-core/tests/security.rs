//! Password protection: adding an open password and limits (AES-256),
//! unlocking, removing, and what is refused.

mod common;

use common::{PdfBuilder, TempDir, engine};
use feuillet_core::{Error, Protection};

const A4: (f32, f32) = (595.0, 842.0);

fn plain() -> Vec<u8> {
    PdfBuilder::new().page(A4.0, A4.1).text(72.0, 700.0, 14.0, "Protected words").page(A4.0, A4.1).build()
}

fn set(open: Option<&str>, perms: Option<&str>, print: bool, copy: bool, changes: bool) -> Protection {
    Protection::Set {
        open_password: open.map(Into::into),
        permissions_password: perms.map(Into::into),
        allow_print: print,
        allow_copy: copy,
        allow_changes: changes,
    }
}

fn words(doc: feuillet_core::DocId) -> String {
    engine().page_words(doc, 0).unwrap().iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

#[test]
fn open_password_and_limits_round_trip() {
    let dir = TempDir::new("security");
    let path = dir.0.join("locked.pdf");
    let doc = engine().open_bytes(plain(), None).unwrap().id;
    let before = engine().security(doc).unwrap();
    assert!(!before.encrypted && before.can_change && before.pending.is_none());

    let state =
        engine().set_protection(doc, set(Some("open sesame"), Some("owner"), false, true, false)).unwrap();
    assert!(state.dirty, "choosing protection leaves the document unsaved");
    let chosen = engine().security(doc).unwrap();
    assert_eq!((chosen.encrypted, chosen.open_password, chosen.pending), (true, true, Some("set")));
    engine().save_as(doc, &path).unwrap();
    assert_eq!(engine().security(doc).unwrap().pending, None);
    assert!(!engine().doc_state(doc).unwrap().dirty);
    engine().close(doc).unwrap();

    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.windows(9).any(|w| w == b"Protected"), "the text is not readable in the file");
    assert!(matches!(engine().open(&path, None), Err(Error::PasswordRequired)));
    assert!(matches!(engine().open(&path, Some("wrong".into())), Err(Error::WrongPassword)));

    let doc = engine().open(&path, Some("open sesame".into())).unwrap().id;
    assert_eq!(words(doc), "Protected words");
    let s = engine().security(doc).unwrap();
    assert_eq!(s.method.as_deref(), Some("AES-256"));
    assert!(s.encrypted && s.open_password);
    assert!(!s.allowed.print && s.allowed.copy && !s.allowed.changes, "{:?}", s.allowed);
    assert!(!s.can_change, "limits set by someone else need the permissions password");
    assert!(matches!(engine().set_protection(doc, Protection::Remove), Err(Error::InvalidRequest(_))));
    assert!(matches!(engine().unlock_permissions(doc, "open sesame".into()), Err(Error::WrongPassword)));
    assert!(engine().unlock_permissions(doc, "owner".into()).unwrap().can_change);

    // Removed: the file opens without a password and has no limits.
    engine().set_protection(doc, Protection::Remove).unwrap();
    engine().save(doc).unwrap();
    engine().close(doc).unwrap();
    let doc = engine().open(&path, None).unwrap().id;
    assert!(!engine().security(doc).unwrap().encrypted);
    assert_eq!(words(doc), "Protected words");
    engine().close(doc).unwrap();
}

#[test]
fn limits_alone_open_without_a_password() {
    let dir = TempDir::new("security-limits");
    let path = dir.0.join("limited.pdf");
    let doc = engine().open_bytes(plain(), None).unwrap().id;
    engine().set_protection(doc, set(None, Some("boss"), true, false, true)).unwrap();
    engine().save_as(doc, &path).unwrap();
    engine().close(doc).unwrap();

    let doc = engine().open(&path, None).unwrap().id;
    let s = engine().security(doc).unwrap();
    assert!(s.encrypted && !s.open_password && s.allowed.print && !s.allowed.copy && s.allowed.changes);
    assert_eq!(words(doc), "Protected words");
    engine().close(doc).unwrap();
}

#[test]
fn a_password_can_change_and_undo_keeps_working() {
    let dir = TempDir::new("security-change");
    let path = dir.0.join("changed.pdf");
    // An old RC4 file with every limit on, opened with its password,
    // unlocked, and given a new password.
    let doc = engine().open_bytes(rc4(plain(), "old"), Some("old".into())).unwrap().id;
    let s = engine().security(doc).unwrap();
    assert_eq!(s.method.as_deref(), Some("RC4 128-bit"));
    assert!(!s.can_change && !s.allowed.print, "{s:?}");
    assert_eq!(words(doc), "Protected words", "as opened");
    engine().unlock_permissions(doc, "owner".into()).unwrap();
    engine().rotate_pages(doc, vec![1], 90).unwrap();
    engine().set_protection(doc, set(Some("new"), None, true, true, true)).unwrap();
    engine().save_as(doc, &path).unwrap();
    // Undo reloads the earlier, RC4-encrypted state with the old password.
    assert!(engine().undo(doc).unwrap().dirty);
    engine().save(doc).unwrap();
    engine().close(doc).unwrap();

    assert!(matches!(engine().open(&path, Some("old".into())), Err(Error::WrongPassword)));
    let info = engine().open(&path, Some("new".into())).unwrap();
    assert_eq!(engine().security(info.id).unwrap().method.as_deref(), Some("AES-256"));
    assert_eq!(words(info.id), "Protected words");
    engine().close(info.id).unwrap();
}

#[test]
fn bad_choices_are_refused() {
    let doc = engine().open_bytes(plain(), None).unwrap().id;
    for bad in [
        set(None, None, true, true, true),
        set(None, None, false, true, true),
        set(Some("x"), Some("x"), true, false, true),
    ] {
        assert!(matches!(engine().set_protection(doc, bad), Err(Error::InvalidRequest(_))));
    }
    assert!(!engine().doc_state(doc).unwrap().dirty);
    // Removing protection from a file that has none changes nothing.
    assert!(!engine().set_protection(doc, Protection::Remove).unwrap().dirty);
    engine().close(doc).unwrap();
}

/// `pdf` protected the old way: RC4 128-bit, user password `password`,
/// owner password "owner", nothing allowed.
fn rc4(pdf: Vec<u8>, password: &str) -> Vec<u8> {
    use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
    let mut doc = lopdf::Document::load_mem(&pdf).unwrap();
    let id = lopdf::Object::String(b"0123456789abcdef".to_vec(), lopdf::StringFormat::Hexadecimal);
    doc.trailer.set("ID", lopdf::Object::Array(vec![id.clone(), id]));
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: password,
        key_length: 128,
        permissions: Permissions::empty(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}
#[test]
fn files_opened_with_the_permissions_password_save_readably() {
    // lopdf on its own garbles RC4 files opened with the owner password.
    let dir = TempDir::new("security-owner");
    let path = dir.0.join("owner.pdf");
    let doc = engine().open_bytes(rc4(plain(), "old"), Some("owner".into())).unwrap().id;
    assert!(engine().security(doc).unwrap().can_change);
    engine().rotate_pages(doc, vec![1], 90).unwrap();
    engine().save_as(doc, &path).unwrap();
    engine().close(doc).unwrap();
    let doc = engine().open(&path, Some("old".into())).unwrap().id;
    assert_eq!(words(doc), "Protected words");
    engine().close(doc).unwrap();
}
