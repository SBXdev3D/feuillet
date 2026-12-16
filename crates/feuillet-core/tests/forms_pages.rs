//! Form filling and page operations.

mod common;

use common::{PdfBuilder, TempDir, count_in, engine, render_rgb};
use feuillet_core::{BlankPage, DocId, Error, FieldKind, FieldValue, FormField, Rect};

const A4: (f32, f32) = (595.0, 842.0);

/// One page with a text field, a read-only text field, a checkbox, a radio
/// group (S, M, L) and a combo box.
fn form_pdf() -> Vec<u8> {
    let mut b = PdfBuilder::new().page(A4.0, A4.1);
    let widget = "/Type /Annot /Subtype /Widget /F 4";
    let text = b.object(&format!(
        "<< {widget} /FT /Tx /T (name) /V (Ada) /DA (/Helv 12 Tf 0 g) /Rect [72 700 300 724] >>"
    ));
    let id = b.object(&format!(
        "<< {widget} /FT /Tx /Ff 1 /T (id) /V (42) /DA (/Helv 12 Tf 0 g) /Rect [320 700 400 724] >>"
    ));
    let on = b.form_xobject([0.0, 0.0, 18.0, 18.0], "0 0 0 rg 3 3 12 12 re f");
    let off = b.form_xobject([0.0, 0.0, 18.0, 18.0], "");
    let check = b.object(&format!(
        "<< {widget} /FT /Btn /T (agree) /V /Off /AS /Off /Rect [72 650 90 668] /AP << /N << /Yes {on} /Off {off} >> >> >>"
    ));
    let group = b.reserve();
    let kids: Vec<String> = ["S", "M", "L"]
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let x = 72 + i * 40;
            let state = if *name == "S" { "S" } else { "Off" };
            b.object(&format!(
                "<< {widget} /Parent {group} /AS /{state} /Rect [{x} 600 {} 618] /AP << /N << /{name} {on} /Off {off} >> >> >>",
                x + 18
            ))
        })
        .collect();
    b.define(&group, &format!("<< /FT /Btn /Ff 49152 /T (size) /V /S /Kids [{}] >>", kids.join(" ")));
    let combo = b.object(&format!(
        "<< {widget} /FT /Ch /Ff 131072 /T (color) /Opt [(Red) (Green) (Blue)] /V (Red) /DA (/Helv 12 Tf 0 g) /Rect [72 540 200 560] >>"
    ));
    for w in [&text, &id, &check, &kids[0], &kids[1], &kids[2], &combo] {
        b.widget(w);
    }
    for f in [&text, &id, &check, &group, &combo] {
        b.field(f);
    }
    b.page(A4.0, A4.1).build()
}

fn field(doc: DocId, name: &str) -> FormField {
    let fields = engine().form_fields(doc).unwrap().fields;
    fields.into_iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no field {name}"))
}

#[test]
fn form_fields_are_listed_with_their_values() {
    let e = engine();
    let doc = e.open_bytes(form_pdf(), None).unwrap().id;
    let form = e.form_fields(doc).unwrap();
    let summary: Vec<(&str, FieldKind, Option<&str>)> =
        form.fields.iter().map(|f| (f.name.as_str(), f.kind, f.value.as_deref())).collect();
    assert_eq!(
        summary,
        vec![
            ("name", FieldKind::Text, Some("Ada")),
            ("id", FieldKind::Text, Some("42")),
            ("agree", FieldKind::Checkbox, None),
            ("size", FieldKind::Radio, Some("S")),
            ("color", FieldKind::ComboBox, Some("Red")),
        ]
    );
    let size = &form.fields[3];
    assert_eq!(size.widgets.len(), 3);
    let exports: Vec<_> = size.widgets.iter().map(|w| w.export_value.as_deref().unwrap()).collect();
    assert_eq!(exports, ["S", "M", "L"]);
    assert!(form.fields[1].read_only && !form.fields[0].read_only);
    assert_eq!(form.fields[4].options, ["Red", "Green", "Blue"]);
    assert_eq!(form.pages.keys().copied().collect::<Vec<_>>(), [0], "geometry for pages with fields");

    // A document without a form has no fields.
    let plain = e.open_bytes(PdfBuilder::new().page(A4.0, A4.1).build(), None).unwrap().id;
    assert!(e.form_fields(plain).unwrap().fields.is_empty());
    e.close(plain).unwrap();
    e.close(doc).unwrap();
}

#[test]
fn filling_each_kind_of_field() {
    let e = engine();
    let doc = e.open_bytes(form_pdf(), None).unwrap().id;
    let name_rect = Rect { left: 72.0, bottom: 700.0, right: 300.0, top: 724.0 };
    let inked = |p: &[u8]| p.iter().all(|&c| c < 120);
    let before = count_in(&render_rgb(doc, 0, 1.0), name_rect, inked);

    let s = e
        .set_field(doc, "name".into(), FieldValue::Text { text: "Grace Brewster Murray Hopper".into() })
        .unwrap();
    assert_eq!(s.state.changed, Some(vec![0]));
    assert!(s.state.dirty);
    assert_eq!(field(doc, "name").value.as_deref(), Some("Grace Brewster Murray Hopper"));
    let after = count_in(&render_rgb(doc, 0, 1.0), name_rect, inked);
    assert!(after > before + 50, "the new, longer value is drawn: {before} → {after}");

    e.set_field(doc, "agree".into(), FieldValue::Checked { checked: true }).unwrap();
    assert_eq!(field(doc, "agree").value.as_deref(), Some("Yes"));
    e.set_field(doc, "agree".into(), FieldValue::Checked { checked: false }).unwrap();
    assert_eq!(field(doc, "agree").value, None);
    e.set_field(doc, "agree".into(), FieldValue::Checked { checked: true }).unwrap();

    e.set_field(doc, "size".into(), FieldValue::Choice { value: "L".into() }).unwrap();
    let size = field(doc, "size");
    assert_eq!(size.value.as_deref(), Some("L"));
    assert_eq!(size.widgets.iter().map(|w| w.checked).collect::<Vec<_>>(), [false, false, true]);

    e.set_field(doc, "color".into(), FieldValue::Choice { value: "Blue".into() }).unwrap();
    assert_eq!(field(doc, "color").value.as_deref(), Some("Blue"));

    // Everything survives a save and reload.
    let copy = e.open_bytes(e.to_bytes(doc).unwrap(), None).unwrap().id;
    let values: Vec<Option<String>> =
        e.form_fields(copy).unwrap().fields.into_iter().map(|f| f.value).collect();
    assert_eq!(
        values,
        [Some("Grace Brewster Murray Hopper"), Some("42"), Some("Yes"), Some("L"), Some("Blue")]
            .map(|v| v.map(String::from))
    );
    e.close(copy).unwrap();

    // Undo walks the values back.
    e.undo(doc).unwrap();
    assert_eq!(field(doc, "color").value.as_deref(), Some("Red"));
    e.close(doc).unwrap();
}

#[test]
fn bad_field_requests_change_nothing() {
    let e = engine();
    let doc = e.open_bytes(form_pdf(), None).unwrap().id;
    let cases = [
        ("nope", FieldValue::Text { text: "x".into() }),
        ("id", FieldValue::Text { text: "x".into() }),
        ("size", FieldValue::Choice { value: "XL".into() }),
        ("color", FieldValue::Choice { value: "Purple".into() }),
        ("agree", FieldValue::Text { text: "x".into() }),
    ];
    for (name, value) in cases {
        let res = e.set_field(doc, name.into(), value.clone());
        assert!(matches!(res, Err(Error::InvalidRequest(_))), "{name} {value:?}: {res:?}");
    }
    assert!(!e.doc_state(doc).unwrap().can_undo);
    assert_eq!(field(doc, "id").value.as_deref(), Some("42"));
    e.close(doc).unwrap();
}

/// Four pages 100, 200, 300 and 400 points wide, so each is recognisable.
fn numbered_doc() -> DocId {
    let pdf =
        PdfBuilder::new().page(100.0, 500.0).page(200.0, 500.0).page(300.0, 500.0).page(400.0, 500.0).build();
    engine().open_bytes(pdf, None).unwrap().id
}

fn widths(doc: DocId) -> Vec<f32> {
    engine().info(doc).unwrap().pages.iter().map(|p| p.width).collect()
}

#[test]
fn rotate_delete_insert_and_reorder() {
    let e = engine();
    let doc = numbered_doc();

    let s = e.rotate_pages(doc, vec![1], 90).unwrap();
    assert_eq!(s.changed, None, "page operations refresh everything");
    assert_eq!(e.info(doc).unwrap().pages[1].width, 500.0, "turned sideways");
    assert_eq!(e.page_geometry(doc, 1).unwrap().rotation, 90);
    e.rotate_pages(doc, vec![1], -90).unwrap();
    assert_eq!(e.page_geometry(doc, 1).unwrap().rotation, 0);
    e.rotate_pages(doc, vec![0, 3], 270).unwrap();
    assert_eq!(e.page_geometry(doc, 3).unwrap().rotation, 270);
    e.rotate_pages(doc, vec![0, 3], 90).unwrap();

    e.reorder_pages(doc, vec![3, 1, 0, 2]).unwrap();
    assert_eq!(widths(doc), [400.0, 200.0, 100.0, 300.0]);

    e.delete_pages(doc, vec![0, 2]).unwrap();
    assert_eq!(widths(doc), [200.0, 300.0]);

    e.insert_blank(doc, 1, None).unwrap();
    assert_eq!(widths(doc), [200.0, 200.0, 300.0], "same size as the page before");
    e.insert_blank(doc, 3, Some(BlankPage { width: 612.0, height: 792.0 })).unwrap();
    assert_eq!(widths(doc), [200.0, 200.0, 300.0, 612.0]);
    e.insert_blank(doc, 0, None).unwrap();
    assert_eq!(widths(doc)[0], 200.0, "at the start, same size as the first page");

    // Every step is one undo.
    for _ in 0..3 {
        e.undo(doc).unwrap();
    }
    assert_eq!(widths(doc), [200.0, 300.0]);
    e.undo(doc).unwrap();
    assert_eq!(widths(doc), [400.0, 200.0, 100.0, 300.0]);
    e.close(doc).unwrap();
}

#[test]
fn bad_page_requests_change_nothing() {
    let e = engine();
    let doc = numbered_doc();
    assert!(matches!(e.rotate_pages(doc, vec![0], 45), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.rotate_pages(doc, vec![7], 90), Err(Error::PageOutOfRange { page: 7, count: 4 })));
    assert!(matches!(e.delete_pages(doc, vec![0, 1, 2, 3]), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.delete_pages(doc, vec![1, 1]), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.delete_pages(doc, vec![]), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.reorder_pages(doc, vec![0, 1, 2]), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.reorder_pages(doc, vec![0, 1, 1, 2]), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.insert_blank(doc, 9, None), Err(Error::PageOutOfRange { .. })));
    let huge = BlankPage { width: 1e6, height: 10.0 };
    assert!(matches!(e.insert_blank(doc, 0, Some(huge)), Err(Error::InvalidRequest(_))));
    assert!(matches!(e.merge_bytes(doc, b"not a pdf".to_vec(), 0, None), Err(Error::InvalidPdf)));
    assert_eq!(widths(doc), [100.0, 200.0, 300.0, 400.0]);
    assert!(!e.doc_state(doc).unwrap().can_undo);
    e.close(doc).unwrap();
}

#[test]
fn merge_and_extract() {
    let e = engine();
    let doc = numbered_doc();
    let other = PdfBuilder::new().page(50.0, 50.0).page(60.0, 60.0).build();
    e.merge_bytes(doc, other, 1, None).unwrap();
    assert_eq!(widths(doc), [100.0, 50.0, 60.0, 200.0, 300.0, 400.0]);

    let locked = PdfBuilder::new().page(70.0, 70.0).user_password("pw").build();
    assert!(matches!(e.merge_bytes(doc, locked.clone(), 0, None), Err(Error::PasswordRequired)));
    e.merge_bytes(doc, locked, 6, Some("pw".into())).unwrap();
    assert_eq!(widths(doc).last(), Some(&70.0));

    let before = e.doc_state(doc).unwrap();
    let dir = TempDir::new("extract");
    let out = dir.0.join("picked.pdf");
    e.extract(doc, vec![4, 0], &out).unwrap();
    let picked = e.open(&out, None).unwrap();
    assert_eq!(picked.pages.iter().map(|p| p.width).collect::<Vec<_>>(), [300.0, 100.0]);
    assert_eq!(e.doc_state(doc).unwrap().rev, before.rev, "extracting leaves the document alone");
    e.close(picked.id).unwrap();
    e.close(doc).unwrap();
}
