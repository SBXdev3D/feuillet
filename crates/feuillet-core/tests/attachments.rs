//! Embedded files: adding, listing, reading, removing, undo, and saving.

mod common;

use common::{PdfBuilder, TempDir, engine};
use feuillet_core::{Error, MAX_ATTACHMENT_BYTES};

fn plain() -> Vec<u8> {
    PdfBuilder::new().page(300.0, 300.0).text(20.0, 150.0, 12.0, "Has files").build()
}

#[test]
fn adding_listing_reading_and_removing() {
    let e = engine();
    let doc = e.open_bytes(plain(), None).unwrap().id;
    assert!(e.attachments(doc).unwrap().is_empty());

    let csv = b"a,b\n1,2\n".to_vec();
    // 2024-03-15 09:30:00 UTC.
    let added = e.add_attachment(doc, "data.csv".into(), csv.clone(), Some(1_710_495_000)).unwrap();
    assert!(added.state.dirty && added.state.can_undo);
    assert_eq!(added.state.changed, Some(Vec::new()), "no page image changes");
    let a = added.value;
    assert_eq!((a.name.as_str(), a.size), ("data.csv", csv.len() as u64));
    assert_eq!(a.modified.as_deref(), Some("2024-03-15T09:30:00Z"));
    assert!(a.created.as_deref().is_some_and(|c| c.starts_with("20") && c.ends_with('Z')), "{:?}", a.created);
    assert_eq!(e.attachment_bytes(doc, a.index).unwrap(), csv);

    // The same name again gets a number; an empty file is fine.
    let second = e.add_attachment(doc, "data.csv".into(), Vec::new(), None).unwrap().value;
    assert_eq!((second.name.as_str(), second.size, second.modified), ("data (2).csv", 0, None));
    let image =
        e.add_attachment(doc, "photos/a.png".into(), vec![0x89, b'P', b'N', b'G'], None).unwrap().value;
    assert_eq!(image.name, "photos_a.png", "no folders in names");

    let list = e.attachments(doc).unwrap();
    let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(list.len(), 3, "{names:?}");
    for (i, a) in list.iter().enumerate() {
        assert_eq!(a.index, i as u32);
        assert_eq!(e.attachment_bytes(doc, a.index).unwrap().len() as u64, a.size, "{}", a.name);
    }

    // Removing one, then undoing it.
    let at = list.iter().find(|a| a.name == "data.csv").unwrap().index;
    e.delete_attachment(doc, at).unwrap();
    let after: Vec<String> = e.attachments(doc).unwrap().into_iter().map(|a| a.name).collect();
    assert_eq!(after.len(), 2);
    assert!(!after.contains(&"data.csv".to_string()));
    e.undo(doc).unwrap();
    let back = e.attachments(doc).unwrap();
    let csv_again = back.iter().find(|a| a.name == "data.csv").unwrap();
    assert_eq!(e.attachment_bytes(doc, csv_again.index).unwrap(), csv);

    // Out of range, empty names and huge files are refused.
    assert!(matches!(e.delete_attachment(doc, 99), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.attachment_bytes(doc, 99), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.add_attachment(doc, "  ".into(), vec![1], None), Err(Error::InvalidRequest(_))));
    let huge = vec![0u8; MAX_ATTACHMENT_BYTES + 1];
    assert!(matches!(e.add_attachment(doc, "big.bin".into(), huge, None), Err(Error::InvalidRequest(_))));
    e.close(doc).unwrap();
}

#[test]
fn attachments_survive_saving() {
    let e = engine();
    let doc = e.open_bytes(plain(), None).unwrap().id;
    let notes = "Notes – été ✓\n".repeat(500).into_bytes();
    e.add_attachment(doc, "notes été.txt".into(), notes.clone(), Some(0)).unwrap();
    let dir = TempDir::new("attachments");
    let out = dir.0.join("with-files.pdf");
    e.save_as(doc, &out).unwrap();
    e.close(doc).unwrap();

    let again = e.open(&out, None).unwrap().id;
    let list = e.attachments(again).unwrap();
    assert_eq!(list.len(), 1);
    let a = &list[0];
    assert_eq!((a.name.as_str(), a.size), ("notes été.txt", notes.len() as u64));
    assert_eq!(a.modified.as_deref(), Some("1970-01-01T00:00:00Z"));
    assert_eq!(e.attachment_bytes(again, 0).unwrap(), notes);
    e.close(again).unwrap();
}
