//! Content editing: text runs, new text, images, whiteout and redaction.

mod common;

use common::{PdfBuilder, count_in, engine, render_rgb};
use feuillet_core::{Color, DocId, Error, ObjectKind, Point, Rect, SearchOptions};

const RED: Color = Color { r: 220, g: 30, b: 30 };

fn text_of(doc: DocId, page: u32) -> String {
    engine().page_text(doc, page).unwrap().runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn hit(doc: DocId, query: &str) -> Rect {
    let res = engine().search(doc, query, SearchOptions::default()).unwrap();
    res.hits.first().unwrap_or_else(|| panic!("{query:?} not found")).rects[0]
}

fn reloaded(doc: DocId) -> DocId {
    engine().open_bytes(engine().to_bytes(doc).unwrap(), None).unwrap().id
}

fn saved_size(doc: DocId) -> usize {
    let size = engine().to_bytes(doc).unwrap().len();
    eprintln!("saved size: {size}");
    size
}

fn reddish(p: &[u8]) -> bool {
    p[0] > 150 && p[1] < 100 && p[2] < 100
}

fn png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(w, h, image::Rgba(px));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([220, 30, 30]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

#[test]
fn text_runs_are_listed_and_edited_in_place() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 700.0, 12.0, "Hello world")
        .scaled_text(72.0, 600.0, 1.0, 20.0, "Scaled run")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let content = e.content_objects(doc, 0).unwrap();
    let runs: Vec<_> = content.objects.iter().filter(|o| o.kind == ObjectKind::Text).collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].text.as_deref(), Some("Hello world"));
    assert_eq!(runs[0].font.as_deref(), Some("Helvetica"));
    assert!((runs[0].size.unwrap() - 12.0).abs() < 0.1, "{:?}", runs[0].size);
    assert!((runs[1].size.unwrap() - 20.0).abs() < 0.1, "size as shown: {:?}", runs[1].size);
    let (hello, scaled) = (runs[0].clone(), runs[1].clone());

    let s = e.edit_text(doc, 0, hello.index, "Hello there".into(), false).unwrap();
    assert_eq!(s.state.changed, Some(vec![0]));
    assert!(text_of(doc, 0).contains("Hello there"));

    // A character the font cannot show is refused, and nothing changes.
    let res = e.edit_text(doc, 0, hello.index, "Hello 日本".into(), false);
    assert!(matches!(&res, Err(Error::MissingGlyphs { chars }) if chars.contains('日')), "{res:?}");
    assert!(text_of(doc, 0).contains("Hello there"));

    // Replacing the font keeps the place, size and colour.
    e.edit_text(doc, 0, scaled.index, "Scaled anew".into(), true).unwrap();
    let after = e.content_objects(doc, 0).unwrap();
    let again = after.objects.iter().find(|o| o.text.as_deref() == Some("Scaled anew")).unwrap();
    assert!((again.size.unwrap() - 20.0).abs() < 0.1, "{:?}", again.size);
    assert!((again.rect.left - scaled.rect.left).abs() < 1.0);
    assert!((again.rect.bottom - scaled.rect.bottom).abs() < 2.0);

    // Survives a reload; undo brings back the old text.
    let copy = reloaded(doc);
    let text = text_of(copy, 0);
    assert!(text.contains("Hello there") && text.contains("Scaled anew"), "{text}");
    e.close(copy).unwrap();
    e.undo(doc).unwrap();
    e.undo(doc).unwrap();
    assert!(text_of(doc, 0).contains("Hello world"));

    // Emptying a run deletes it.
    e.edit_text(doc, 0, hello.index, "  ".into(), false).unwrap();
    assert!(!text_of(doc, 0).contains("Hello"));
    e.close(doc).unwrap();
}

#[test]
fn new_text_is_drawn_upright_and_saved() {
    let e = engine();
    let pdf = PdfBuilder::new().page(595.0, 842.0).rotated_page(595.0, 842.0, 90).build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let rect = e
        .add_text(doc, 0, Point { x: 100.0, y: 500.0 }, "Added text\nline two".into(), 24.0, RED)
        .unwrap()
        .value;
    assert!(rect.left >= 100.0 && rect.top <= 500.0 && rect.right - rect.left > 100.0);
    assert!(text_of(doc, 0).contains("Added text"));
    let img = render_rgb(doc, 0, 1.0);
    assert!(count_in(&img, rect, reddish) > 200, "red text drawn");

    // On a page turned 90°, the lines run up the unrotated page.
    let turned =
        e.add_text(doc, 1, Point { x: 300.0, y: 300.0 }, "Sideways page".into(), 18.0, RED).unwrap().value;
    assert!(turned.top - turned.bottom > turned.right - turned.left, "{turned:?}");

    let copy = reloaded(doc);
    assert!(text_of(copy, 0).contains("line two"));
    assert!(text_of(copy, 1).contains("Sideways page"));
    e.close(copy).unwrap();

    for bad in [("", 12.0), ("x", 0.0), ("x", 9999.0)] {
        assert!(e.add_text(doc, 0, Point { x: 1.0, y: 1.0 }, bad.0.into(), bad.1, RED).is_err());
    }
    e.close(doc).unwrap();
}

#[test]
fn text_in_other_scripts_uses_a_system_font() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    match e.add_text(doc, 0, Point { x: 72.0, y: 700.0 }, "Ελληνικά Привет".into(), 18.0, RED) {
        Ok(_) => {
            let copy = reloaded(doc);
            assert!(text_of(copy, 0).contains("Привет"), "{}", text_of(copy, 0));
            e.close(copy).unwrap();
            // Only the glyphs used are embedded, not the whole font.
            let size = saved_size(doc);
            assert!(size < 60_000, "saved file is {size} bytes");
        }
        // No suitable font installed on this machine.
        Err(Error::InvalidRequest(msg)) => {
            assert!(msg.contains("font"), "{msg}");
            eprintln!("skipped: {msg}");
        }
        Err(other) => panic!("{other}"),
    }
    e.close(doc).unwrap();
}

#[test]
fn cjk_text_embeds_a_small_font() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    let text = "日本語のテキスト 中文 한국어";
    match e.add_text(doc, 0, Point { x: 72.0, y: 700.0 }, text.into(), 18.0, RED) {
        Ok(placed) => {
            // The subset font draws: plenty of red where the text is.
            let copy = reloaded(doc);
            let red = count_in(&render_rgb(copy, 0, 1.0), placed.value, reddish);
            assert!(red > 400, "only {red} red pixels");
            e.close(copy).unwrap();
            let size = saved_size(doc);
            assert!(size < 150_000, "saved file is {size} bytes");
            let copy = reloaded(doc);
            let back = text_of(copy, 0);
            for word in ["日本語", "中文", "한국어"] {
                assert!(back.contains(word), "{back}");
            }
            // A character outside the embedded subset is missing, so the
            // edit asks for another font instead of drawing nothing.
            let run =
                e.content_objects(copy, 0).unwrap().objects.into_iter().find(|o| o.text.is_some()).unwrap();
            let res = e.edit_text(copy, 0, run.index, "日本語の書類".into(), false);
            assert!(
                matches!(&res, Err(Error::MissingGlyphs { chars }) if chars.contains('書') && chars.contains('類')),
                "{res:?}"
            );
            e.edit_text(copy, 0, run.index, "日本語の書類".into(), true).unwrap();
            assert!(text_of(copy, 0).contains("日本語の書類"));
            e.close(copy).unwrap();
        }
        Err(Error::InvalidRequest(msg)) => eprintln!("skipped: {msg}"),
        Err(other) => panic!("{other}"),
    }
    e.close(doc).unwrap();
}

#[test]
fn right_to_left_and_joined_scripts_are_shaped() {
    let e = engine();
    for text in ["שלום עולם", "مرحبا بالعالم", "नमस्ते दुनिया"] {
        let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
        match e.add_text(doc, 0, Point { x: 72.0, y: 700.0 }, text.into(), 24.0, RED) {
            Ok(placed) => {
                let copy = reloaded(doc);
                let red = count_in(&render_rgb(copy, 0, 1.0), placed.value, reddish);
                assert!(red > 150, "{text}: only {red} red pixels");
                // Copied text reads as typed, in logical order: PDFium puts
                // right-to-left runs back and joined forms back to letters.
                let back = text_of(copy, 0);
                if text == "नमस्ते दुनिया" {
                    // Conjuncts have no character of their own and copy as
                    // private-use characters; the plain letters come back.
                    assert!(back.starts_with("नम"), "{back}");
                } else {
                    assert!(back.contains(text), "{back:?}");
                }
                // Right to left: the first word is drawn to the right of the second.
                if text == "שלום עולם" {
                    let objects = e.content_objects(copy, 0).unwrap().objects;
                    assert_eq!(objects.iter().filter(|o| o.text.is_some()).count(), 1);
                    let shown = objects.iter().find_map(|o| o.text.clone()).unwrap();
                    assert!(shown.starts_with('ם') || shown.starts_with("שלום"), "{shown}");
                }
                e.close(copy).unwrap();
            }
            Err(Error::InvalidRequest(msg)) => eprintln!("skipped {text}: {msg}"),
            Err(other) => panic!("{other}"),
        }
        e.close(doc).unwrap();
    }
}

#[test]
fn images_are_placed_moved_and_deleted() {
    let e = engine();
    let pdf = PdfBuilder::new().page(400.0, 400.0).rotated_page(400.0, 400.0, 90).build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let area = Rect { left: 100.0, bottom: 100.0, right: 300.0, top: 300.0 };
    let placed = e.add_image_bytes(doc, 0, png(40, 20, [220, 30, 30, 255]), area).unwrap().value;
    assert_eq!(
        [placed.left, placed.bottom, placed.right, placed.top].map(f32::round),
        [100.0, 150.0, 300.0, 250.0],
        "centred, aspect kept"
    );
    let img = render_rgb(doc, 0, 1.0);
    assert!(count_in(&img, placed.inflate(-5.0), reddish) > 15_000);

    let objects = e.content_objects(doc, 0).unwrap().objects;
    let image = objects.iter().find(|o| o.kind == ObjectKind::Image).unwrap();
    assert_eq!(image.pixels, Some((40, 20)));

    let target = Rect { left: 20.0, bottom: 20.0, right: 120.0, top: 70.0 };
    e.move_object(doc, 0, image.index, target).unwrap();
    let moved = e.content_objects(doc, 0).unwrap().objects[image.index as usize].rect;
    assert!(
        (moved.left - 20.0).abs() < 0.5
            && (moved.right - 120.0).abs() < 0.5
            && (moved.top - 70.0).abs() < 0.5
    );
    e.delete_object(doc, 0, image.index).unwrap();
    assert!(e.content_objects(doc, 0).unwrap().objects.is_empty());

    // JPEG goes in as is; on a turned page the image stays upright.
    let placed = e.add_image_bytes(doc, 1, jpeg(40, 20), area).unwrap().value;
    assert_eq!((placed.right - placed.left).round(), 100.0, "sideways in PDF space: {placed:?}");
    assert_eq!((placed.top - placed.bottom).round(), 200.0);
    let copy = reloaded(doc);
    let objects = e.content_objects(copy, 1).unwrap().objects;
    assert_eq!(objects[0].pixels, Some((40, 20)));
    e.close(copy).unwrap();

    // Transparent PNGs keep their transparency.
    let see_through = e.add_image_bytes(doc, 0, png(10, 10, [220, 30, 30, 0]), area).unwrap().value;
    assert_eq!(count_in(&render_rgb(doc, 0, 1.0), see_through.inflate(-2.0), reddish), 0);

    let undo_steps = e.doc_state(doc).unwrap();
    assert!(matches!(e.add_image_bytes(doc, 0, b"nope".to_vec(), area), Err(Error::InvalidRequest(_))));
    assert_eq!(e.doc_state(doc).unwrap().rev, undo_steps.rev, "a bad image changes nothing");
    e.close(doc).unwrap();
}

#[test]
fn whiteout_covers_without_removing() {
    let e = engine();
    let pdf = PdfBuilder::new().page(400.0, 400.0).text(50.0, 200.0, 24.0, "Covered").build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let r = hit(doc, "Covered").inflate(2.0);
    assert!(count_in(&render_rgb(doc, 0, 1.0), r, common::inked) > 50);
    e.whiteout(doc, 0, r).unwrap();
    assert_eq!(count_in(&render_rgb(doc, 0, 1.0), r, common::inked), 0);
    assert!(text_of(doc, 0).contains("Covered"), "whiteout only paints");
    e.close(doc).unwrap();
}

#[test]
fn redaction_removes_what_is_under_the_box() {
    let e = engine();
    let mut b = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 700.0, 14.0, "Account 12345678 is closed")
        .text(72.0, 650.0, 14.0, "Unrelated line");
    b = b.annot("<< /Type /Annot /Subtype /Square /Rect [300 300 340 340] /C [1 0 0] >>");
    let doc = e.open_bytes(b.build(), None).unwrap().id;
    e.add_image_bytes(
        doc,
        0,
        png(8, 8, [10, 200, 10, 255]),
        Rect { left: 305.0, bottom: 305.0, right: 335.0, top: 335.0 },
    )
    .unwrap();

    // The number, then the image and the annotation.
    let number = hit(doc, "12345678");
    let report = e.redact(doc, 0, number).unwrap().value;
    assert_eq!(report.characters, 8);
    let box2 = Rect { left: 295.0, bottom: 295.0, right: 345.0, top: 345.0 };
    let report2 = e.redact(doc, 0, box2).unwrap().value;
    assert_eq!((report2.objects, report2.annotations), (1, 1), "{report2:?}");

    let text = text_of(doc, 0);
    assert!(!text.contains("1234") && !text.contains("5678"), "{text}");
    // Gone from the file itself, not only from the page.
    let bytes = e.to_bytes(doc).unwrap();
    assert!(
        common::file_contains(&e.to_bytes(doc).unwrap(), "Unrelated"),
        "the search finds text that is there"
    );
    assert!(!common::file_contains(&bytes, "12345678"), "redacted number still in the file");
    assert!(
        text.contains("Account") && text.contains("is closed") && text.contains("Unrelated line"),
        "{text}"
    );
    let img = render_rgb(doc, 0, 1.0);
    let black = |p: &[u8]| p.iter().all(|&c| c < 30);
    assert!(count_in(&img, number.inflate(-1.0), |p| !black(p)) == 0, "the box is solid black");

    // Nothing comes back from the saved file.
    let copy = reloaded(doc);
    let text = text_of(copy, 0);
    assert!(!text.contains("1234") && text.contains("Account"), "{text}");
    assert!(e.search(copy, "12345678", SearchOptions::default()).unwrap().hits.is_empty());
    assert!(e.content_objects(copy, 0).unwrap().objects.iter().all(|o| o.kind == ObjectKind::Text));
    e.close(copy).unwrap();

    // The kept text did not move.
    let account = hit(doc, "Account");
    assert!((account.left - 72.0).abs() < 1.5, "{account:?}");

    // Undo puts it all back.
    e.undo(doc).unwrap();
    e.undo(doc).unwrap();
    assert!(text_of(doc, 0).contains("12345678"));
    assert!(matches!(
        e.redact(doc, 0, Rect { left: 1.0, bottom: 1.0, right: 1.0, top: 1.0 }),
        Err(Error::InvalidRequest(_))
    ));
    e.close(doc).unwrap();
}

/// PDFium's content writer turns colours outside the Device spaces black. A
/// white page background in CalRGB (as many producers write it) must stay
/// white, and a green box green, after every kind of content edit.
#[test]
fn edits_keep_colours_in_other_colour_spaces() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(400.0, 400.0)
        .raw_content("q /CS0 cs 1 1 1 sc 0 0 400 400 re f Q q /CS0 cs 0.1 0.7 0.2 sc 250 250 100 100 re f Q")
        .text(40.0, 200.0, 20.0, "First run")
        .text(40.0, 150.0, 20.0, "Second run")
        .build();
    let white = |p: &[u8]| p.iter().all(|&c| c > 240);
    let green = |p: &[u8]| p[1] > 120 && p[0] < 100 && p[2] < 100;
    let check = |doc: DocId, step: &str| {
        let img = render_rgb(doc, 0, 1.0);
        let corner = Rect { left: 5.0, bottom: 300.0, right: 100.0, top: 395.0 };
        let box_ = Rect { left: 260.0, bottom: 260.0, right: 340.0, top: 340.0 };
        assert_eq!(count_in(&img, corner, |p| !white(p)), 0, "background after {step}");
        assert_eq!(count_in(&img, box_, |p| !green(p)), 0, "green box after {step}");
    };
    let doc = e.open_bytes(pdf, None).unwrap().id;
    check(doc, "opening");
    let runs = || e.content_objects(doc, 0).unwrap().objects;
    let first = runs().into_iter().find(|o| o.text.as_deref() == Some("First run")).unwrap();
    e.edit_text(doc, 0, first.index, "First edit".into(), false).unwrap();
    check(doc, "editing text");
    let second = runs().into_iter().find(|o| o.text.as_deref() == Some("Second run")).unwrap();
    e.move_object(doc, 0, second.index, second.rect.translate(0.0, -40.0)).unwrap();
    check(doc, "moving text");
    e.add_text(doc, 0, Point { x: 40.0, y: 60.0 }, "New".into(), 12.0, RED).unwrap();
    e.whiteout(doc, 0, Rect { left: 150.0, bottom: 20.0, right: 200.0, top: 40.0 }).unwrap();
    check(doc, "adding");
    e.redact(doc, 0, hit(doc, "edit")).unwrap();
    check(doc, "redacting");
    let copy = reloaded(doc);
    check(copy, "saving");
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}

#[test]
fn redaction_keeps_letters_that_only_touch_the_area() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(400.0, 400.0)
        .text(40.0, 300.0, 14.0, "Remove this line")
        .text(40.0, 284.0, 14.0, "fiddly ligatures kept below")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let line = hit(doc, "Remove this line");
    // Reach a little below the line, into the ascenders of the next one.
    let area = Rect { bottom: line.bottom - 3.0, ..line };
    e.redact(doc, 0, area).unwrap();
    let text = text_of(doc, 0);
    assert!(!text.contains("Remove"), "{text}");
    assert!(text.contains("fiddly ligatures kept below"), "{text}");
    e.close(doc).unwrap();
}

/// `pdf` protected with user password `password` (RC4, 128 bits).
fn encrypted(pdf: Vec<u8>, password: &str) -> Vec<u8> {
    use lopdf::encryption::{EncryptionState, EncryptionVersion, Permissions};
    let mut doc = lopdf::Document::load_mem(&pdf).unwrap();
    let id = lopdf::Object::String(b"0123456789abcdef".to_vec(), lopdf::StringFormat::Hexadecimal);
    doc.trailer.set("ID", lopdf::Object::Array(vec![id.clone(), id]));
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: password,
        key_length: 128,
        permissions: Permissions::default(),
    })
    .unwrap();
    doc.encrypt(&state).unwrap();
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

/// A PDF written by hand from object bodies (object n is `objects[n - 1]`).
fn handmade(objects: &[String]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1)
            .as_bytes(),
    );
    out
}

fn stream(dict: &str, data: &str) -> String {
    format!("<< {dict} /Length {} >>\nstream\n{data}\nendstream", data.len())
}

#[test]
fn redacted_text_is_gone_from_the_file_whatever_holds_it() {
    let e = engine();
    let res = "/Resources << /Font << /F1 6 0 R >> /XObject << /Fm1 7 0 R /Fm2 10 0 R >> >>";
    let form = |text: &str| {
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 595 842] /Resources << /Font << /F1 6 0 R >> >>",
            &format!("BT /F1 14 Tf 72 {text} Tj ET"),
        )
    };
    let pdf = handmade(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 8 0 R] /Count 2 >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] {res} /Contents [4 0 R 5 0 R] >>"),
        stream("", "BT /F1 14 Tf 72 700 Td (Split SECRETA here) Tj ET"),
        stream("", "BT /F1 14 Tf 72 650 Td (Other SECRETB line) Tj ET q /Fm1 Do Q q /Fm2 Do Q"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        // Only page 1 draws this form.
        form("600 Td (Form SECRETC text)"),
        format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] {res} /Contents 9 0 R >>"),
        stream("", "q /Fm2 Do Q"),
        // Both pages draw this one.
        form("550 Td (Shared SECRETD text)"),
    ]);
    let doc = e.open_bytes(pdf, None).unwrap().id;
    for word in ["SECRETA", "SECRETB", "SECRETC", "SECRETD"] {
        let area = hit(doc, word);
        if let Err(err) = e.redact(doc, 0, area) {
            panic!("{word}: {err}");
        }
    }
    let text = text_of(doc, 0);
    for kept in ["Split", "here", "Other", "line", "Form", "Shared", "text"] {
        assert!(text.contains(kept), "{kept} missing: {text}");
    }
    let bytes = e.to_bytes(doc).unwrap();
    for word in ["SECRETA", "SECRETB", "SECRETC", "SECRETD"] {
        assert!(!text.contains(word), "{word} still on the page");
    }
    for word in ["SECRETA", "SECRETB", "SECRETC"] {
        assert!(!common::file_contains(&bytes, word), "{word} still in the file");
    }
    // Page 2 is not redacted: the shared form still draws its text there.
    assert!(text_of(doc, 1).contains("Shared SECRETD text"), "{}", text_of(doc, 1));
    let copy = reloaded(doc);
    assert!(!text_of(copy, 0).contains("SECRET") && text_of(copy, 1).contains("SECRETD"));
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}

#[test]
fn redacted_images_and_deleted_pages_leave_no_data_behind() {
    let e = engine();
    let doc = e
        .open_bytes(
            PdfBuilder::new()
                .page(400.0, 400.0)
                .page(400.0, 400.0)
                .text(40.0, 40.0, 12.0, "PAGETWOSECRET")
                .build(),
            None,
        )
        .unwrap()
        .id;
    let area = Rect { left: 100.0, bottom: 100.0, right: 300.0, top: 300.0 };
    e.add_image_bytes(doc, 0, png(30, 30, [10, 200, 10, 255]), area).unwrap();
    let images =
        |b: &[u8]| b.windows(13).filter(|w| *w == b"/Subtype/Imag" || *w == b"/Subtype /Ima").count();
    assert_eq!(images(&e.to_bytes(doc).unwrap()), 1);
    let report = e.redact(doc, 0, Rect { left: 90.0, bottom: 90.0, right: 310.0, top: 310.0 }).unwrap().value;
    assert_eq!(report.objects, 1);
    assert_eq!(images(&e.to_bytes(doc).unwrap()), 0, "the image's data is still in the file");

    e.delete_pages(doc, vec![1]).unwrap();
    assert!(
        !common::file_contains(&e.to_bytes(doc).unwrap(), "PAGETWOSECRET"),
        "the deleted page is still in the file"
    );
    e.close(doc).unwrap();
}

#[test]
fn redaction_removes_form_fields_and_keeps_passwords() {
    let e = engine();
    let mut b = PdfBuilder::new().page(400.0, 400.0).text(40.0, 350.0, 12.0, "Name:");
    let name = b.object(
        "<< /FT /Tx /T (name) /V (FIELDSECRET) /Subtype /Widget /Type /Annot /Rect [100 300 300 320] /F 4 >>",
    );
    let other = b.object(
        "<< /FT /Tx /T (city) /V (Lyon) /Subtype /Widget /Type /Annot /Rect [100 100 300 120] /F 4 >>",
    );
    for t in [&name, &other] {
        b.field(t);
        b.widget(t);
    }
    let doc = e.open_bytes(b.build(), None).unwrap().id;
    let report =
        e.redact(doc, 0, Rect { left: 90.0, bottom: 290.0, right: 310.0, top: 330.0 }).unwrap().value;
    assert_eq!(report.fields, 1, "{report:?}");
    let fields = e.form_fields(doc).unwrap();
    let names: Vec<_> = fields.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["city"]);
    let bytes = e.to_bytes(doc).unwrap();
    assert!(!common::file_contains(&bytes, "FIELDSECRET") && common::file_contains(&bytes, "Lyon"));
    e.close(doc).unwrap();

    // A password-protected file stays protected after redacting and saving.
    let pdf = encrypted(
        PdfBuilder::new().page(400.0, 400.0).text(40.0, 300.0, 14.0, "Locked 987654 away").build(),
        "pw",
    );
    let doc = e.open_bytes(pdf, Some("pw".into())).unwrap().id;
    e.redact(doc, 0, hit(doc, "987654")).unwrap();
    let bytes = e.to_bytes(doc).unwrap();
    assert!(matches!(e.open_bytes(bytes.clone(), None), Err(Error::PasswordRequired)), "no longer protected");
    let again = e.open_bytes(bytes, Some("pw".into())).unwrap().id;
    let text = text_of(again, 0);
    assert!(text.contains("Locked") && text.contains("away") && !text.contains("987654"), "{text}");
    e.close(again).unwrap();
    e.close(doc).unwrap();
}

#[test]
fn finds_and_redacts_sensitive_text_in_one_step() {
    use feuillet_core::{PageAreas, Sought};
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(40.0, 800.0, 12.0, "Write to ada.lovelace@example.org or call +33 1 23 45 67 89.")
        .text(40.0, 780.0, 12.0, "Card 4111 1111 1111 1111, total 12.50 on 2024-05-01.")
        .text(40.0, 760.0, 12.0, "Not a card: 4111 1111 1111 1112. IBAN GB82 WEST 1234 5698 7654 32.")
        .page(595.0, 842.0)
        .text(40.0, 800.0, 12.0, "Project Nightingale is secret; nightingale again.")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let found = e
        .find_for_redaction(
            doc,
            vec![
                Sought::Emails,
                Sought::Phones,
                Sought::CardNumbers,
                Sought::Ibans,
                Sought::Text { query: "nightingale".into(), match_case: false, whole_word: true },
            ],
        )
        .unwrap();
    let got: Vec<(u32, &str, &str)> =
        found.findings.iter().map(|f| (f.page, f.kind, f.text.as_str())).collect();
    assert_eq!(
        got,
        [
            (0, "email", "ada.lovelace@example.org"),
            (0, "phone", "+33 1 23 45 67 89"),
            (0, "card", "4111 1111 1111 1111"),
            (0, "iban", "GB82 WEST 1234 5698 7654 32"),
            (1, "text", "Nightingale"),
            (1, "text", "nightingale"),
        ],
        "{got:?}"
    );

    // All of them at once: one undo step, both pages.
    let areas: Vec<PageAreas> =
        found.findings.iter().map(|f| PageAreas { page: f.page, rects: f.rects.clone() }).collect();
    let report = e.redact_areas(doc, areas).unwrap();
    assert_eq!(report.state.changed, Some(vec![0, 1]));
    let (p0, p1) = (text_of(doc, 0), text_of(doc, 1));
    for gone in ["lovelace", "45 67", "4111 1111 1111 1111", "WEST"] {
        assert!(!p0.contains(gone), "{gone} still there: {p0}");
    }
    assert!(p0.contains("4111 1111 1111 1112") && p0.contains("12.50") && p0.contains("Write to"), "{p0}");
    assert!(!p1.to_lowercase().contains("nightingale") && p1.contains("is secret"), "{p1}");
    let bytes = e.to_bytes(doc).unwrap();
    assert!(!common::file_contains(&bytes, "lovelace") && !common::file_contains(&bytes, "Nightingale"));
    e.undo(doc).unwrap();
    assert!(text_of(doc, 0).contains("lovelace") && text_of(doc, 1).contains("Nightingale"));
    e.close(doc).unwrap();
}

#[test]
fn a_page_turned_into_an_image_keeps_nothing_under_the_box() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .rotated_page(400.0, 300.0, 90)
        .text(40.0, 200.0, 14.0, "Visible line")
        .text(40.0, 100.0, 14.0, "IMAGESECRET here")
        .raw_content("0 0 1 rg 300 20 60 60 re f\n")
        .annot("<< /Type /Annot /Subtype /Square /Rect [30 90 200 120] /C [1 0 0] >>")
        .annot("<< /Type /Annot /Subtype /Text /Rect [350 250 370 270] /Contents (kept note) >>")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let before = e.info(doc).unwrap().pages[0];
    let area = hit(doc, "IMAGESECRET");
    let report = e.redact_as_image(doc, 0, vec![area]).unwrap().value;
    assert_eq!(report.annotations, 1, "{report:?}");
    assert!(report.objects >= 3, "{report:?}");

    // No text left at all, the page keeps its size and turn, the note stays.
    assert_eq!(text_of(doc, 0).trim(), "");
    assert_eq!(e.info(doc).unwrap().pages[0], before);
    assert_eq!(e.annotations(doc, 0).unwrap().annotations.len(), 1);
    let bytes = e.to_bytes(doc).unwrap();
    assert!(!common::file_contains(&bytes, "IMAGESECRET") && !common::file_contains(&bytes, "Visible"));

    // The image shows the page: the blue square and black over the secret.
    let copy = reloaded(doc);
    let img = render_rgb(copy, 0, 1.0);
    let blue = |p: &[u8]| p[2] > 180 && p[0] < 80 && p[1] < 80;
    let black = |p: &[u8]| p[0] < 40 && p[1] < 40 && p[2] < 40;
    // The page is turned 90° clockwise: page point (x, y) shows at pixel (y, x).
    let shown = |r: Rect| Rect {
        left: r.bottom,
        right: r.top,
        top: img.1 as f32 - r.left,
        bottom: img.1 as f32 - r.right,
    };
    assert!(count_in(&img, shown(Rect { left: 300.0, bottom: 20.0, right: 360.0, top: 80.0 }), blue) > 3000);
    let size = (area.right - area.left) * (area.top - area.bottom);
    assert!(count_in(&img, shown(area), black) as f32 > 0.8 * size);
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}

/// A one-page PDF holding every kind of hidden data Sanitize removes.
fn full_of_hidden_data() -> Vec<u8> {
    let objects: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /Metadata 7 0 R /OpenAction 8 0 R /AA << /WC 8 0 R >> \
         /Names << /JavaScript 9 0 R /EmbeddedFiles 11 0 R >> \
         /OCProperties << /OCGs [14 0 R 15 0 R] /D << /OFF [14 0 R] >> >> >>"
            .into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] \
         /Resources << /Font << /F1 6 0 R >> /Properties << /Hid 14 0 R /Vis 15 0 R >> >> \
         /Contents 4 0 R /Annots [16 0 R 17 0 R 18 0 R 19 0 R] /Thumb 20 0 R \
         /PieceInfo << /App << /Private (PIECESECRET) >> >> >>"
            .into(),
        stream(
            "",
            "BT /F1 14 Tf 72 700 Td (Plain text) Tj ET \
             /OC /Hid BDC BT /F1 14 Tf 72 650 Td (HIDDENLAYER) Tj ET EMC \
             /OC /Vis BDC BT /F1 14 Tf 72 600 Td (VISIBLELAYER) Tj ET EMC",
        ),
        "<< /Title (INFOTITLE) /Author (Ada) /Producer (Something) >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        stream("/Type /Metadata /Subtype /XML", "<x:xmpmeta>XMPSECRET</x:xmpmeta>"),
        "<< /S /JavaScript /JS (app.alert('OPENSCRIPT')) >>".into(),
        "<< /Names [(a) 10 0 R] >>".into(),
        "<< /S /JavaScript /JS (DOCSCRIPT) >>".into(),
        "<< /Names [(f.txt) 12 0 R] >>".into(),
        "<< /Type /Filespec /F (f.txt) /EF << /F 13 0 R >> >>".into(),
        stream("/Type /EmbeddedFile", "ATTACHEDSECRET"),
        "<< /Type /OCG /Name (Hidden) >>".into(),
        "<< /Type /OCG /Name (Shown) >>".into(),
        "<< /Type /Annot /Subtype /Link /Rect [72 700 200 720] /A << /S /JavaScript /JS (LINKSCRIPT) >> >>".into(),
        "<< /Type /Annot /Subtype /Link /Rect [72 600 200 620] /A << /S /URI /URI (https://example.org/) >> >>".into(),
        "<< /Type /Annot /Subtype /FileAttachment /Rect [300 700 320 720] \
         /FS << /Type /Filespec /F (g.txt) /EF << /F 21 0 R >> >> >>"
            .into(),
        "<< /Type /Annot /Subtype /Square /Rect [300 600 350 650] /OC 14 0 R /Contents (HIDDENNOTE) >>".into(),
        stream(
            "/Type /XObject /Subtype /Image /Width 11 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 8",
            "THUMBSECRET",
        ),
        stream("/Type /EmbeddedFile", "ANNOTATTACHED"),
    ];
    let pdf = handmade(&objects);
    let at = pdf.windows(11).rposition(|w| w == b"/Root 1 0 R").unwrap() + 11;
    [&pdf[..at], b" /Info 5 0 R", &pdf[at..]].concat()
}

#[test]
fn sanitize_removes_what_readers_do_not_see() {
    use feuillet_core::{Sanitize, SanitizeReport};
    let e = engine();
    let doc = e.open_bytes(full_of_hidden_data(), None).unwrap().id;
    assert_eq!(e.info(doc).unwrap().metadata.title.as_deref(), Some("INFOTITLE"));
    let secrets = [
        "INFOTITLE",
        "XMPSECRET",
        "PIECESECRET",
        "THUMBSECRET",
        "OPENSCRIPT",
        "DOCSCRIPT",
        "LINKSCRIPT",
        "ATTACHEDSECRET",
        "ANNOTATTACHED",
        "HIDDENLAYER",
        "HIDDENNOTE",
    ];
    let before = e.to_bytes(doc).unwrap();
    for s in secrets {
        assert!(common::file_contains(&before, s), "{s} should be there to begin with");
    }

    let found = e.hidden_data(doc).unwrap();
    assert_eq!(found, SanitizeReport { metadata: 6, attachments: 2, scripts: 4, hidden_layers: 1 });

    // Only scripts first: the rest stays.
    let only = Sanitize { metadata: false, attachments: false, scripts: true, hidden_layers: false };
    assert_eq!(e.sanitize(doc, only).unwrap().value.scripts, 4);
    let bytes = e.to_bytes(doc).unwrap();
    assert!(!common::file_contains(&bytes, "OPENSCRIPT") && common::file_contains(&bytes, "INFOTITLE"));

    let report = e.sanitize(doc, Sanitize::ALL).unwrap();
    assert_eq!(report.state.changed, None);
    assert_eq!(report.value, SanitizeReport { metadata: 6, attachments: 2, scripts: 0, hidden_layers: 1 });
    let bytes = e.to_bytes(doc).unwrap();
    for s in secrets {
        assert!(!common::file_contains(&bytes, s), "{s} is still in the file");
    }
    // What readers see stays.
    assert!(common::file_contains(&bytes, "https://example.org/"));
    let text = text_of(doc, 0);
    assert!(text.contains("Plain text") && text.contains("VISIBLELAYER"), "{text}");
    assert_eq!(e.info(doc).unwrap().metadata.title, None);
    assert!(e.hidden_data(doc).unwrap().is_empty());

    // Undo brings it all back.
    e.undo(doc).unwrap();
    e.undo(doc).unwrap();
    assert_eq!(e.hidden_data(doc).unwrap(), found);
    e.close(doc).unwrap();

    // A password stays on.
    let locked = encrypted(full_of_hidden_data(), "pw");
    let doc = e.open_bytes(locked, Some("pw".into())).unwrap().id;
    e.sanitize(doc, Sanitize::ALL).unwrap();
    assert!(e.hidden_data(doc).unwrap().is_empty());
    let bytes = e.to_bytes(doc).unwrap();
    assert!(e.open_bytes(bytes.clone(), None).is_err());
    let again = e.open_bytes(bytes, Some("pw".into())).unwrap().id;
    assert!(text_of(again, 0).contains("VISIBLELAYER"));
    e.close(again).unwrap();
    e.close(doc).unwrap();
}

/// The page's content streams, joined.
fn page_content(pdf: &[u8], page: u32) -> String {
    let d = lopdf::Document::load_mem(pdf).unwrap();
    let id = *d.get_pages().get(&(page + 1)).unwrap();
    String::from_utf8_lossy(&d.get_page_content(id).unwrap()).replace('\n', " ")
}

#[test]
fn content_edits_keep_colours_and_tags() {
    let e = engine();
    let pdf = handmade(&[
        "<< /Type /Catalog /Pages 2 0 R /MarkInfo << /Marked true >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 5 0 R >> \
         /ColorSpace << /CS0 [/Separation /Spot /DeviceCMYK 6 0 R] /CS1 [/Lab << /WhitePoint [0.95 1 1.09] >>] >> >> \
         /Contents [4 0 R 7 0 R] /StructParents 0 >>"
            .into(),
        stream(
            "",
            "/P << /MCID 0 >> BDC BT /F1 14 Tf 72 700 Td (Tagged text) Tj ET EMC \
             /Span << /MCID 1 >> BDC /CS0 cs 0.7 scn BT /F1 14 Tf 72 650 Td (Spot text) Tj ET EMC \
             /CS1 cs 50 20 30 scn 72 500 100 50 re f \
             0.1 0.2 0.3 0.4 k 300 500 100 50 re f \
             0 0 1 rg BT /F1 14 Tf 72 300 Td (Delete me) Tj ET \
             BT /F1 14 Tf 72 250 Td (REDACTME and more) Tj ET",
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [0 0.5 1 0] /N 1 >>".into(),
        stream("", "0.5 g 72 200 50 50 re f /CS0 CS 0.3 SCN 4 w 72 100 m 300 100 l S"),
    ]);
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let find = |text: &str| {
        let objs = e.content_objects(doc, 0).unwrap();
        objs.objects.iter().find(|o| o.text.as_deref() == Some(text)).map(|o| o.index)
    };
    let kept = |what: &str| {
        let c = page_content(&e.to_bytes(doc).unwrap(), 0);
        for op in [
            "/CS0 cs 0.7 scn",
            "/CS1 cs 50 20 30 scn",
            "0.1 0.2 0.3 0.4 k",
            "0.5 g",
            "/CS0 CS 0.3 SCN",
            "/MCID 0",
            "/MCID 1",
        ] {
            assert!(c.contains(op), "after {what}, {op} is gone: {c}");
        }
        c
    };

    e.delete_object(doc, 0, find("Delete me").unwrap()).unwrap();
    let c = kept("deleting");
    assert!(!c.contains("Delete me") && !c.contains("44656C657465206D65"));

    let spot = e
        .content_objects(doc, 0)
        .unwrap()
        .objects
        .into_iter()
        .find(|o| o.text.as_deref() == Some("Spot text"))
        .unwrap();
    let r = spot.rect;
    e.move_object(doc, 0, spot.index, Rect { left: r.left + 20.0, right: r.right + 20.0, ..r }).unwrap();
    kept("moving");

    e.edit_text(doc, 0, find("Spot text").unwrap(), "Spot words".into(), false).unwrap();
    kept("editing text");
    assert!(text_of(doc, 0).contains("Spot words"));

    let area = hit(doc, "REDACTME");
    e.redact(doc, 0, area).unwrap();
    kept("redacting");
    assert!(!text_of(doc, 0).contains("REDACTME"));

    // Undo goes back through the same states.
    for _ in 0..4 {
        e.undo(doc).unwrap();
    }
    let c = kept("undoing");
    assert!(text_of(doc, 0).contains("Delete me") && c.contains("0 0 1 rg"));
    e.close(doc).unwrap();
}

#[test]
fn a_paragraph_is_edited_as_one_block() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 760.0, 20.0, "Heading")
        .text(72.0, 720.0, 12.0, "The quick brown fox jumps over")
        .text(72.0, 706.0, 12.0, "the lazy dog while the farmer")
        .text(72.0, 692.0, 12.0, "watches from a distance and")
        .text(72.0, 678.0, 12.0, "says nothing.")
        .text(340.0, 720.0, 12.0, "Other column text")
        .text(340.0, 706.0, 12.0, "stays where it is")
        .text(72.0, 640.0, 12.0, "Next paragraph after a gap.")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let idx = |t: &str| {
        e.content_objects(doc, 0)
            .unwrap()
            .objects
            .iter()
            .find(|o| o.text.as_deref() == Some(t))
            .unwrap()
            .index
    };
    let p = e.paragraph_at(doc, 0, idx("watches from a distance and")).unwrap();
    assert_eq!(p.lines, 4);
    assert_eq!(
        p.text,
        "The quick brown fox jumps over the lazy dog while the farmer watches from a distance and says nothing."
    );
    let block = p.rect;

    // Longer: more lines, each inside the block, at the same pitch.
    let long = "The quick brown fox jumps over the lazy dog while the farmer watches from a distance, \
                says nothing, and then goes back inside for a cup of tea and a long nap.";
    let grown = e.edit_paragraph(doc, 0, p.indices.clone(), long.into(), false).unwrap().value;
    assert_eq!(grown.before, 4);
    let objs = e.content_objects(doc, 0).unwrap().objects;
    let mut lines: Vec<_> = objs
        .iter()
        .filter(|o| o.size.is_some_and(|s| (s - 12.0).abs() < 0.1) && o.rect.left < 300.0)
        .filter(|o| o.text.as_deref() != Some("Next paragraph after a gap."))
        .collect();
    lines.sort_by(|a, b| b.rect.top.total_cmp(&a.rect.top));
    assert!(lines.len() > 4 && lines.len() == grown.after as usize, "{lines:?}");
    for l in &lines {
        assert!(l.rect.right <= block.right + 1.0 && (l.rect.left - 72.0).abs() < 1.0, "{l:?}");
    }
    for w in lines.windows(2) {
        assert!((w[0].rect.bottom - w[1].rect.bottom - 14.0).abs() < 1.0, "{w:?}");
    }
    let joined: Vec<&str> = lines.iter().map(|l| l.text.as_deref().unwrap().trim()).collect();
    assert_eq!(joined.join(" "), long);
    // Neighbours are left alone.
    let text = text_of(doc, 0);
    for kept in ["Heading", "Other column text", "stays where it is", "Next paragraph after a gap."] {
        assert!(text.contains(kept), "{kept} lost: {text}");
    }

    // Shorter, with a line break kept.
    let p = e.paragraph_at(doc, 0, lines[1].index).unwrap();
    e.edit_paragraph(doc, 0, p.indices, "Short now.\nThe second line is long enough to fill.".into(), false)
        .unwrap();
    let p = e.paragraph_at(doc, 0, idx("Short now.")).unwrap();
    assert_eq!(p.text, "Short now.\nThe second line is long enough to fill.");

    // A character the font lacks: refused, or redrawn in a system font.
    let err = e.edit_paragraph(doc, 0, p.indices.clone(), "書類 here".into(), false).unwrap_err();
    assert_eq!(err.kind(), "missingGlyphs");
    e.edit_paragraph(doc, 0, p.indices, "書類 here and there".into(), true).unwrap();
    assert!(text_of(doc, 0).contains("書類 here and there"));

    for _ in 0..3 {
        e.undo(doc).unwrap();
    }
    assert!(text_of(doc, 0).contains("watches from a distance and"));
    e.close(doc).unwrap();
}

#[test]
fn headers_footers_and_watermarks() {
    use feuillet_core::{Band, PageMarks, Watermark};
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 760.0, 12.0, "Body text")
        .raw_content("0 0 0 rg 247.5 371 100 100 re f\n")
        .rotated_page(400.0, 300.0, 90)
        .text(40.0, 200.0, 12.0, "Turned page")
        .page(595.0, 842.0)
        .raw_content("0.1 0.2 0.3 0.4 k 50 50 30 30 re f\n")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let marks = PageMarks {
        header: Band { right: "Confidential".into(), ..Band::default() },
        footer: Band { center: "Page {page} of {pages}".into(), ..Band::default() },
        watermark: Some(Watermark {
            text: "DRAFT".into(),
            size: 120.0,
            color: Color { r: 255, g: 0, b: 0 },
            opacity: 0.3,
            angle: 45.0,
            behind: true,
        }),
        ..PageMarks::default()
    };
    assert_eq!(e.add_page_marks(doc, marks.clone()).unwrap().value, 3);
    for (page, footer) in [(0, "Page 1 of 3"), (1, "Page 2 of 3"), (2, "Page 3 of 3")] {
        let t = text_of(doc, page);
        assert!(t.contains(footer) && t.contains("Confidential") && t.contains("DRAFT"), "{page}: {t}");
    }

    // Where the footer and header sit, as each page is shown.
    let shown = |page: u32, text: &str| {
        let c = e.content_objects(doc, page).unwrap();
        let o = c.objects.iter().find(|o| o.text.as_deref() == Some(text)).unwrap();
        (c.geometry.rect_to_view(&o.rect), c.geometry)
    };
    for (page, footer) in [(0, "Page 1 of 3"), (1, "Page 2 of 3")] {
        let (r, g) = shown(page, footer);
        assert!((r.x + r.width / 2.0 - g.width / 2.0).abs() < 2.0, "centred: {r:?} on {g:?}");
        assert!((g.height - (r.y + r.height) - 28.0).abs() < 6.0, "near the bottom: {r:?} on {g:?}");
        assert!(r.width > r.height, "reads across: {r:?}");
        let (h, _) = shown(page, "Confidential");
        assert!(h.y < 40.0 && (g.width - (h.x + h.width) - 28.0).abs() < 3.0, "top right: {h:?}");
    }

    // The watermark is behind the black square and shows elsewhere.
    let img = render_rgb(doc, 0, 1.0);
    let black = |p: &[u8]| p[0] < 30 && p[1] < 30 && p[2] < 30;
    let pink = |p: &[u8]| p[0] > 200 && p[1] < 230 && p[1] > 120 && p[2] > 120 && p[2] < 230;
    let square = Rect { left: 257.5, bottom: 381.0, right: 337.5, top: 461.0 };
    assert!(count_in(&img, square, black) >= 80 * 80, "watermark drawn over the square");
    assert!(count_in(&img, Rect { left: 100.0, bottom: 200.0, right: 495.0, top: 640.0 }, pink) > 500);

    // Applying again replaces; removing takes off only what was added.
    let again = PageMarks {
        footer: Band { center: "p. {page}".into(), ..Band::default() },
        first_number: 5,
        watermark: None,
        ..marks
    };
    e.add_page_marks(doc, again).unwrap();
    let t = text_of(doc, 0);
    assert!(
        t.contains("p. 5")
            && !t.contains("Page 1")
            && !t.contains("DRAFT")
            && t.matches("Confidential").count() == 1,
        "{t}"
    );
    assert!(text_of(doc, 2).contains("p. 7"));
    let removed = e.remove_page_marks(doc).unwrap().value;
    assert_eq!(removed, 6);
    assert_eq!(text_of(doc, 0).trim(), "Body text");
    assert!(page_content(&e.to_bytes(doc).unwrap(), 2).contains("0.1 0.2 0.3 0.4 k"));

    for _ in 0..3 {
        e.undo(doc).unwrap();
    }
    assert!(!text_of(doc, 0).contains("Confidential"));
    e.close(doc).unwrap();
}

/// Two pages drawing one large photo-like image at 200 × 150 pt, plus a
/// small JPEG on the first page.
fn photo_pdf() -> Vec<u8> {
    use lopdf::{Document, Object, Stream, dictionary};
    let (w, h) = (2000u32, 1500u32);
    let mut px = Vec::with_capacity((w * h * 3) as usize);
    let mut seed = 7u32;
    for y in 0..h {
        for x in 0..w {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let n = (seed >> 24) as u8 / 8;
            px.extend_from_slice(&[
                ((x * 200 / w) as u8).wrapping_add(n / 2),
                ((y * 200 / h) as u8 / 2).wrapping_add(n),
                120u8.wrapping_add(n),
            ]);
        }
    }
    let mut small = Vec::new();
    image::RgbImage::from_fn(64, 48, |x, y| image::Rgb([x as u8 * 4, y as u8 * 5, 90]))
        .write_to(&mut std::io::Cursor::new(&mut small), image::ImageFormat::Jpeg)
        .unwrap();
    let mut doc = Document::with_version("1.7");
    let mut photo = Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64,
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 },
        px,
    );
    photo.compress().unwrap();
    let photo = doc.add_object(photo);
    let jpeg = doc.add_object(Stream::new(
        dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 64, "Height" => 48,
        "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8, "Filter" => "DCTDecode" },
        small,
    ));
    let pages_id = doc.new_object_id();
    let mut kids = Vec::new();
    for content in [
        "q 200 0 0 150 50 600 cm /Im1 Do Q q 64 0 0 48 300 600 cm /Im2 Do Q",
        "q 100 0 0 75 50 600 cm /Im1 Do Q",
    ] {
        let c = doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Contents" => c,
            "Resources" => dictionary! { "XObject" => dictionary! { "Im1" => photo, "Im2" => jpeg } },
        });
        kids.push(Object::Reference(page));
    }
    doc.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => 2 }),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog);
    let mut out = Vec::new();
    doc.save_to(&mut out).unwrap();
    out
}

#[test]
fn compress_shrinks_large_images_once() {
    use feuillet_core::Compress;
    let e = engine();
    let doc = e.open_bytes(photo_pdf(), None).unwrap().id;
    let before_img = render_rgb(doc, 0, 1.0);
    let r = e.compress(doc, Compress { max_dpi: 150, quality: 75 }).unwrap().value;
    assert_eq!(r.images, 1, "{r:?}");
    assert!(r.after * 3 < r.before, "{r:?}");

    let bytes = e.to_bytes(doc).unwrap();
    let l = lopdf::Document::load_mem(&bytes).unwrap();
    let mut images: Vec<(i64, i64)> = l
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .filter(|s| s.dict.get(b"Subtype").and_then(|n| n.as_name()).ok() == Some(b"Image"))
        .map(|s| {
            (
                s.dict.get(b"Width").unwrap().as_i64().unwrap(),
                s.dict.get(b"Height").unwrap().as_i64().unwrap(),
            )
        })
        .collect();
    images.sort();
    // Still one shared photo, now 200 pt at 150 dpi; the small JPEG as it was.
    assert_eq!(images, [(64, 48), (417, 313)]);

    // It looks the same.
    let after_img = render_rgb(doc, 0, 1.0);
    let diff: u64 =
        before_img.2.iter().zip(&after_img.2).map(|(a, b)| (*a as i64 - *b as i64).unsigned_abs()).sum();
    assert!(
        (diff as f64 / before_img.2.len() as f64) < 3.0,
        "mean difference {}",
        diff as f64 / before_img.2.len() as f64
    );

    e.undo(doc).unwrap();
    assert!(e.to_bytes(doc).unwrap().len() as u64 > r.after * 3);
    e.close(doc).unwrap();
}

#[test]
fn split_writes_each_range_to_its_own_file() {
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 700.0, 12.0, "One")
        .page(595.0, 842.0)
        .text(72.0, 700.0, 12.0, "Two")
        .page(595.0, 842.0)
        .text(72.0, 700.0, 12.0, "Three")
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let dir = std::env::temp_dir().join(format!("feuillet-split-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (a, b) = (dir.join("a.pdf"), dir.join("b.pdf"));
    assert_eq!(e.split(doc, vec![(vec![0], a.clone()), (vec![2, 1], b.clone())]).unwrap(), 2);
    let first = e.open(&a, None).unwrap();
    let second = e.open(&b, None).unwrap();
    assert_eq!((first.page_count, second.page_count), (1, 2));
    assert!(text_of(second.id, 0).contains("Three") && text_of(second.id, 1).contains("Two"));
    // Existing files are never overwritten.
    let err = e.split(doc, vec![(vec![1], dir.join("c.pdf")), (vec![0], a.clone())]).unwrap_err();
    assert!(err.to_string().contains("exists"), "{err}");
    assert!(!dir.join("c.pdf").exists());
    for d in [first.id, second.id, doc] {
        e.close(d).unwrap();
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn stamps_in_other_scripts_use_a_font_that_has_them() {
    use feuillet_core::AnnotSpec;
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    let green = Color { r: 0, g: 150, b: 60 };
    let spec = AnnotSpec::Stamp {
        label: "承認済み".into(),
        at: Point { x: 60.0, y: 780.0 },
        size: 24.0,
        color: green,
        rotation: None,
    };
    let i = match e.add_annotation(doc, 0, spec) {
        Ok(r) => r.value,
        Err(Error::InvalidRequest(m)) => return eprintln!("skipped: {m}"),
        Err(err) => panic!("{err}"),
    };
    let a = e.annotations(doc, 0).unwrap().annotations.into_iter().find(|a| a.index == i).unwrap();
    let img = render_rgb(doc, 0, 1.0);
    let greenish = |p: &[u8]| p[1] > 100 && p[0] < 80 && p[2] < 120;
    // The border alone is about 2 × (width + height) pixels; the four
    // characters add well over that.
    let border = 2.0 * ((a.rect.right - a.rect.left) + (a.rect.top - a.rect.bottom)) * 1.5;
    let ink = count_in(&img, a.rect, greenish);
    assert!(ink as f32 > border + 150.0, "ink {ink}, border about {border}");
    e.close(doc).unwrap();
}

#[test]
fn stamps_and_signatures() {
    use feuillet_core::{AnnotEdit, AnnotSpec};
    let e = engine();
    let pdf = PdfBuilder::new()
        .page(595.0, 842.0)
        .raw_content("0 0 1 rg 300 300 200 100 re f\n")
        .rotated_page(400.0, 300.0, 90)
        .build();
    let doc = e.open_bytes(pdf, None).unwrap().id;
    let green = Color { r: 0, g: 150, b: 60 };
    let spec =
        |at| AnnotSpec::Stamp { label: "Approved".into(), at, size: 24.0, color: green, rotation: None };

    let i = e.add_annotation(doc, 0, spec(Point { x: 60.0, y: 780.0 })).unwrap().value;
    let a = e.annotations(doc, 0).unwrap().annotations.into_iter().find(|a| a.index == i).unwrap();
    assert_eq!(a.kind, "stamp");
    assert!(a.rect.right - a.rect.left > 3.0 * (a.rect.top - a.rect.bottom), "{:?}", a.rect);
    let img = render_rgb(doc, 0, 1.0);
    let greenish = |p: &[u8]| p[1] > 100 && p[0] < 80 && p[2] < 120;
    assert!(count_in(&img, a.rect, greenish) > 200, "stamp drawn");
    let moved = e.update_annotation(doc, 0, i, AnnotEdit::Move { dx: 0.0, dy: -100.0 }).unwrap().value;
    let m = e.annotations(doc, 0).unwrap().annotations.into_iter().find(|x| x.index == moved).unwrap();
    assert!((m.rect.top - (a.rect.top - 100.0)).abs() < 0.5);

    // On a page turned 90°, it reads across the screen.
    e.add_annotation(doc, 1, spec(Point { x: 100.0, y: 100.0 })).unwrap();
    let c = e.annotations(doc, 1).unwrap();
    let r = c.geometry.rect_to_view(&c.annotations[0].rect);
    assert!(r.width > 3.0 * r.height, "{r:?}");

    // A signature: a black stroke on a transparent background, over blue.
    let sig = image::RgbaImage::from_fn(200, 80, |x, y| {
        if (y as i32 - (x as i32 * 80 / 200)).abs() < 4 {
            image::Rgba([0, 0, 0, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        }
    });
    let mut png = Vec::new();
    sig.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let area = Rect { left: 300.0, bottom: 300.0, right: 500.0, top: 380.0 };
    let s = e.add_signature(doc, 0, area, png).unwrap().value;
    let listed = e.annotations(doc, 0).unwrap().annotations.into_iter().find(|a| a.index == s).unwrap();
    assert_eq!(listed.kind, "signature");
    let img = render_rgb(doc, 0, 1.0);
    let black = |p: &[u8]| p[0] < 60 && p[1] < 60 && p[2] < 60;
    let blue = |p: &[u8]| p[2] > 180 && p[0] < 60;
    assert!(count_in(&img, area, black) > 500, "stroke drawn");
    assert!(count_in(&img, area, blue) > 8000, "background shows through");

    let s = e.update_annotation(doc, 0, s, AnnotEdit::Move { dx: -250.0, dy: 200.0 }).unwrap().value;
    let img = render_rgb(doc, 0, 1.0);
    let there = area.translate(-250.0, 200.0);
    assert!(count_in(&img, there, black) > 500 && count_in(&img, area, black) < 50, "moved");
    let listed = e.annotations(doc, 0).unwrap().annotations.into_iter().find(|a| a.index == s).unwrap();
    assert!((listed.rect.left - there.left).abs() < 1.0);

    // It survives saving.
    let copy = reloaded(doc);
    assert!(count_in(&render_rgb(copy, 0, 1.0), there, black) > 500);
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}

/// The OCR models, from `FEUILLET_OCR_MODELS`; the OCR test is skipped
/// without them.
fn ocr_models() -> Option<feuillet_core::OcrModels> {
    let dir = std::path::PathBuf::from(std::env::var_os("FEUILLET_OCR_MODELS")?);
    Some(
        feuillet_core::OcrModels::load(&dir.join("text-detection.onnx"), &dir.join("text-recognition.onnx"))
            .unwrap(),
    )
}

#[test]
fn ocr_makes_a_scan_searchable() {
    let Some(models) = ocr_models() else {
        eprintln!("skipped: set FEUILLET_OCR_MODELS to the folder with the OCR models");
        return;
    };
    let e = engine();
    // A "scan": text drawn, rendered to an image, and that image placed on a
    // blank page.
    let source = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 700.0, 28.0, "Invoice number 48213")
        .text(72.0, 600.0, 20.0, "Quarterly report for Feuillet")
        .build();
    let src = e.open_bytes(source, None).unwrap().id;
    let (w, h, rgb) = render_rgb(src, 0, 2.0);
    e.close(src).unwrap();
    let mut png = Vec::new();
    image::RgbImage::from_raw(w, h, rgb)
        .unwrap()
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    let full = Rect { left: 0.0, bottom: 0.0, right: 595.0, top: 842.0 };
    e.add_image_bytes(doc, 0, png, full).unwrap();
    assert!(!e.page_has_text(doc, 0).unwrap());
    let before = render_rgb(doc, 0, 1.0);

    let t = std::time::Instant::now();
    let image = e.ocr_image(doc, 0).unwrap();
    let words = models.recognize(&image).unwrap();
    eprintln!(
        "{} words in {:?}: {:?}",
        words.len(),
        t.elapsed(),
        words.iter().map(|w| &w.text).collect::<Vec<_>>()
    );
    assert!(words.iter().any(|w| w.text.contains("Invoice")), "recognized");

    let written = e.add_text_layer(doc, vec![(0, words)]).unwrap().value;
    assert!(written >= 6, "{written}");
    assert!(e.page_has_text(doc, 0).unwrap());

    // Found where it is drawn, and nothing new is visible.
    for (word, x, y, size) in [("Invoice", 72.0, 700.0, 28.0), ("Quarterly", 72.0, 600.0, 20.0)] {
        let found = e.search(doc, word, Default::default()).unwrap();
        let r = found.hits.first().unwrap_or_else(|| panic!("{word} not found")).rects[0];
        eprintln!("{word}: {r:?}");
        assert!((r.left - x).abs() < 6.0, "{word} left {r:?}");
        assert!(r.bottom < y + size * 0.3 && r.top > y + size * 0.5, "{word} height {r:?}");
    }
    let after = render_rgb(doc, 0, 1.0);
    let ink = |img: &(u32, u32, Vec<u8>)| count_in(img, full, common::inked);
    assert_eq!(ink(&before), ink(&after), "the text layer is invisible");

    // It survives saving, and undo removes it.
    let copy = e.open_bytes(e.to_bytes(doc).unwrap(), None).unwrap().id;
    assert_eq!(e.search(copy, "48213", Default::default()).unwrap().hits.len(), 1);
    e.close(copy).unwrap();
    e.undo(doc).unwrap();
    assert!(!e.page_has_text(doc, 0).unwrap());
    e.close(doc).unwrap();
}

#[test]
fn ocr_on_a_rotated_page() {
    let Some(models) = ocr_models() else {
        eprintln!("skipped: set FEUILLET_OCR_MODELS to the folder with the OCR models");
        return;
    };
    let e = engine();
    let source = PdfBuilder::new().page(595.0, 842.0).text(72.0, 700.0, 28.0, "Invoice number 48213").build();
    let src = e.open_bytes(source, None).unwrap().id;
    let (w, h, rgb) = render_rgb(src, 0, 2.0);
    e.close(src).unwrap();
    // Images are placed upright as the page is shown, so on this page turned
    // a quarter right the image is stored turned a quarter left.
    let upright = image::RgbImage::from_raw(w, h, rgb).unwrap();
    let mut png = Vec::new();
    upright.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let doc = e.open_bytes(PdfBuilder::new().rotated_page(842.0, 595.0, 90).build(), None).unwrap().id;
    e.add_image_bytes(doc, 0, png, Rect { left: 0.0, bottom: 0.0, right: 842.0, top: 595.0 }).unwrap();

    let words = models.recognize(&e.ocr_image(doc, 0).unwrap()).unwrap();
    assert!(words.iter().any(|w| w.text == "Invoice"), "{words:?}");
    e.add_text_layer(doc, vec![(0, words)]).unwrap();
    let hit = e.search(doc, "Invoice number", Default::default()).unwrap();
    let geometry = e.annotations(doc, 0).unwrap().geometry;
    let r = geometry.rect_to_view(&hit.hits.first().expect("found as a phrase").rects[0]);
    eprintln!("as shown: {r:?}");
    // As shown: 72 pt from the left, the line 142 pt from the top, and wide.
    assert!((r.x - 72.0).abs() < 8.0 && (r.y + r.height - (842.0 - 700.0)).abs() < 12.0, "{r:?}");
    assert!(r.width > 3.0 * r.height, "runs across the screen: {r:?}");
    e.close(doc).unwrap();
}

#[test]
fn a_text_layer_in_other_scripts_is_searchable() {
    // Words recognized in Cyrillic and Chinese (by the system's engine) are
    // written in an installed font that has them, not in Helvetica.
    use feuillet_core::{OcrWord, ViewRect};
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
    let word = |text: &str, x: f32, y: f32, width: f32| OcrWord {
        text: text.into(),
        rect: ViewRect { x, y, width, height: 20.0 },
    };
    let words = vec![
        word("Счёт", 72.0, 100.0, 60.0),
        word("48213", 140.0, 100.0, 60.0),
        word("中", 72.0, 140.0, 20.0),
        word("文", 92.0, 140.0, 20.0),
    ];
    let before = render_rgb(doc, 0, 1.0);
    assert_eq!(e.add_text_layer(doc, vec![(0, words)]).unwrap().value, 4);
    for needle in ["Счёт", "48213", "中文"] {
        let found = e.search(doc, needle, Default::default()).unwrap();
        assert_eq!(found.hits.len(), 1, "{needle}");
    }
    let full = Rect { left: 0.0, bottom: 0.0, right: 595.0, top: 842.0 };
    let ink = |img: &(u32, u32, Vec<u8>)| count_in(img, full, common::inked);
    assert_eq!(ink(&before), ink(&render_rgb(doc, 0, 1.0)), "the text layer is invisible");
    // It survives saving.
    let copy = e.open_bytes(e.to_bytes(doc).unwrap(), None).unwrap().id;
    assert_eq!(e.search(copy, "Счёт", Default::default()).unwrap().hits.len(), 1);
    e.close(copy).unwrap();
    e.close(doc).unwrap();
}
