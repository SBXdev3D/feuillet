mod common;

use common::{PdfBuilder, count_in, engine, render_rgb};
use feuillet_core::{DocId, FieldKind, FieldSpec, FieldValue, FormField, NewField, Rect};

fn field(doc: DocId, name: &str) -> FormField {
    let fields = engine().form_fields(doc).unwrap().fields;
    fields.into_iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no field {name}"))
}

fn spec(name: &str, field: NewField) -> FieldSpec {
    FieldSpec { name: name.into(), field, required: false }
}

fn rect(left: f32, bottom: f32, w: f32, h: f32) -> Rect {
    Rect { left, bottom, right: left + w, top: bottom + h }
}

fn list(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn every_kind_of_field_is_added_and_filled() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().pages(2, 595.0, 842.0).build(), None).unwrap().id;
    let name_box = rect(72.0, 700.0, 240.0, 24.0);
    let blank = count_in(&render_rgb(doc, 0, 1.0), name_box, common::inked);
    assert_eq!(blank, 0);

    let s = e
        .add_field(
            doc,
            0,
            name_box,
            FieldSpec { required: true, ..spec("name", NewField::Text { multiline: false }) },
        )
        .unwrap();
    assert_eq!(s.state.changed, Some(vec![0]));
    e.add_field(doc, 0, rect(72.0, 560.0, 240.0, 80.0), spec("notes", NewField::Text { multiline: true }))
        .unwrap();
    e.add_field(doc, 0, rect(72.0, 520.0, 16.0, 16.0), spec("agree", NewField::Checkbox)).unwrap();
    e.add_field(
        doc,
        1,
        rect(72.0, 700.0, 160.0, 22.0),
        spec("size", NewField::ComboBox { options: list(&["S", " M ", "L", ""]), editable: false }),
    )
    .unwrap();
    e.add_field(
        doc,
        1,
        rect(72.0, 560.0, 160.0, 80.0),
        spec("color", NewField::ListBox { options: list(&["Red", "Blue"]) }),
    )
    .unwrap();

    // Listed as made, and drawn: the empty name field shows its border.
    let fields = e.form_fields(doc).unwrap().fields;
    let summary: Vec<(String, FieldKind, bool, bool, bool, Vec<String>)> = fields
        .iter()
        .map(|f| (f.name.clone(), f.kind, f.required, f.multiline, f.editable, f.options.clone()))
        .collect();
    assert_eq!(
        summary,
        vec![
            ("name".into(), FieldKind::Text, true, false, false, vec![]),
            ("notes".into(), FieldKind::Text, false, true, false, vec![]),
            ("agree".into(), FieldKind::Checkbox, false, false, false, vec![]),
            ("size".into(), FieldKind::ComboBox, false, false, false, list(&["S", "M", "L"])),
            ("color".into(), FieldKind::ListBox, false, false, false, list(&["Red", "Blue"])),
        ]
    );
    assert_eq!(field(doc, "size").widgets[0].page, 1);
    let border = count_in(&render_rgb(doc, 0, 1.0), name_box, common::inked);
    assert!(border > 300, "border drawn: {border}");

    e.set_field(doc, "name".into(), FieldValue::Text { text: "Grace Hopper".into() }).unwrap();
    e.set_field(doc, "notes".into(), FieldValue::Text { text: "Line one\nLine two".into() }).unwrap();
    e.set_field(doc, "agree".into(), FieldValue::Checked { checked: true }).unwrap();
    e.set_field(doc, "size".into(), FieldValue::Choice { value: "M".into() }).unwrap();
    e.set_field(doc, "color".into(), FieldValue::Choice { value: "Blue".into() }).unwrap();
    let filled = count_in(&render_rgb(doc, 0, 1.0), name_box, common::inked);
    assert!(filled > border + 100, "the value is drawn: {border} → {filled}");
    let check_box = rect(72.0, 520.0, 16.0, 16.0);
    let dark = |p: &[u8]| p.iter().all(|&c| c < 100);
    assert!(count_in(&render_rgb(doc, 0, 1.0), check_box.inflate(-3.0), dark) > 10, "the check is drawn");

    // Everything survives saving.
    if let Some(dir) = std::env::var_os("FEUILLET_FIELDS_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("fields.pdf"), e.to_bytes(doc).unwrap()).unwrap();
    }
    let copy = e.open_bytes(e.to_bytes(doc).unwrap(), None).unwrap().id;
    // PDFium keeps line breaks in text fields as CR LF.
    let values: Vec<Option<String>> = e
        .form_fields(copy)
        .unwrap()
        .fields
        .into_iter()
        .map(|f| f.value.map(|v| v.replace("\r\n", "\n")))
        .collect();
    assert_eq!(
        values,
        [Some("Grace Hopper"), Some("Line one\nLine two"), Some("Yes"), Some("M"), Some("Blue")]
            .map(|v| v.map(String::from))
    );
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}

#[test]
fn bad_fields_are_refused() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    let r = rect(72.0, 700.0, 100.0, 20.0);
    e.add_field(doc, 0, r, spec("name", NewField::Text { multiline: false })).unwrap();
    for (page, rect, spec) in [
        (0, r, spec("name", NewField::Checkbox)),
        (0, r, spec("a.b", NewField::Checkbox)),
        (0, r, spec(" ", NewField::Checkbox)),
        (0, r, spec("pick", NewField::ListBox { options: list(&["", " "]) })),
        (0, rect(72.0, 700.0, 2.0, 20.0), spec("tiny", NewField::Checkbox)),
        (3, r, spec("far", NewField::Checkbox)),
    ] {
        assert!(e.add_field(doc, page, rect, spec.clone()).is_err(), "{spec:?}");
    }
    assert!(e.delete_field(doc, "missing".into()).is_err());
    assert!(
        e.update_field(doc, "name".into(), spec("name", NewField::Checkbox)).is_err(),
        "kind can't change"
    );
    // Nothing changed: one field, and one step to undo.
    let names: Vec<String> = e.form_fields(doc).unwrap().fields.into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["name"]);
    e.undo(doc).unwrap();
    assert!(e.form_fields(doc).unwrap().fields.is_empty());
    assert!(!e.doc_state(doc).unwrap().can_undo);
    e.close(doc).unwrap();
}

#[test]
fn fields_are_changed_and_deleted() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().pages(2, 595.0, 842.0).build(), None).unwrap().id;
    let combo = |options: &[&str], editable| NewField::ComboBox { options: list(options), editable };
    e.add_field(doc, 1, rect(72.0, 700.0, 160.0, 22.0), spec("size", combo(&["S", "M", "L"], false)))
        .unwrap();
    e.add_field(doc, 0, rect(72.0, 600.0, 160.0, 22.0), spec("city", NewField::Text { multiline: false }))
        .unwrap();
    e.set_field(doc, "size".into(), FieldValue::Choice { value: "L".into() }).unwrap();

    // Renamed, made required and editable, with fewer options: "L" goes.
    let s = e
        .update_field(
            doc,
            "size".into(),
            FieldSpec { required: true, ..spec("shirt", combo(&["S", "M"], false)) },
        )
        .unwrap();
    assert_eq!(s.state.changed, Some(vec![1]));
    let f = field(doc, "shirt");
    assert_eq!((f.required, f.options.clone(), f.value.clone()), (true, list(&["S", "M"]), None));
    e.update_field(doc, "shirt".into(), spec("shirt", combo(&["S", "M"], true))).unwrap();
    let f = field(doc, "shirt");
    assert!(f.editable && !f.required);
    assert!(e.update_field(doc, "shirt".into(), spec("city", combo(&["S"], false))).is_err(), "name taken");

    // Deleted from the form and the page; undo brings it back.
    let s = e.delete_field(doc, "shirt".into()).unwrap();
    assert_eq!(s.state.changed, Some(vec![1]));
    let names: Vec<String> = e.form_fields(doc).unwrap().fields.into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["city"]);
    assert!(e.annotations(doc, 1).unwrap().annotations.is_empty());
    e.undo(doc).unwrap();
    assert_eq!(field(doc, "shirt").widgets[0].page, 1);
    e.close(doc).unwrap();
}

#[test]
fn a_field_on_a_turned_page_fills_upright() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().rotated_page(595.0, 842.0, 90).build(), None).unwrap().id;
    // As shown, 842 wide: a wide box near the top left, turned into PDF space.
    let g = e.page_geometry(doc, 0).unwrap();
    let (x0, y0) = g.to_pdf(60.0, 60.0);
    let (x1, y1) = g.to_pdf(460.0, 90.0);
    let pdf = Rect { left: x0, bottom: y0, right: x1, top: y1 }.normalized();
    e.add_field(doc, 0, pdf, spec("title", NewField::Text { multiline: false })).unwrap();
    e.set_field(doc, "title".into(), FieldValue::Text { text: "WWWWWWWWWWWWWWWWWWWW".into() }).unwrap();

    let img = render_rgb(doc, 0, 1.0);
    assert_eq!((img.0, img.1), (842, 595));
    let dark = |p: &[u8]| p.iter().all(|&c| c < 100);
    // In the image as shown, from its bottom: text runs along the wide box.
    let view = |x: f32, y: f32, w: f32, h: f32| Rect {
        left: x,
        right: x + w,
        top: 595.0 - y,
        bottom: 595.0 - y - h,
    };
    let left_half = count_in(&img, view(64.0, 64.0, 196.0, 22.0), dark);
    let right_half = count_in(&img, view(260.0, 64.0, 196.0, 22.0), dark);
    assert!(left_half > 200 && right_half > 100, "left {left_half}, right {right_half}");
    e.close(doc).unwrap();
}
