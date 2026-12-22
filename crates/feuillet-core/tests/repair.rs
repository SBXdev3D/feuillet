mod common;

use std::io::Write;

use common::{PdfBuilder, engine, inked, render_rgb};
use feuillet_core::{DocId, Error, Rect};

fn three_pages() -> Vec<u8> {
    PdfBuilder::new()
        .page(300.0, 300.0)
        .text(40.0, 200.0, 24.0, "First page")
        .page(300.0, 300.0)
        .text(40.0, 200.0, 24.0, "Second page")
        .page(300.0, 300.0)
        .text(40.0, 200.0, 24.0, "Third page")
        .build()
}

fn text(doc: DocId, page: u32) -> String {
    engine().page_text(doc, page).unwrap().runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn find(bytes: &[u8], needle: &[u8]) -> usize {
    bytes.windows(needle.len()).rposition(|w| w == needle).unwrap()
}

/// Opens `bytes`, checks the repair report and that every page renders with
/// ink, and returns the document.
fn open_repaired(bytes: Vec<u8>, pages: u32) -> DocId {
    let info = engine().open_bytes(bytes, None).unwrap();
    assert_eq!(info.repaired, Some(pages), "repair report");
    assert_eq!(info.page_count, pages);
    for page in 0..pages {
        let img = render_rgb(info.id, page, 1.0);
        let all = Rect { left: 0.0, bottom: 0.0, right: 300.0, top: 300.0 };
        assert!(common::count_in(&img, all, inked) > 50, "page {page} renders");
    }
    info.id
}

#[test]
fn intact_files_are_not_repaired() {
    let info = engine().open_bytes(three_pages(), None).unwrap();
    assert_eq!(info.repaired, None);
    engine().close(info.id).unwrap();
}

#[test]
fn a_file_without_its_cross_reference_table_and_trailer_opens() {
    let pdf = three_pages();
    let cut = pdf[..find(&pdf, b"\nxref") + 1].to_vec();
    let doc = open_repaired(cut, 3);
    assert_eq!(text(doc, 1), "Second page");
    engine().close(doc).unwrap();
}

#[test]
fn junk_before_the_header_is_skipped() {
    let mut pdf = vec![b'#'; 3000];
    pdf.extend(three_pages());
    let doc = open_repaired(pdf, 3);
    assert_eq!(text(doc, 2), "Third page");
    engine().close(doc).unwrap();
}

#[test]
fn a_trailer_that_lost_its_root_is_rebuilt() {
    let pdf = three_pages();
    let pos = find(&pdf, b"/Root");
    let mut broken = pdf.clone();
    broken[pos..pos + 5].copy_from_slice(b"/Xoot");
    let doc = open_repaired(broken, 3);
    assert_eq!(text(doc, 0), "First page");
    engine().close(doc).unwrap();
}

#[test]
fn a_cut_off_file_keeps_the_pages_that_survive() {
    let pdf = three_pages();
    // Cut inside the last page's content stream: its page object survives,
    // its text does not.
    let cut = pdf[..find(&pdf, b"Third page") - 4].to_vec();
    let info = engine().open_bytes(cut, None).unwrap();
    assert_eq!(info.repaired, Some(3));
    assert_eq!(text(info.id, 0), "First page");
    assert_eq!(text(info.id, 1), "Second page");
    engine().close(info.id).unwrap();
}

#[test]
fn saving_a_repaired_file_writes_a_sound_one() {
    let pdf = three_pages();
    let doc = open_repaired(pdf[..find(&pdf, b"\nxref") + 1].to_vec(), 3);
    let saved = engine().to_bytes(doc).unwrap();
    engine().close(doc).unwrap();
    let again = engine().open_bytes(saved, None).unwrap();
    assert_eq!(again.repaired, None);
    assert_eq!(again.page_count, 3);
    assert_eq!(text(again.id, 2), "Third page");
    engine().close(again.id).unwrap();
}

#[test]
fn an_encrypted_file_is_repaired_and_still_asks_for_its_password() {
    let pdf = PdfBuilder::new()
        .page(300.0, 300.0)
        .text(40.0, 200.0, 24.0, "Secret page")
        .user_password("pw")
        .build();
    let pos = find(&pdf, b"/Root");
    let mut broken = pdf.clone();
    broken[pos..pos + 5].copy_from_slice(b"/Xoot");
    assert!(matches!(engine().open_bytes(broken.clone(), None), Err(Error::PasswordRequired)));
    assert!(matches!(engine().open_bytes(broken.clone(), Some("nope".into())), Err(Error::WrongPassword)));
    // (The fixture's encryption leaves page text unreadable even intact, so
    // only the opening is checked.)
    let info = engine().open_bytes(broken, Some("pw".into())).unwrap();
    assert_eq!(info.repaired, Some(1));
    assert_eq!(info.page_count, 1);
    engine().close(info.id).unwrap();
}

#[test]
fn objects_packed_in_object_streams_are_found() {
    // The catalog, page tree and page live in a compressed object stream;
    // the file has no cross-reference at all.
    let content = b"BT /F1 24 Tf 40 200 Td (Packed page) Tj ET";
    let objects = [
        (1, "<< /Type /Catalog /Pages 2 0 R >>".to_string()),
        (2, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string()),
        (
            3,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
                .to_string(),
        ),
    ];
    let mut header = String::new();
    let mut packed = String::new();
    for (num, body) in &objects {
        header.push_str(&format!("{num} {} ", packed.len()));
        packed.push_str(body);
        packed.push('\n');
    }
    let data = format!("{header}{packed}");
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(data.as_bytes()).unwrap();
    let data = z.finish().unwrap();

    let mut pdf = b"%PDF-1.5\n".to_vec();
    pdf.extend(format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()).as_bytes());
    pdf.extend(content);
    pdf.extend(b"\nendstream\nendobj\n");
    pdf.extend(b"5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n");
    pdf.extend(
        format!(
            "6 0 obj\n<< /Type /ObjStm /N 3 /First {} /Filter /FlateDecode /Length {} >>\nstream\n",
            header.len(),
            data.len()
        )
        .as_bytes(),
    );
    pdf.extend(&data);
    pdf.extend(b"\nendstream\nendobj\n%%EOF\n");

    let doc = open_repaired(pdf, 1);
    assert_eq!(text(doc, 0), "Packed page");
    engine().close(doc).unwrap();
}

#[test]
fn files_that_are_not_pdfs_stay_refused() {
    assert!(matches!(
        engine().open_bytes(b"just some text, no PDF here".to_vec(), None),
        Err(Error::InvalidPdf)
    ));
    assert!(matches!(
        engine().open_bytes(b"%PDF-1.7\nno objects at all\n".to_vec(), None),
        Err(Error::InvalidPdf)
    ));
}
