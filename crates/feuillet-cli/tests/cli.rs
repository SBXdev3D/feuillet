#[path = "../../feuillet-core/tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::process::Command;

use common::{PdfBuilder, TempDir, engine};

/// Runs the tool; returns success, standard output and standard error.
fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_feuillet-cli"))
        .args(args)
        .env("FEUILLET_PDFIUM", common::pdfium_path())
        .output()
        .expect("runs");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

fn ok(args: &[&str]) -> String {
    let (ok, out, err) = cli(args);
    assert!(ok, "{args:?} failed: {err}");
    out
}

fn write(dir: &TempDir, name: &str, pdf: Vec<u8>) -> String {
    let p = dir.0.join(name);
    std::fs::write(&p, pdf).unwrap();
    p.display().to_string()
}

/// Opens `path` and returns its page count and the text of each page.
fn read(path: impl AsRef<Path>) -> (u32, Vec<String>) {
    let e = engine();
    let info = e.open(path.as_ref(), None).unwrap();
    let texts = (0..info.page_count)
        .map(|p| {
            e.page_text(info.id, p).unwrap().runs.iter().map(|r| r.text.clone()).collect::<Vec<_>>().join(" ")
        })
        .collect();
    e.close(info.id).unwrap();
    (info.page_count, texts)
}

fn numbered(n: usize, label: &str) -> Vec<u8> {
    let mut b = PdfBuilder::new();
    for i in 1..=n {
        b = b.page(595.0, 842.0).text(72.0, 760.0, 14.0, &format!("{label} page {i}"));
    }
    b.build()
}

#[test]
fn merge_extract_and_split() {
    let dir = TempDir::new("cli-merge");
    let a = write(&dir, "a.pdf", numbered(2, "A"));
    let b = write(&dir, "b.pdf", numbered(3, "B"));
    let out = dir.0.join("all.pdf").display().to_string();
    let said = ok(&["merge", &a, &b, "-o", &out]);
    assert!(said.contains("5 pages from 2 files"), "{said}");
    let (count, texts) = read(&out);
    assert_eq!(count, 5);
    assert_eq!(texts[2], "B page 1");

    // It won't replace a file unless told to.
    let (success, _, err) = cli(&["merge", &a, &b, "-o", &out]);
    assert!(!success && err.contains("--force"), "{err}");
    ok(&["merge", &b, &a, "-o", &out, "--force"]);
    assert_eq!(read(&out).1[0], "B page 1");

    let picked = dir.0.join("picked.pdf").display().to_string();
    ok(&["extract", &out, "5,1-2", "-o", &picked]);
    assert_eq!(read(&picked).1, ["A page 2", "B page 1", "B page 2"]);

    let parts = TempDir::new("cli-split");
    let said = ok(&["split", &out, "--every", "2", "-o", &parts.0.display().to_string()]);
    assert!(said.contains("3 files"), "{said}");
    assert_eq!(parts.files(), ["all-1.pdf", "all-2.pdf", "all-3.pdf"]);
    assert_eq!(read(parts.0.join("all-3.pdf")).0, 1);
    let ranges = TempDir::new("cli-split-ranges");
    ok(&["split", &out, "--ranges", "1-3;4-", "-o", &ranges.0.display().to_string()]);
    assert_eq!(read(ranges.0.join("all-2.pdf")).1, ["A page 1", "A page 2"]);

    let (success, _, err) = cli(&["extract", &out, "9", "-o", &dir.0.join("x.pdf").display().to_string()]);
    assert!(!success && err.contains("outside 1–5"), "{err}");
}

#[test]
fn rotate_in_place_and_flatten() {
    let dir = TempDir::new("cli-rotate");
    let f = write(&dir, "doc.pdf", numbered(3, "R"));
    ok(&["rotate", &f, "90", "--pages", "2-3", "--in-place"]);
    ok(&["rotate", &f, "-90", "--pages", "3", "--in-place"]);
    let e = engine();
    let info = e.open(Path::new(&f), None).unwrap();
    let rotations: Vec<u16> = (0..3).map(|p| e.page_geometry(info.id, p).unwrap().rotation).collect();
    e.close(info.id).unwrap();
    assert_eq!(rotations, [0, 90, 0]);
    let (success, _, err) = cli(&["rotate", &f, "45", "--in-place"]);
    assert!(!success && err.contains("multiple of 90"), "{err}");

    let noted = PdfBuilder::new()
        .page(595.0, 842.0)
        .annot("<< /Type /Annot /Subtype /Square /Rect [100 600 300 700] /F 4 /C [1 0 0] /BS << /W 4 >> >>")
        .build();
    let n = write(&dir, "noted.pdf", noted);
    let flat = dir.0.join("flat.pdf").display().to_string();
    let said = ok(&["flatten", &n, "-o", &flat]);
    assert!(said.contains("Flattened 1 page"), "{said}");
    let e = engine();
    let info = e.open(Path::new(&flat), None).unwrap();
    assert!(e.annotations(info.id, 0).unwrap().annotations.is_empty());
    let img = common::render_rgb(info.id, 0, 1.0);
    let red = common::count_in(
        &img,
        feuillet_core::Rect { left: 90.0, bottom: 590.0, right: 310.0, top: 710.0 },
        |p| p[0] > 180 && p[1] < 90,
    );
    e.close(info.id).unwrap();
    assert!(red > 100, "the square is drawn into the page: {red}");
}

#[test]
fn redact_finds_and_removes() {
    let dir = TempDir::new("cli-redact");
    let f = write(
        &dir,
        "letter.pdf",
        PdfBuilder::new()
            .page(595.0, 842.0)
            .text(72.0, 760.0, 12.0, "Contact jane.doe@example.com about Project Falcon.")
            .text(72.0, 730.0, 12.0, "Falcon ships in May.")
            .build(),
    );
    let said = ok(&["redact", &f, "--text", "falcon", "--emails", "--dry-run"]);
    assert!(
        said.contains("email  jane.doe@example.com") && said.contains("3 matches found; nothing written"),
        "{said}"
    );
    assert!(!dir.0.join("out.pdf").exists());

    let out = dir.0.join("out.pdf").display().to_string();
    let said = ok(&["redact", &f, "--text", "Falcon", "--match-case", "--emails", "-o", &out]);
    assert!(said.contains("Redacted 3 matches"), "{said}");
    let text = read(&out).1.join(" ");
    assert!(!text.contains("Falcon") && !text.contains("jane"), "{text}");
    assert!(text.contains("Contact") && text.contains("ships in May"), "{text}");

    let (success, _, err) = cli(&["redact", &f, "-o", &out, "--force"]);
    assert!(!success && err.contains("say what to redact"), "{err}");
}

#[test]
fn info_passwords_and_errors() {
    let dir = TempDir::new("cli-info");
    let f = write(&dir, "doc.pdf", PdfBuilder::new().page(595.0, 842.0).info("Title", "Field notes").build());
    let said = ok(&["info", &f]);
    assert!(
        said.contains("Pages:     1")
            && said.contains("Title:     Field notes")
            && said.contains("210 × 297 mm"),
        "{said}"
    );

    let locked = write(&dir, "locked.pdf", PdfBuilder::new().page(595.0, 842.0).user_password("pw").build());
    let (success, _, err) = cli(&["info", &locked]);
    assert!(!success && err.contains("protected"), "{err}");
    assert!(ok(&["info", &locked, "--password", "pw"]).contains("Pages:     1"));

    let (success, _, err) = cli(&["info", &dir.0.join("missing.pdf").display().to_string()]);
    assert!(!success && err.starts_with("feuillet-cli: "), "{err}");
    let (success, _, err) = cli(&["info", &f, "--pdfium", "/nowhere/libpdfium"]);
    assert!(!success && err.contains("PDFium"), "{err}");
}
