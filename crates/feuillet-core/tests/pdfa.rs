mod common;

use common::{PdfBuilder, count_in, engine, render_rgb};
use feuillet_core::{AnnotSpec, Color, DocId, FieldSpec, NewField, PdfaReport, Point, Rect};

fn ids(r: &PdfaReport) -> Vec<String> {
    let mut ids: Vec<String> = r.issues.iter().map(|i| i.id.clone()).collect();
    ids.sort();
    ids
}

/// Keeps the converted file for checking with veraPDF.
fn keep(doc: DocId, name: &str) {
    if let Some(dir) = std::env::var_os("FEUILLET_PDFA_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), engine().to_bytes(doc).unwrap()).unwrap();
    }
}

#[test]
fn a_plain_document_converts() {
    let e = engine();
    let bytes = PdfBuilder::new()
        .page(595.0, 842.0)
        .info("Title", "Annual report")
        .info("Author", "Ada & Co")
        .text(72.0, 700.0, 24.0, "Quarterly results")
        .raw_content("0.8 0.1 0.1 rg 72 600 200 40 re f")
        .build();
    let doc = e.open_bytes(bytes, None).unwrap().id;
    let before = e.pdfa_check(doc).unwrap();
    assert_eq!(before.claimed, None);
    assert_eq!(ids(&before), ["font:Helvetica", "intent", "xmp"], "{before:?}");
    assert!(before.issues.iter().all(|i| i.fixable));
    let ink = |doc| {
        count_in(
            &render_rgb(doc, 0, 1.0),
            Rect { left: 0.0, bottom: 0.0, right: 595.0, top: 842.0 },
            common::inked,
        )
    };
    let ink_before = ink(doc);

    let done = e.pdfa_convert(doc).unwrap();
    assert!(done.state.dirty && done.state.can_undo);
    assert_eq!(done.value.claimed.as_deref(), Some("2B"));
    assert!(done.value.issues.is_empty(), "{:?}", done.value);

    // It still reads and looks the same, and says what it is.
    assert_eq!(e.search(doc, "Quarterly results", Default::default()).unwrap().hits.len(), 1);
    let ink_after = ink(doc);
    assert!(
        (ink_after as f64 - ink_before as f64).abs() / (ink_before as f64) < 0.08,
        "{ink_before} → {ink_after}"
    );
    let saved = e.to_bytes(doc).unwrap();
    assert!(common::file_contains(&saved, "pdfaid:part>2<"));
    assert!(common::file_contains(&saved, "FontFile2"));
    assert!(common::file_contains(&saved, "GTS_PDFA1"));
    let copy = e.open_bytes(saved, None).unwrap();
    assert_eq!(copy.metadata.title.as_deref(), Some("Annual report"));
    assert!(e.pdfa_check(copy.id).unwrap().issues.is_empty());
    e.close(copy.id).unwrap();
    keep(doc, "plain.pdf");

    e.undo(doc).unwrap();
    assert_eq!(e.pdfa_check(doc).unwrap().claimed, None);
    e.close(doc).unwrap();
}

#[test]
fn scripts_actions_and_hidden_annotations_are_fixed() {
    let e = engine();
    let mut b = PdfBuilder::new().page(595.0, 842.0).text(72.0, 700.0, 12.0, "Body");
    let js = b.object("<< /S /JavaScript /JS (app.alert\\(1\\)) >>");
    let launch = b.object("<< /S /Launch /F (calc.exe) >>");
    let square = b.form_xobject([0.0, 0.0, 128.0, 60.0], "1 0 0 RG 2 w 1 1 126 58 re S");
    let note = b.form_xobject([0.0, 0.0, 20.0, 20.0], "1 1 0 rg 0 0 20 20 re f");
    let b = b
        .annot(&format!("<< /Type /Annot /Subtype /Link /Rect [72 600 200 620] /A {launch} >>"))
        .annot(&format!("<< /Type /Annot /Subtype /Square /Rect [72 500 200 560] /F 2 /C [1 0 0] /AP << /N {square} >> >>"))
        .annot(&format!(
            "<< /Type /Annot /Subtype /Text /Rect [300 500 320 520] /F 4 /AA << /E {js} >> /AP << /N {note} >> >>"
        ));
    let doc = e.open_bytes(b.build(), None).unwrap().id;
    let before = ids(&e.pdfa_check(doc).unwrap());
    for id in ["aa", "actions", "annot-print", "javascript"] {
        assert!(before.contains(&id.to_string()), "{id} in {before:?}");
    }
    let done = e.pdfa_convert(doc).unwrap().value;
    assert!(done.issues.is_empty(), "{done:?}");
    assert_eq!(e.annotations(doc, 0).unwrap().annotations.len(), 2, "both kept, minus their actions");
    let saved = e.to_bytes(doc).unwrap();
    for gone in ["/Launch", "/JavaScript", "calc.exe", "/AA"] {
        assert!(!common::file_contains(&saved, gone), "{gone} is gone");
    }
    assert!(common::file_contains(&saved, "/Link"), "the link stays");
    keep(doc, "actions.pdf");
    e.close(doc).unwrap();
}

#[test]
fn what_cannot_be_fixed_is_reported_and_left_alone() {
    let e = engine();
    let cmyk = PdfBuilder::new().page(595.0, 842.0).raw_content("0 0.5 1 0 k 72 600 200 40 re f").build();
    let doc = e.open_bytes(cmyk, None).unwrap().id;
    let report = e.pdfa_check(doc).unwrap();
    let blocker = report.issues.iter().find(|i| i.id == "cmyk").expect("cmyk");
    assert!(!blocker.fixable);
    let err = e.pdfa_convert(doc).unwrap_err().to_string();
    assert!(err.contains("CMYK"), "{err}");
    let state = e.doc_state(doc).unwrap();
    assert!(!state.dirty && !state.can_undo, "nothing changed");
    e.close(doc).unwrap();

    let bare = PdfBuilder::new()
        .page(595.0, 842.0)
        .annot("<< /Type /Annot /Subtype /Square /Rect [72 500 200 560] /F 4 /C [1 0 0] >>")
        .build();
    let doc = e.open_bytes(bare, None).unwrap().id;
    let report = e.pdfa_check(doc).unwrap();
    assert!(report.issues.iter().any(|i| i.id == "annot-ap" && !i.fixable), "{report:?}");
    e.close(doc).unwrap();

    let locked = PdfBuilder::new().page(595.0, 842.0).user_password("pw").build();
    let doc = e.open_bytes(locked, Some("pw".into())).unwrap().id;
    let report = e.pdfa_check(doc).unwrap();
    assert!(report.issues.iter().any(|i| i.id == "encrypt" && !i.fixable), "{report:?}");
    e.close(doc).unwrap();
}

#[test]
fn a_document_edited_in_feuillet_converts() {
    let e = engine();
    let doc = e
        .open_bytes(PdfBuilder::new().pages(2, 595.0, 842.0).text(72.0, 700.0, 14.0, "Form").build(), None)
        .unwrap()
        .id;
    let blue = Color { r: 30, g: 60, b: 200 };
    e.add_annotation(
        doc,
        0,
        AnnotSpec::Note { at: Point { x: 400.0, y: 700.0 }, text: "Check".into(), color: blue },
    )
    .unwrap();
    e.add_annotation(
        doc,
        0,
        AnnotSpec::TextBox {
            at: Point { x: 72.0, y: 640.0 },
            text: "Approved — à vérifier".into(),
            size: 14.0,
            color: blue,
            rotation: None,
        },
    )
    .unwrap();
    let field = |name: &str, field| FieldSpec { name: name.into(), field, required: false };
    let r = |b: f32| Rect { left: 72.0, bottom: b, right: 260.0, top: b + 22.0 };
    e.add_field(doc, 1, r(700.0), field("name", NewField::Text { multiline: false })).unwrap();
    e.add_field(
        doc,
        1,
        Rect { left: 72.0, bottom: 660.0, right: 88.0, top: 676.0 },
        field("ok", NewField::Checkbox),
    )
    .unwrap();
    e.set_field(doc, "name".into(), feuillet_core::FieldValue::Text { text: "Grace".into() }).unwrap();
    e.set_field(doc, "ok".into(), feuillet_core::FieldValue::Checked { checked: true }).unwrap();

    let done = e.pdfa_convert(doc).unwrap().value;
    assert!(done.issues.is_empty(), "{done:?}");
    // The form still fills.
    e.set_field(doc, "name".into(), feuillet_core::FieldValue::Text { text: "Grace Hopper".into() }).unwrap();
    let issues = e.pdfa_check(doc).unwrap().issues;
    assert!(issues.is_empty(), "filling keeps it PDF/A: {issues:?}");
    keep(doc, "edited.pdf");
    e.close(doc).unwrap();
}
