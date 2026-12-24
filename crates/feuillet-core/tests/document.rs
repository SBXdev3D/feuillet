mod common;

use std::time::Instant;

use common::{Bookmark, PdfBuilder, engine};
use feuillet_core::{Engine, Error, OutlineItem, PageSize};

const A4: (f32, f32) = (595.0, 842.0);
const LETTER: (f32, f32) = (612.0, 792.0);

#[test]
fn reports_pages_version_and_metadata() {
    let pdf = PdfBuilder::new()
        .version("1.6")
        .page(A4.0, A4.1)
        .page(LETTER.1, LETTER.0) // landscape
        .info("Title", "Quarterly (draft)")
        .info("Author", "Ada")
        .info("Producer", "  ")
        .info("CreationDate", "D:20240315093000+01'00'")
        .info("ModDate", "not a date")
        .build();

    let info = engine().open_bytes(pdf, None).unwrap();
    assert_eq!(info.page_count, 2);
    assert_eq!(
        info.pages,
        vec![PageSize { width: A4.0, height: A4.1 }, PageSize { width: LETTER.1, height: LETTER.0 }]
    );
    assert_eq!(info.pdf_version.as_deref(), Some("1.6"));
    assert_eq!(info.rev, 0);
    assert_eq!(info.path, None);
    assert!(!info.has_outline);

    let m = &info.metadata;
    assert_eq!(m.title.as_deref(), Some("Quarterly (draft)"));
    assert_eq!(m.author.as_deref(), Some("Ada"));
    assert_eq!(m.producer, None, "blank values are dropped");
    assert_eq!(m.created.as_deref(), Some("2024-03-15T09:30:00+01:00"));
    assert_eq!(m.modified.as_deref(), Some("not a date"), "unparsable dates stay raw");

    engine().close(info.id).unwrap();
}

#[test]
fn reports_the_declared_language() {
    let e = engine();
    let ja = e.open_bytes(PdfBuilder::new().page(612.0, 792.0).lang("ja-JP").build(), None).unwrap();
    assert_eq!(ja.language.as_deref(), Some("ja-JP"));
    let none = e.open_bytes(PdfBuilder::new().page(612.0, 792.0).build(), None).unwrap();
    assert_eq!(none.language, None);
    let junk = e.open_bytes(PdfBuilder::new().page(612.0, 792.0).lang("<script>").build(), None).unwrap();
    assert_eq!(junk.language, None);
    for d in [ja.id, none.id, junk.id] {
        e.close(d).unwrap();
    }
}

#[test]
fn rotated_pages_report_their_displayed_size() {
    let pdf = PdfBuilder::new().rotated_page(A4.0, A4.1, 90).page(A4.0, A4.1).build();
    let info = engine().open_bytes(pdf, None).unwrap();
    assert_eq!(info.pages[0], PageSize { width: A4.1, height: A4.0 });
    assert_eq!(info.pages[1], PageSize { width: A4.0, height: A4.1 });
    engine().close(info.id).unwrap();
}

#[test]
fn reads_nested_outline() {
    let pdf = PdfBuilder::new()
        .pages(4, A4.0, A4.1)
        .outline(vec![
            Bookmark::to("Intro", 0),
            Bookmark {
                title: "Part (one)",
                page: Some(1),
                via_action: false,
                children: vec![
                    Bookmark::to("Chapter 1", 1),
                    Bookmark { title: "Chapter 2", page: Some(2), via_action: true, children: vec![] },
                ],
            },
            Bookmark { title: "No target", page: None, via_action: false, children: vec![] },
            Bookmark::to("End", 3),
        ])
        .build();

    let info = engine().open_bytes(pdf, None).unwrap();
    assert!(info.has_outline);

    let leaf = |title: &str, page: Option<u32>| OutlineItem { title: title.into(), page, children: vec![] };
    assert_eq!(
        engine().outline(info.id).unwrap(),
        vec![
            leaf("Intro", Some(0)),
            OutlineItem {
                title: "Part (one)".into(),
                page: Some(1),
                children: vec![leaf("Chapter 1", Some(1)), leaf("Chapter 2", Some(2))],
            },
            leaf("No target", None),
            leaf("End", Some(3)),
        ]
    );
    engine().close(info.id).unwrap();
}

#[test]
fn password_protected_documents() {
    let pdf = PdfBuilder::new().pages(2, A4.0, A4.1).user_password("s3cret").build();

    let err = engine().open_bytes(pdf.clone(), None).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "{err:?}");

    let err = engine().open_bytes(pdf.clone(), Some(String::new())).unwrap_err();
    assert!(matches!(err, Error::PasswordRequired), "empty password counts as none: {err:?}");

    let err = engine().open_bytes(pdf.clone(), Some("nope".into())).unwrap_err();
    assert!(matches!(err, Error::WrongPassword), "{err:?}");

    let info = engine().open_bytes(pdf, Some("s3cret".into())).unwrap();
    assert_eq!(info.page_count, 2);
    engine().close(info.id).unwrap();
}

#[test]
fn rejects_files_that_are_not_pdfs() {
    let err = engine().open_bytes(b"hello, I am not a PDF".to_vec(), None).unwrap_err();
    assert!(matches!(err, Error::InvalidPdf), "{err:?}");
    assert_eq!(err.kind(), "invalidPdf");
}

#[test]
fn opens_from_a_path_and_releases_the_file() {
    let dir = std::env::temp_dir().join(format!("feuillet-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Report 2024.pdf");
    std::fs::write(&path, PdfBuilder::new().page(A4.0, A4.1).build()).unwrap();

    let info = engine().open(&path, None).unwrap();
    assert_eq!(info.file_name.as_deref(), Some("Report 2024.pdf"));
    assert_eq!(info.path.as_deref(), Some(path.to_str().unwrap()));

    // Documents live in memory, so the file can be replaced while open.
    std::fs::write(&path, b"overwritten").unwrap();
    assert_eq!(engine().info(info.id).unwrap().page_count, 1);

    engine().close(info.id).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();

    let err = engine().open(dir.join("missing.pdf"), None).unwrap_err();
    assert!(matches!(err, Error::Io(_)), "{err:?}");
}

#[test]
fn closed_and_unknown_documents_are_errors() {
    let info = engine().open_bytes(PdfBuilder::new().page(A4.0, A4.1).build(), None).unwrap();
    engine().close(info.id).unwrap();
    assert!(matches!(engine().info(info.id), Err(Error::UnknownDocument(id)) if id == info.id));
    assert!(matches!(engine().close(info.id), Err(Error::UnknownDocument(_))));
    assert!(matches!(engine().outline(9_999_999), Err(Error::UnknownDocument(_))));
}

#[test]
fn errors_serialize_for_the_ui() {
    let json = serde_json_like(&Error::WrongPassword);
    assert_eq!(json, r#"{"kind":"wrongPassword","message":"the password is not correct"}"#);
}

#[test]
fn only_one_engine_per_process() {
    let _ = engine();
    let err = Engine::start(common::pdfium_path()).err().expect("second start fails");
    assert!(matches!(err, Error::EngineAlreadyStarted), "{err:?}");
}

#[test]
fn many_threads_share_the_engine() {
    let pdf = PdfBuilder::new().pages(3, A4.0, A4.1).build();
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let pdf = pdf.clone();
            std::thread::spawn(move || {
                for _ in 0..10 {
                    let info = engine().open_bytes(pdf.clone(), None).unwrap();
                    assert_eq!(info.page_count, 3);
                    engine().close(info.id).unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
}

/// Spec goal: a 500-page PDF opens in under a second.
#[test]
fn opens_500_pages_quickly() {
    let pdf = PdfBuilder::new().pages(500, LETTER.0, LETTER.1).build();
    let start = Instant::now();
    let info = engine().open_bytes(pdf, None).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(info.pages.len(), 500);
    engine().close(info.id).unwrap();
    assert!(elapsed.as_millis() < 1000, "open + info took {elapsed:?}");
    eprintln!("500-page open + info: {elapsed:?}");
}

/// Minimal JSON writer so the core needs no serde_json just for one test.
fn serde_json_like(err: &Error) -> String {
    format!(r#"{{"kind":"{}","message":"{}"}}"#, err.kind(), err)
}
