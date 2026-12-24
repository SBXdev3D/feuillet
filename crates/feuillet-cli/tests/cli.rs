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

/// Runs the tool with `input` on standard input.
fn cli_stdin(args: &[&str], input: &str) -> (bool, String, String) {
    use std::io::Write;
    let mut child = Command::new(env!("CARGO_BIN_EXE_feuillet-cli"))
        .args(args)
        .env("FEUILLET_PDFIUM", common::pdfium_path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("runs");
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

#[test]
fn marks_and_bates_across_files() {
    let dir = TempDir::new("cli-marks");
    let a = write(&dir, "a.pdf", numbered(2, "A"));
    let out = dir.0.join("marked.pdf").display().to_string();
    let said = ok(&[
        "marks",
        &a,
        "--footer-center",
        "Page {page} of {pages}",
        "--header-left",
        "{file}",
        "-o",
        &out,
    ]);
    assert!(said.contains("Marked 2 pages"), "{said}");
    let texts = read(&out).1;
    assert!(texts[1].contains("Page 2 of 2") && texts[0].contains("a"), "{texts:?}");
    let said = ok(&["marks", &out, "--remove", "--in-place"]);
    assert!(said.contains("Removed 4 marks"), "{said}");
    assert_eq!(read(&out).1[0], "A page 1");

    // One file with a Bates number, then three numbered into a folder.
    let said = ok(&[
        "marks",
        &a,
        "--bates",
        "ACME",
        "--bates-digits",
        "4",
        "--bates-start",
        "7",
        "-o",
        &out,
        "--force",
    ]);
    assert!(said.contains("(ACME0007 – ACME0008)"), "{said}");
    assert!(read(&out).1[1].contains("ACME0008"));
    let b = write(&dir, "b.pdf", numbered(3, "B"));
    let c = write(&dir, "c.pdf", numbered(1, "C"));
    let folder = TempDir::new("cli-bates");
    let f = folder.0.display().to_string();
    let said = ok(&["marks", &a, &b, &c, "--bates", "X-", "--bates-digits", "3", "--output-dir", &f]);
    assert!(
        said.contains("X-001 – X-002") && said.contains("X-003 – X-005") && said.contains("X-006 – X-006"),
        "{said}"
    );
    assert!(read(folder.0.join("b.pdf")).1[2].contains("X-005"));
    let (success, _, err) = cli(&["marks", &a, &b, "--bates", "X"]);
    assert!(!success && err.contains("--output-dir"), "{err}");
}

#[test]
fn protect_and_remove() {
    let dir = TempDir::new("cli-protect");
    let a = write(&dir, "a.pdf", numbered(1, "Secret"));
    let locked = dir.0.join("locked.pdf").display().to_string();
    // Passwords from standard input stay out of the process list.
    let (success, said, err) = cli_stdin(
        &["protect", &a, "--open-password", "-", "--permissions-password", "-", "--no-print", "-o", &locked],
        "open-pw\nowner-pw\n",
    );
    assert!(success, "{err}");
    assert!(said.contains("AES-256, a password to open it, no printing"), "{said}");
    let (success, _, err) = cli(&["info", &locked]);
    assert!(!success && err.contains("protected"), "{err}");
    let e = engine();
    let doc = e.open(&locked, Some("open-pw".into())).unwrap().id;
    let s = e.security(doc).unwrap();
    assert!(s.encrypted && !s.allowed.print && s.allowed.copy, "{s:?}");
    e.close(doc).unwrap();

    let (success, _, err) = cli(&["protect", &a, "--no-copy", "-o", &locked, "--force"]);
    assert!(!success && err.contains("--permissions-password"), "{err}");
    ok(&["protect", &locked, "--remove", "--password", "owner-pw", "--in-place"]);
    assert_eq!(read(&locked).1[0], "Secret page 1");
}

#[test]
fn images_make_and_add_pages() {
    let dir = TempDir::new("cli-images");
    let png = dir.0.join("wide.png");
    image::RgbImage::from_pixel(300, 150, image::Rgb([200, 30, 30])).save(&png).unwrap();
    let jpg = dir.0.join("tall.jpg");
    image::RgbImage::from_pixel(150, 300, image::Rgb([30, 30, 200])).save(&jpg).unwrap();
    let (png, jpg) = (png.display().to_string(), jpg.display().to_string());
    let out = dir.0.join("photos.pdf").display().to_string();
    let said = ok(&["images", &png, &jpg, "--page", "a4", "--margin", "36", "-o", &out]);
    assert!(said.contains("2 pages"), "{said}");
    let e = engine();
    let info = e.open(&out, None).unwrap();
    let sizes: Vec<(i32, i32)> =
        info.pages.iter().map(|p| (p.width.round() as i32, p.height.round() as i32)).collect();
    assert_eq!(sizes, [(842, 595), (595, 842)]);
    e.close(info.id).unwrap();

    let doc = write(&dir, "doc.pdf", numbered(2, "D"));
    let said = ok(&["images", &png, "--into", &doc, "--after", "1", "--in-place"]);
    assert!(said.contains("after page 1"), "{said}");
    let (count, texts) = read(&doc);
    assert_eq!((count, texts[2].as_str()), (3, "D page 2"));
    let (success, _, err) = cli(&["images", &png, "--fill"]);
    assert!(!success && err.contains("page size"), "{err}");
}

#[test]
fn pdfa_check_and_convert() {
    let dir = TempDir::new("cli-pdfa");
    let a = write(&dir, "a.pdf", numbered(1, "Archive"));
    let (success, said, err) = cli(&["pdfa", &a, "--check"]);
    assert!(!success && err.contains("in the way of PDF/A-2b") && said.contains("fixable"), "{said} {err}");
    let out = dir.0.join("archive.pdf").display().to_string();
    let (success, said, err) = cli(&["pdfa", &a, "-o", &out]);
    if success {
        assert!(said.contains("Converted to PDF/A-2b"), "{said}");
        let (success, said, err) = cli(&["pdfa", &out, "--check"]);
        assert!(success && said.contains("Claims PDF/A-2B"), "{said} {err}");
    } else {
        // The test fonts are not embedded; that is reported, not fixed.
        assert!(err.contains("can't become PDF/A"), "{err}");
    }
}

#[test]
fn compare_reports_changes() {
    let dir = TempDir::new("cli-compare");
    let old = write(
        &dir,
        "old.pdf",
        PdfBuilder::new().page(595.0, 842.0).text(72.0, 760.0, 14.0, "The fee is 100 euros").build(),
    );
    let new = write(
        &dir,
        "new.pdf",
        PdfBuilder::new().page(595.0, 842.0).text(72.0, 760.0, 14.0, "The fee is 120 euros").build(),
    );
    let said = ok(&["compare", &old, &new, "--text-only"]);
    assert!(
        said.contains("changed") && said.contains("\"100\" → \"120\"") && said.contains("1 difference"),
        "{said}"
    );
    assert!(ok(&["compare", &old, &old]).contains("No differences"));
}

#[test]
fn ocr_reads_a_scanned_page() {
    let Some(models) = std::env::var_os("FEUILLET_OCR_MODELS") else {
        eprintln!("skipped: set FEUILLET_OCR_MODELS to the folder with the OCR models");
        return;
    };
    let models = models.to_string_lossy().into_owned();
    let dir = TempDir::new("cli-ocr");
    // A page of text, drawn as a picture, made into a PDF: a scan.
    let e = engine();
    let page = PdfBuilder::new().page(400.0, 200.0).text(40.0, 120.0, 28.0, "Invoice number 4821").build();
    let doc = e.open_bytes(page, None).unwrap().id;
    let (w, h, rgb) = common::render_rgb(doc, 0, 3.0);
    e.close(doc).unwrap();
    let png = dir.0.join("scan.png");
    image::RgbImage::from_raw(w, h, rgb).unwrap().save(&png).unwrap();
    let scan = dir.0.join("scan.pdf").display().to_string();
    ok(&["images", &png.display().to_string(), "-o", &scan]);
    assert_eq!(read(&scan).1[0].trim(), "");

    let said = ok(&["ocr", &scan, "--models", &models, "--in-place"]);
    assert!(said.contains("Recognized") && said.contains("on 1 page"), "{said}");
    let text = read(&scan).1[0].clone();
    assert!(text.contains("Invoice") && text.contains("4821"), "{text}");
    // Pages with text are left alone.
    assert!(ok(&["ocr", &scan, "--models", &models, "--in-place"]).contains("1 page already had text"));
}
