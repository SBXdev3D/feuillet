//! Annotations, undo/redo and saving.

mod common;

use common::{PdfBuilder, TempDir, count_in, engine, inked, render_rgb};
use feuillet_core::{
    AnnotEdit, AnnotSpec, Color, DocId, Error, MAX_UNDO_STEPS, MarkupStyle, Point, Rect, ShapeKind,
};

const A4: (f32, f32) = (595.0, 842.0);
const RED: Color = Color { r: 220, g: 30, b: 30 };
const BLUE: Color = Color { r: 20, g: 60, b: 220 };
const YELLOW: Color = Color { r: 255, g: 220, b: 0 };

fn rect(left: f32, bottom: f32, right: f32, top: f32) -> Rect {
    Rect { left, bottom, right, top }
}

fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

fn text_doc() -> DocId {
    let pdf = PdfBuilder::new()
        .page(A4.0, A4.1)
        .text(72.0, 770.0, 24.0, "Hello Feuillet")
        .page(A4.0, A4.1)
        .rotated_page(A4.0, A4.1, 90)
        .build();
    engine().open_bytes(pdf, None).unwrap().id
}

fn reddish(p: &[u8]) -> bool {
    p[0] > 150 && p[1] < 110 && p[2] < 110
}

fn bluish(p: &[u8]) -> bool {
    p[2] > 150 && p[0] < 110
}

fn one_of_each() -> Vec<(AnnotSpec, &'static str)> {
    vec![
        (
            AnnotSpec::Markup {
                style: MarkupStyle::Highlight,
                quads: vec![rect(70.0, 762.0, 250.0, 792.0)],
                color: YELLOW,
            },
            "highlight",
        ),
        (
            AnnotSpec::Markup {
                style: MarkupStyle::Underline,
                quads: vec![rect(70.0, 700.0, 250.0, 720.0)],
                color: RED,
            },
            "underline",
        ),
        (AnnotSpec::Note { at: pt(400.0, 780.0), text: "Check this".into(), color: YELLOW }, "note"),
        (
            AnnotSpec::TextBox {
                at: pt(72.0, 650.0),
                text: "Text box\nsecond line".into(),
                size: 18.0,
                color: Color::BLACK,
                rotation: None,
            },
            "textBox",
        ),
        (
            AnnotSpec::Ink {
                strokes: vec![vec![pt(72.0, 500.0), pt(150.0, 560.0), pt(230.0, 500.0)]],
                color: BLUE,
                width: 3.0,
            },
            "ink",
        ),
        (
            AnnotSpec::Shape {
                shape: ShapeKind::Square,
                rect: rect(300.0, 480.0, 420.0, 560.0),
                color: RED,
                width: 2.0,
            },
            "square",
        ),
        (
            AnnotSpec::Shape {
                shape: ShapeKind::Circle,
                rect: rect(440.0, 480.0, 540.0, 560.0),
                color: BLUE,
                width: 2.0,
            },
            "circle",
        ),
        (AnnotSpec::Arrow { from: pt(72.0, 400.0), to: pt(250.0, 440.0), color: RED, width: 2.0 }, "arrow"),
    ]
}

#[test]
fn every_kind_is_listed_drawn_and_survives_a_reload() {
    let e = engine();
    let doc = text_doc();
    let blank = render_rgb(doc, 0, 1.0);

    for (spec, kind) in one_of_each() {
        let added = e.add_annotation(doc, 0, spec.clone()).unwrap();
        assert_eq!(added.state.changed, Some(vec![0]));
        assert!(added.state.dirty && added.state.can_undo);
        let list = e.annotations(doc, 0).unwrap().annotations;
        let a = &list[added.value as usize];
        assert_eq!(a.kind, kind);
        assert_eq!(a.spec.as_ref(), Some(&spec_with_rotation(spec, 0)));
        assert_eq!(a.color, Some(a.spec.as_ref().unwrap().color()));
        assert!(a.modified.is_some());
    }

    // Each annotation changed pixels inside its own rectangle.
    let list = e.annotations(doc, 0).unwrap().annotations;
    assert_eq!(list.len(), 8);
    let img = render_rgb(doc, 0, 1.0);
    for a in &list {
        let before = count_in(&blank, a.rect, inked);
        let after = count_in(&img, a.rect, inked);
        assert!(after > before + 20, "{} is not drawn: {before} → {after} inked pixels", a.kind);
    }

    // Saved and reopened, they look the same: the appearance is in the file.
    let bytes = e.to_bytes(doc).unwrap();
    let copy = e.open_bytes(bytes, None).unwrap().id;
    let reloaded = render_rgb(copy, 0, 1.0);
    assert_eq!(reloaded.2, img.2, "the reopened page renders identically");
    let again = e.annotations(copy, 0).unwrap().annotations;
    assert_eq!(
        again.iter().map(|a| a.kind).collect::<Vec<_>>(),
        list.iter().map(|a| a.kind).collect::<Vec<_>>()
    );
    assert!(again.iter().all(|a| a.spec.is_some()));
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}

fn spec_with_rotation(spec: AnnotSpec, page_rotation: u16) -> AnnotSpec {
    match spec {
        AnnotSpec::TextBox { at, text, size, color, rotation } => {
            AnnotSpec::TextBox { at, text, size, color, rotation: rotation.or(Some(page_rotation)) }
        }
        other => other,
    }
}

#[test]
fn text_boxes_read_upright_on_rotated_pages() {
    let e = engine();
    let doc = text_doc();
    let text = "A fairly long single line of text";
    let spec = AnnotSpec::TextBox {
        at: pt(100.0, 100.0),
        text: text.into(),
        size: 14.0,
        color: RED,
        rotation: None,
    };

    let flat = e.add_annotation(doc, 1, spec.clone()).unwrap().value;
    let flat = e.annotations(doc, 1).unwrap().annotations[flat as usize].rect;
    assert!(flat.right - flat.left > 3.0 * (flat.top - flat.bottom), "wide on an upright page: {flat:?}");
    assert!((flat.left - 100.0).abs() < 0.5 && (flat.top - 100.0).abs() < 0.5, "anchored at the top left");

    // On a page turned 90° clockwise, upright text runs up the page in PDF space.
    let turned = e.add_annotation(doc, 2, spec).unwrap().value;
    let a = &e.annotations(doc, 2).unwrap().annotations[turned as usize];
    let r = a.rect;
    assert!(r.top - r.bottom > 3.0 * (r.right - r.left), "tall in PDF space: {r:?}");
    assert!(matches!(a.spec, Some(AnnotSpec::TextBox { rotation: Some(90), .. })));
    e.close(doc).unwrap();
}

#[test]
fn moving_restyling_and_retexting() {
    let e = engine();
    let doc = text_doc();
    let square = AnnotSpec::Shape {
        shape: ShapeKind::Square,
        rect: rect(100.0, 100.0, 200.0, 200.0),
        color: RED,
        width: 3.0,
    };
    let i = e.add_annotation(doc, 0, square).unwrap().value;

    let moved = e.update_annotation(doc, 0, i, AnnotEdit::Move { dx: 200.0, dy: 300.0 }).unwrap();
    let a = &e.annotations(doc, 0).unwrap().annotations[moved.value as usize];
    assert!(
        matches!(a.spec, Some(AnnotSpec::Shape { rect: r, .. }) if r == rect(300.0, 400.0, 400.0, 500.0))
    );
    let img = render_rgb(doc, 0, 1.0);
    assert_eq!(count_in(&img, rect(95.0, 95.0, 205.0, 205.0), reddish), 0, "nothing left behind");
    assert!(count_in(&img, a.rect, reddish) > 100);

    let blue = AnnotSpec::Shape {
        shape: ShapeKind::Square,
        rect: rect(300.0, 400.0, 400.0, 500.0),
        color: BLUE,
        width: 3.0,
    };
    let restyled = e.update_annotation(doc, 0, moved.value, AnnotEdit::Replace { spec: blue }).unwrap();
    let img = render_rgb(doc, 0, 1.0);
    let r = e.annotations(doc, 0).unwrap().annotations[restyled.value as usize].rect;
    assert!(count_in(&img, r, bluish) > 100 && count_in(&img, r, reddish) == 0);

    let note = AnnotSpec::Note { at: pt(50.0, 50.0), text: "first".into(), color: YELLOW };
    let n = e.add_annotation(doc, 0, note).unwrap().value;
    let n = e.update_annotation(doc, 0, n, AnnotEdit::SetText { text: "second".into() }).unwrap().value;
    let a = &e.annotations(doc, 0).unwrap().annotations[n as usize];
    assert_eq!(a.contents.as_deref(), Some("second"));
    assert!(matches!(&a.spec, Some(AnnotSpec::Note { text, .. }) if text == "second"));

    // A comment on a shape is kept when the shape is rebuilt.
    let i = restyled.value;
    let i = e.update_annotation(doc, 0, i, AnnotEdit::SetText { text: "why".into() }).unwrap().value;
    let i = e.update_annotation(doc, 0, i, AnnotEdit::Move { dx: -10.0, dy: 0.0 }).unwrap().value;
    assert_eq!(e.annotations(doc, 0).unwrap().annotations[i as usize].contents.as_deref(), Some("why"));
    e.close(doc).unwrap();
}

#[test]
fn annotations_from_other_apps_can_be_moved_retexted_and_deleted() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(A4.0, A4.1)
        .annot("<< /Type /Annot /Subtype /Square /Rect [100 100 200 200] /C [0 0 1] /BS << /W 4 >> /Contents (From elsewhere) >>")
        .annot("<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] >>")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;

    let list = e.annotations(doc, 0).unwrap().annotations;
    assert_eq!(list.len(), 1, "links are not listed");
    let a = &list[0];
    assert_eq!((a.kind, a.subtype), ("square", "Square"));
    assert_eq!(a.spec, None);
    assert_eq!(a.contents.as_deref(), Some("From elsewhere"));
    assert_eq!(a.rect, rect(100.0, 100.0, 200.0, 200.0));

    let replace =
        AnnotEdit::Replace { spec: AnnotSpec::Note { at: pt(0.0, 0.0), text: String::new(), color: RED } };
    assert!(matches!(e.update_annotation(doc, 0, 0, replace), Err(Error::InvalidRequest(_))));
    assert!(
        matches!(
            e.update_annotation(doc, 0, 1, AnnotEdit::Move { dx: 1.0, dy: 1.0 }),
            Err(Error::InvalidRequest(_))
        ),
        "the link is not editable here"
    );

    let i = e.update_annotation(doc, 0, 0, AnnotEdit::Move { dx: 100.0, dy: 0.0 }).unwrap().value;
    assert_eq!(i, 0, "moved in place");
    let i = e.update_annotation(doc, 0, i, AnnotEdit::SetText { text: "Changed".into() }).unwrap().value;
    let a = &e.annotations(doc, 0).unwrap().annotations[i as usize];
    assert_eq!(a.rect, rect(200.0, 100.0, 300.0, 200.0));
    assert_eq!(a.contents.as_deref(), Some("Changed"));
    let img = render_rgb(doc, 0, 1.0);
    assert!(count_in(&img, a.rect, bluish) > 100, "its appearance moved with it");

    e.delete_annotation(doc, 0, 0).unwrap();
    assert!(e.annotations(doc, 0).unwrap().annotations.is_empty());
    e.close(doc).unwrap();
}

#[test]
fn bad_specs_and_indexes_change_nothing() {
    let e = engine();
    let doc = text_doc();
    let bad = [
        AnnotSpec::Markup { style: MarkupStyle::Highlight, quads: vec![], color: RED },
        AnnotSpec::TextBox { at: pt(0.0, 0.0), text: "  ".into(), size: 12.0, color: RED, rotation: None },
        AnnotSpec::TextBox { at: pt(0.0, 0.0), text: "x".into(), size: 0.0, color: RED, rotation: None },
        AnnotSpec::Ink { strokes: vec![vec![]], color: RED, width: 2.0 },
        AnnotSpec::Ink { strokes: vec![vec![pt(f32::NAN, 0.0)]], color: RED, width: 2.0 },
        AnnotSpec::Shape {
            shape: ShapeKind::Circle,
            rect: rect(0.0, 0.0, 0.5, 10.0),
            color: RED,
            width: 1.0,
        },
        AnnotSpec::Arrow { from: pt(0.0, 0.0), to: pt(10.0, 10.0), color: RED, width: 0.0 },
    ];
    for spec in bad {
        assert!(matches!(e.add_annotation(doc, 0, spec.clone()), Err(Error::InvalidRequest(_))), "{spec:?}");
    }
    let note = AnnotSpec::Note { at: pt(10.0, 10.0), text: String::new(), color: RED };
    assert!(matches!(
        e.add_annotation(doc, 9, note.clone()),
        Err(Error::PageOutOfRange { page: 9, count: 3 })
    ));
    assert!(matches!(e.delete_annotation(doc, 0, 0), Err(Error::InvalidRequest(_))));

    let state = e.doc_state(doc).unwrap();
    assert!(!state.dirty && !state.can_undo, "failed edits leave no history");
    assert!(e.annotations(doc, 0).unwrap().annotations.is_empty());
    e.close(doc).unwrap();
}

#[test]
fn undo_and_redo_walk_through_snapshots() {
    let e = engine();
    let doc = text_doc();
    let note = |text: &str| AnnotSpec::Note { at: pt(100.0, 100.0), text: text.into(), color: RED };
    let rev0 = e.doc_state(doc).unwrap().rev;

    e.add_annotation(doc, 0, note("one")).unwrap();
    e.add_annotation(doc, 1, note("two")).unwrap();
    let count = |page| e.annotations(doc, page).unwrap().annotations.len();
    assert_eq!((count(0), count(1)), (1, 1));

    let s = e.undo(doc).unwrap();
    assert_eq!(s.changed, Some(vec![1]), "undo reports the page the edit touched");
    assert!(s.can_undo && s.can_redo && s.dirty);
    assert_eq!((count(0), count(1)), (1, 0));
    let s = e.undo(doc).unwrap();
    assert!(!s.can_undo && s.can_redo);
    assert!(!s.dirty, "back to the file as opened");
    assert_eq!((count(0), count(1)), (0, 0));
    assert!(matches!(e.undo(doc), Err(Error::InvalidRequest(_))));

    let s = e.redo(doc).unwrap();
    assert_eq!(s.changed, Some(vec![0]));
    assert!(s.dirty);
    assert_eq!((count(0), count(1)), (1, 0));
    assert!(s.rev > rev0 + 3, "every step bumps the revision");

    // A new edit clears the redo stack.
    e.add_annotation(doc, 2, note("three")).unwrap();
    let s = e.doc_state(doc).unwrap();
    assert!(!s.can_redo);
    assert!(matches!(e.redo(doc), Err(Error::InvalidRequest(_))));
    e.close(doc).unwrap();
}

#[test]
fn undo_keeps_a_bounded_number_of_steps() {
    let e = engine();
    let doc = text_doc();
    for i in 0..MAX_UNDO_STEPS + 5 {
        let spec = AnnotSpec::Note { at: pt(10.0 + i as f32, 100.0), text: format!("{i}"), color: RED };
        e.add_annotation(doc, 0, spec).unwrap();
    }
    let mut undone = 0;
    while e.doc_state(doc).unwrap().can_undo {
        e.undo(doc).unwrap();
        undone += 1;
    }
    assert_eq!(undone, MAX_UNDO_STEPS);
    assert_eq!(e.annotations(doc, 0).unwrap().annotations.len(), 5, "the oldest edits stay");
    assert!(e.doc_state(doc).unwrap().dirty, "the opened state is gone, so still unsaved");
    e.close(doc).unwrap();
}

#[test]
fn save_writes_atomically_and_clears_dirty() {
    let e = engine();
    let dir = TempDir::new("save");
    let path = dir.0.join("doc.pdf");
    std::fs::write(&path, PdfBuilder::new().page(A4.0, A4.1).build()).unwrap();

    let doc = e.open(&path, None).unwrap().id;
    let spec = AnnotSpec::Note { at: pt(100.0, 100.0), text: "saved".into(), color: RED };
    e.add_annotation(doc, 0, spec).unwrap();
    assert!(e.doc_state(doc).unwrap().dirty);

    let s = e.save(doc).unwrap();
    assert!(!s.dirty && s.can_undo, "saving keeps the undo history");
    assert_eq!(dir.files(), vec!["doc.pdf"], "no temporary file left behind");

    let reopened = e.open(&path, None).unwrap().id;
    let list = e.annotations(reopened, 0).unwrap().annotations;
    assert_eq!(list[0].contents.as_deref(), Some("saved"));
    e.close(reopened).unwrap();

    // Undoing past the save makes the document dirty again; redo cleans it.
    assert!(e.undo(doc).unwrap().dirty);
    assert!(!e.redo(doc).unwrap().dirty);

    // Save As moves the document to the new file.
    let other = dir.0.join("copy.pdf");
    let info = e.save_as(doc, &other).unwrap();
    assert_eq!(info.file_name.as_deref(), Some("copy.pdf"));
    assert!(!info.dirty);
    assert_eq!(dir.files(), vec!["copy.pdf", "doc.pdf"]);
    e.close(doc).unwrap();

    // A document opened from memory has no file to save over.
    let mem = e.open_bytes(PdfBuilder::new().page(A4.0, A4.1).build(), None).unwrap().id;
    assert!(matches!(e.save(mem), Err(Error::InvalidRequest(_))));
    e.close(mem).unwrap();
}

#[cfg(unix)]
#[test]
fn save_keeps_the_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let e = engine();
    let dir = TempDir::new("perms");
    let path = dir.0.join("doc.pdf");
    std::fs::write(&path, PdfBuilder::new().page(A4.0, A4.1).build()).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).unwrap();
    let doc = e.open(&path, None).unwrap().id;
    e.add_annotation(doc, 0, AnnotSpec::Note { at: pt(1.0, 30.0), text: "x".into(), color: RED }).unwrap();
    e.save(doc).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o640);
    e.close(doc).unwrap();
}

#[test]
fn encrypted_documents_undo_and_save() {
    let e = engine();
    let dir = TempDir::new("encrypted");
    let path = dir.0.join("secret.pdf");
    std::fs::write(&path, PdfBuilder::new().page(A4.0, A4.1).user_password("pw").build()).unwrap();

    let doc = e.open(&path, Some("pw".into())).unwrap().id;
    let spec = AnnotSpec::Note { at: pt(100.0, 100.0), text: "hidden".into(), color: RED };
    e.add_annotation(doc, 0, spec.clone()).unwrap();
    e.undo(doc).unwrap();
    e.redo(doc).unwrap();
    e.save(doc).unwrap();
    e.close(doc).unwrap();

    assert!(matches!(e.open(&path, None), Err(Error::PasswordRequired)), "still encrypted after saving");
    let doc = e.open(&path, Some("pw".into())).unwrap().id;
    assert_eq!(e.annotations(doc, 0).unwrap().annotations[0].contents.as_deref(), Some("hidden"));
    e.close(doc).unwrap();
}

#[test]
fn highlights_leave_the_text_readable() {
    let e = engine();
    let doc = text_doc();
    // "Hello Feuillet" is drawn at (72, 770) in 24 pt.
    let over = rect(70.0, 764.0, 240.0, 792.0);
    let dark = |p: &[u8]| p.iter().all(|&c| c < 90);
    let before = count_in(&render_rgb(doc, 0, 1.0), over, dark);
    let spec = AnnotSpec::Markup { style: MarkupStyle::Highlight, quads: vec![over], color: YELLOW };
    e.add_annotation(doc, 0, spec).unwrap();
    let img = render_rgb(doc, 0, 1.0);
    let after = count_in(&img, over, dark);
    assert!(before > 200 && after * 10 >= before * 9, "text stays dark: {before} → {after}");
    let yellow = |p: &[u8]| p[0] > 200 && p[1] > 180 && p[2] < 120;
    assert!(count_in(&img, over, yellow) > 1000, "and the background turns yellow");
    e.close(doc).unwrap();
}

/// A document of several megabytes: four pages, each with a noisy image that
/// does not compress.
fn heavy_doc() -> (DocId, usize) {
    let e = engine();
    let mut x: u32 = 1;
    let img = image::RgbImage::from_fn(700, 700, |_, _| {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        image::Rgb([x as u8, (x >> 8) as u8, (x >> 16) as u8])
    });
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let doc = e
        .open_bytes(PdfBuilder::new().pages(4, A4.0, A4.1).text(72.0, 800.0, 14.0, "Heavy").build(), None)
        .unwrap()
        .id;
    for page in 0..4 {
        e.add_image_bytes(doc, page, png.get_ref().clone(), rect(50.0, 300.0, 545.0, 795.0)).unwrap();
    }
    let bytes = e.to_bytes(doc).unwrap();
    e.close(doc).unwrap();
    let size = bytes.len();
    (e.open_bytes(bytes, None).unwrap().id, size)
}

#[test]
fn undo_steps_share_what_they_did_not_change() {
    let e = engine();
    let (doc, size) = heavy_doc();
    assert!(size > 4_000_000, "only {size} bytes");
    for i in 0..12u32 {
        let page = i % 4;
        match i % 4 {
            0 => drop(
                e.add_annotation(
                    doc,
                    page,
                    AnnotSpec::Note { at: pt(40.0, 40.0), text: format!("n{i}"), color: YELLOW },
                )
                .unwrap(),
            ),
            1 => drop(e.whiteout(doc, page, rect(10.0, 10.0, 30.0, 30.0)).unwrap()),
            2 => drop(e.rotate_pages(doc, vec![page], 90).unwrap()),
            _ => drop(e.insert_blank(doc, 4, None).unwrap()),
        }
    }
    // Twelve full copies would be 12 × size; shared, they cost little more than one.
    let held = e.undo_memory(doc).unwrap();
    assert!(held < size * 3 / 2, "undo holds {held} bytes for a {size}-byte file");

    // Every step still comes back exactly.
    for _ in 0..12 {
        e.undo(doc).unwrap();
    }
    let state = e.doc_state(doc).unwrap();
    assert!(!state.can_undo && !state.dirty);
    let info = e.info(doc).unwrap();
    assert_eq!(info.page_count, 4);
    assert!(info.pages.iter().all(|p| (p.width - A4.0).abs() < 0.5), "rotations undone");
    for _ in 0..12 {
        e.redo(doc).unwrap();
    }
    assert_eq!(e.info(doc).unwrap().page_count, 7);
    assert!(e.undo_memory(doc).unwrap() < size * 3 / 2);
    e.close(doc).unwrap();
}

#[test]
fn replies_and_authors() {
    use feuillet_core::{AnnotEdit, AnnotSpec};
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    let note = |text: &str| AnnotSpec::Note {
        at: Point { x: 100.0, y: 700.0 },
        text: text.into(),
        color: Color { r: 255, g: 212, b: 0 },
    };

    e.set_author(Some("  Ada  ".into())).unwrap();
    let parent = e.add_annotation(doc, 0, note("Is this right?")).unwrap().value;
    e.set_author(Some("Grace".into())).unwrap();
    let other = e.add_annotation(doc, 0, note("Unrelated")).unwrap().value;
    let r1 = e.add_reply(doc, 0, parent, "Yes.".into()).unwrap().value;
    e.set_author(None).unwrap();
    let r2 = e.add_reply(doc, 0, r1, "Thanks".into()).unwrap().value;
    assert!(e.add_reply(doc, 0, parent, "  ".into()).is_err());

    let list = e.annotations(doc, 0).unwrap().annotations;
    let get = |i: u32| list.iter().find(|a| a.index == i).unwrap();
    assert_eq!(get(parent).author.as_deref(), Some("Ada"));
    assert_eq!(get(parent).reply_to, None);
    assert_eq!(get(r1).author.as_deref(), Some("Grace"));
    assert_eq!(get(r1).reply_to, Some(parent));
    assert_eq!(get(r1).contents.as_deref(), Some("Yes."));
    assert_eq!(get(r2).reply_to, Some(r1));
    assert_eq!(get(r2).author, None);

    // A reply can be edited, and the thread survives saving.
    e.update_annotation(doc, 0, r1, AnnotEdit::SetText { text: "Yes, checked.".into() }).unwrap();
    let copy = e.open_bytes(e.to_bytes(doc).unwrap(), None).unwrap().id;
    let saved = e.annotations(copy, 0).unwrap().annotations;
    assert_eq!(saved.iter().filter(|a| a.reply_to.is_some()).count(), 2);
    assert!(
        saved.iter().any(|a| a.contents.as_deref() == Some("Yes, checked.") && a.reply_to == Some(parent))
    );
    e.close(copy).unwrap();

    // Deleting the parent takes its whole thread; undo brings it back.
    e.delete_annotation(doc, 0, parent).unwrap();
    let left = e.annotations(doc, 0).unwrap().annotations;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].contents.as_deref(), Some("Unrelated"));
    let _ = other;
    e.undo(doc).unwrap();
    assert_eq!(e.annotations(doc, 0).unwrap().annotations.len(), 4);
    e.close(doc).unwrap();
}

#[test]
fn flatten_and_print() {
    use feuillet_core::{AnnotSpec, ShapeKind};
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(300.0, 400.0)
        .page(300.0, 400.0)
        .raw_content("0 0 1 rg 20 20 60 60 re f\n")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let red = Color { r: 230, g: 20, b: 20 };
    let area = Rect { left: 100.0, bottom: 200.0, right: 220.0, top: 300.0 };
    e.add_annotation(
        doc,
        0,
        AnnotSpec::Shape { shape: ShapeKind::Square, rect: area, color: red, width: 6.0 },
    )
    .unwrap();
    let reds = |doc, page| {
        count_in(&render_rgb(doc, page, 1.0), area, |p: &[u8]| p[0] > 180 && p[1] < 90 && p[2] < 90)
    };

    // The print copy: chosen pages in order; annotations drawn in or left out.
    for (with, expect_red) in [(true, true), (false, false)] {
        let bytes = e.print_pdf(doc, vec![1, 0], with).unwrap();
        let info = e.open_bytes(bytes, None).unwrap();
        let copy = info.id;
        assert_eq!(info.pages.len(), 2);
        assert!(e.annotations(copy, 1).unwrap().annotations.is_empty(), "flattened");
        assert_eq!(reds(copy, 1) > 300, expect_red, "annotations={with}");
        let blue = count_in(
            &render_rgb(copy, 0, 1.0),
            Rect { left: 20.0, bottom: 20.0, right: 80.0, top: 80.0 },
            |p: &[u8]| p[2] > 180 && p[0] < 60,
        );
        assert!(blue > 2000, "page 2 printed first");
        e.close(copy).unwrap();
    }
    assert_eq!(e.annotations(doc, 0).unwrap().annotations.len(), 1, "the open document is untouched");
    assert!(e.print_pdf(doc, vec![5], true).is_err());

    // Flattening: the drawing stays, the annotation goes; undo brings it back.
    let before = reds(doc, 0);
    assert_eq!(e.flatten(doc, vec![]).unwrap().value, 1);
    assert!(e.annotations(doc, 0).unwrap().annotations.is_empty());
    assert!(reds(doc, 0) >= before * 9 / 10, "{before}");
    e.undo(doc).unwrap();
    assert_eq!(e.annotations(doc, 0).unwrap().annotations.len(), 1);
    e.close(doc).unwrap();
}
