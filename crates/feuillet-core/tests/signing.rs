mod common;

use std::sync::OnceLock;

use common::{PdfBuilder, TempDir, count_in, engine, inked, render_rgb};
use feuillet_core::{
    AnnotSpec, Color, DigitalId, FieldKind, Point, Rect, SignLabels, SignOptions, SignatureStatus, ViewRect,
    verify_pdf,
};

/// One digital ID for every test: making an RSA key takes a moment.
fn id_file() -> &'static [u8] {
    static ID: OnceLock<Vec<u8>> = OnceLock::new();
    ID.get_or_init(|| {
        DigitalId::create("Ada Lovelace, Analytical", Some("ada@example.com"), "secret").unwrap()
    })
}

fn id() -> DigitalId {
    DigitalId::from_pkcs12(id_file(), "secret").unwrap()
}

fn invisible(page: u32) -> SignOptions {
    SignOptions {
        page,
        rect: None,
        reason: Some("Approved".into()),
        location: Some("Paris".into()),
        contact: None,
        labels: None,
    }
}

fn two_pages() -> Vec<u8> {
    PdfBuilder::new().pages(2, 595.0, 842.0).text(72.0, 700.0, 20.0, "Contract").build()
}

#[test]
fn a_created_id_opens_with_its_password() {
    let s = id().summary();
    assert_eq!(s.name, "Ada Lovelace, Analytical");
    assert_eq!(s.issuer, s.name);
    assert_eq!(s.email.as_deref(), Some("ada@example.com"));
    assert!(s.self_signed);
    assert!(s.valid_until.as_str() > "2030", "{}", s.valid_until);
    let err = DigitalId::from_pkcs12(id_file(), "wrong").err().unwrap().to_string();
    assert!(err.contains("password"), "{err}");
    assert!(DigitalId::from_pkcs12(b"not a p12", "x").is_err());
    assert!(DigitalId::create(" ", None, "x").is_err());
}

#[test]
fn signing_adds_a_valid_signature() {
    let e = engine();
    let doc = e.open_bytes(two_pages(), None).unwrap().id;
    let signed = e.sign(doc, &id(), invisible(1)).unwrap();
    e.close(doc).unwrap();

    let found = verify_pdf(&signed);
    assert_eq!(found.len(), 1, "{found:?}");
    let s = &found[0];
    assert_eq!(s.status, SignatureStatus::Valid, "{s:?}");
    assert_eq!(s.signer.as_deref(), Some("Ada Lovelace, Analytical"));
    assert_eq!((s.reason.as_deref(), s.location.as_deref()), (Some("Approved"), Some("Paris")));
    assert_eq!(s.field, "Signature1");
    assert_eq!(s.page, Some(1));
    assert_eq!(s.format, "ETSI.CAdES.detached");
    assert!(s.self_signed && !s.changed_after && !s.certificate_expired);
    assert!(s.time.is_some());

    // Readers see the field, and the pages are untouched.
    let copy = e.open_bytes(signed.clone(), None).unwrap();
    assert_eq!(copy.pages.len(), 2);
    let fields = e.form_fields(copy.id).unwrap().fields;
    assert!(fields.iter().any(|f| f.kind == FieldKind::Signature && f.name == "Signature1"), "{fields:?}");
    assert_eq!(e.signatures(copy.id).unwrap(), found);
    e.close(copy.id).unwrap();

    // Any change inside the signed bytes breaks it.
    let at = signed.windows(3).position(|w| w == b"842").unwrap();
    let mut tampered = signed.clone();
    tampered[at + 2] = b'3';
    let bad = &verify_pdf(&tampered)[0];
    assert_eq!(bad.status, SignatureStatus::Invalid, "{bad:?}");
    assert!(bad.problem.as_deref().unwrap().contains("changed"), "{bad:?}");

    if let Some(dir) = std::env::var_os("FEUILLET_SIGNED_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("signed.pdf"), &signed).unwrap();
    }
}

#[test]
fn a_visible_signature_is_worded_in_the_interface_language() {
    let e = engine();
    let rect = ViewRect { x: 100.0, y: 100.0, width: 240.0, height: 60.0 };
    let sign = |labels: SignLabels| {
        let doc = e.open_bytes(PdfBuilder::new().page(595.0, 842.0).build(), None).unwrap().id;
        let options = SignOptions {
            page: 0,
            rect: Some(rect),
            reason: Some("Accord".into()),
            labels: Some(labels),
            ..Default::default()
        };
        let signed = e.sign(doc, &id(), options).unwrap();
        e.close(doc).unwrap();
        assert_eq!(verify_pdf(&signed)[0].status, SignatureStatus::Valid);
        signed
    };
    let has = |pdf: &[u8], needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    let french = sign(SignLabels {
        signed_by: "Signé numériquement par {name}".into(),
        date: "Date : {date}".into(),
        reason: "Motif : {reason}".into(),
    });
    // Literal strings hold the WinAnsi bytes, raw or as octal escapes.
    assert!(
        has(&french, b"(Sign\xe9 num\xe9riquement par ") || has(&french, br"(Sign\351 num\351riquement par "),
        "French wording"
    );
    assert!(has(&french, b"(Motif : Accord)"));
    // Words the WinAnsi font can't show fall back to English.
    let japanese = sign(SignLabels {
        signed_by: "デジタル署名者: {name}".into(),
        date: "日付: {date}".into(),
        reason: "Reason: {reason}".into(),
    });
    assert!(has(&japanese, b"(Digitally signed by "), "English wording");
    assert!(has(&japanese, b"(Reason: Accord)"));
}

#[test]
fn a_visible_signature_shows_upright_on_a_turned_page() {
    let e = engine();
    let doc = e.open_bytes(PdfBuilder::new().rotated_page(595.0, 842.0, 90).build(), None).unwrap().id;
    // As shown, the page is 842 wide and 595 high.
    let rect = ViewRect { x: 600.0, y: 480.0, width: 200.0, height: 60.0 };
    let signed = e.sign(doc, &id(), SignOptions { page: 0, rect: Some(rect), ..Default::default() }).unwrap();
    e.close(doc).unwrap();
    assert_eq!(verify_pdf(&signed)[0].status, SignatureStatus::Valid);
    if let Some(dir) = std::env::var_os("FEUILLET_SIGNED_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("visible.pdf"), &signed).unwrap();
    }

    let copy = e.open_bytes(signed, None).unwrap().id;
    let (w, h, img) = render_rgb(copy, 0, 1.0);
    assert_eq!((w, h), (842, 595));
    let img = (w, h, img);
    // In the image as shown, measured from its bottom.
    let ink_in = |x: f32, y: f32, width: f32, height: f32| {
        let rect = Rect { left: x, right: x + width, top: 595.0 - y, bottom: 595.0 - y - height };
        count_in(&img, rect, inked)
    };
    let inside = ink_in(rect.x, rect.y, rect.width, rect.height);
    let elsewhere = ink_in(0.0, 0.0, 500.0, 400.0);
    assert!(inside > 300 && elsewhere == 0, "inside {inside}, elsewhere {elsewhere}");
    // Upright text: the lines run across the box, so its top half and its
    // bottom half both hold ink, more than a thin vertical strip does.
    let top = ink_in(rect.x + 4.0, rect.y + 4.0, rect.width - 8.0, 26.0);
    let bottom = ink_in(rect.x + 4.0, rect.y + 30.0, rect.width - 8.0, 26.0);
    let strip = ink_in(rect.x + 4.0, rect.y + 4.0, 20.0, rect.height - 8.0);
    assert!(top > 100 && bottom > 50 && top > 2 * strip, "top {top} bottom {bottom} strip {strip}");
    e.close(copy).unwrap();
}

#[test]
fn saving_a_signed_file_keeps_its_signature() {
    let e = engine();
    let tmp = TempDir::new("signed-save");
    let path = tmp.0.join("signed.pdf");
    let doc = e.open_bytes(two_pages(), None).unwrap().id;
    std::fs::write(&path, e.sign(doc, &id(), invisible(0)).unwrap()).unwrap();
    e.close(doc).unwrap();
    let before = std::fs::read(&path).unwrap();

    let doc = e.open(&path, None).unwrap().id;
    let note = AnnotSpec::Note {
        at: Point { x: 300.0, y: 400.0 },
        text: "Seen".into(),
        color: Color { r: 255, g: 200, b: 0 },
    };
    e.add_annotation(doc, 1, note).unwrap();
    e.save(doc).unwrap();
    let after = std::fs::read(&path).unwrap();
    assert!(after.starts_with(&before), "the signed bytes are kept");
    assert!(
        after.len() - before.len() < 8 * 1024,
        "only the changes are appended: {}",
        after.len() - before.len()
    );

    let s = &verify_pdf(&after)[0];
    assert_eq!(s.status, SignatureStatus::Valid, "{s:?}");
    assert!(s.changed_after);
    // A second save appends again; the note is there on reopening.
    e.add_annotation(
        doc,
        0,
        AnnotSpec::Note {
            at: Point { x: 100.0, y: 100.0 },
            text: "Again".into(),
            color: Color { r: 0, g: 0, b: 255 },
        },
    )
    .unwrap();
    e.save(doc).unwrap();
    e.close(doc).unwrap();
    let last = std::fs::read(&path).unwrap();
    assert!(last.starts_with(&after));
    assert_eq!(verify_pdf(&last)[0].status, SignatureStatus::Valid);
    let doc = e.open(&path, None).unwrap().id;
    assert_eq!(e.annotations(doc, 1).unwrap().annotations.len(), 1);
    assert_eq!(
        e.annotations(doc, 0)
            .unwrap()
            .annotations
            .iter()
            .filter(|a| a.contents.as_deref() == Some("Again"))
            .count(),
        1
    );

    // Signing again keeps the first signature valid.
    let twice = e.sign(doc, &id(), invisible(1)).unwrap();
    e.close(doc).unwrap();
    if let Some(dir) = std::env::var_os("FEUILLET_SIGNED_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("twice.pdf"), &twice).unwrap();
    }
    let found = verify_pdf(&twice);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|s| s.status == SignatureStatus::Valid), "{found:?}");
    assert_eq!(found.iter().filter(|s| s.changed_after).count(), 1);
    assert_eq!(found[1].field, "Signature2");
}

#[test]
fn signing_a_file_with_a_cross_reference_stream() {
    // Rewritten by lopdf with a cross-reference stream and object streams.
    let mut low = lopdf::Document::load_mem(&two_pages()).unwrap();
    low.reference_table.cross_reference_type = lopdf::xref::XrefType::CrossReferenceStream;
    let mut base = Vec::new();
    low.save_modern(&mut base).unwrap();
    assert!(!base.windows(7).any(|w| w == b"trailer"), "uses an xref stream");

    let e = engine();
    let doc = e.open_bytes(base, None).unwrap().id;
    let signed = e.sign(doc, &id(), invisible(0)).unwrap();
    e.close(doc).unwrap();
    assert_eq!(verify_pdf(&signed)[0].status, SignatureStatus::Valid);
    let copy = e.open_bytes(signed.clone(), None).unwrap();
    assert_eq!(copy.pages.len(), 2);
    e.close(copy.id).unwrap();
    assert_eq!(lopdf::Document::load_mem(&signed).unwrap().get_pages().len(), 2);
}

#[test]
fn ids_made_elsewhere_sign_too() {
    let e = engine();
    for (file, password, name) in [
        (&include_bytes!("fixtures/ec-p256.p12")[..], "hopper", "Grace Hopper"),
        (&include_bytes!("fixtures/rsa-legacy.p12")[..], "turing", "Alan Turing"),
    ] {
        let id = DigitalId::from_pkcs12(file, password).unwrap();
        assert_eq!(id.summary().name, name);
        let doc = e.open_bytes(two_pages(), None).unwrap().id;
        let signed = e.sign(doc, &id, invisible(0)).unwrap();
        e.close(doc).unwrap();
        let s = &verify_pdf(&signed)[0];
        assert_eq!(s.status, SignatureStatus::Valid, "{name}: {s:?}");
        assert_eq!(s.signer.as_deref(), Some(name));
        if let Some(dir) = std::env::var_os("FEUILLET_SIGNED_OUT") {
            let stem = name.split(' ').next().unwrap().to_lowercase();
            std::fs::write(std::path::Path::new(&dir).join(format!("{stem}.pdf")), &signed).unwrap();
        }
    }
    if let Some(dir) = std::env::var_os("FEUILLET_SIGNED_OUT") {
        std::fs::write(std::path::Path::new(&dir).join("created.p12"), id_file()).unwrap();
    }
}
