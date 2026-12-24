//! The commands that mirror the app's document tools: OCR, PDF/A, Compare,
//! headers and footers (with Bates numbers), password protection and pages
//! from images.

use std::io::BufRead;
use std::path::{Path, PathBuf};

use feuillet_core::{
    Band, Bates, BatesJob, ChangeKind, Color, DocId, Engine, Fit, ImageLayout, ImagePageSize, OcrModels,
    PageMarks, Protection, Watermark,
};

use crate::{Outcome, message, plural};

type Res<T> = std::result::Result<T, String>;

/// A progress line, rewritten in place; only when standard error is a terminal.
fn progress(msg: &str) {
    use std::io::IsTerminal;
    if std::io::stderr().is_terminal() {
        eprint!("\r{msg:<60}");
    }
}

/// Clears the progress line.
fn progress_done() {
    use std::io::IsTerminal;
    if std::io::stderr().is_terminal() {
        eprint!("\r{:60}\r", "");
    }
}

// ---- OCR -------------------------------------------------------------------------------

/// The model files OCR needs, as the app downloads them.
const MODEL_FILES: [&str; 2] = ["text-detection.onnx", "text-recognition.onnx"];

/// Where the models are: `--models`, FEUILLET_OCR_MODELS, or the app's copy.
pub fn models_dir(flag: Option<PathBuf>) -> Res<PathBuf> {
    let app = app_data_dir().map(|d| d.join("ocr-models-1"));
    let candidates: Vec<PathBuf> = flag
        .into_iter()
        .chain(std::env::var_os("FEUILLET_OCR_MODELS").map(PathBuf::from))
        .chain(app)
        .collect();
    candidates.iter().find(|d| MODEL_FILES.iter().all(|f| d.join(f).is_file())).cloned().ok_or_else(|| {
        format!(
            "the OCR models were not found{}. Run Recognize Text once in the Feuillet app (it downloads them), \
             or download {} from the ocr-models-1 release on GitHub into a folder and give --models FOLDER.",
            if candidates.is_empty() {
                String::new()
            } else {
                format!(" in {}", candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))
            },
            MODEL_FILES.join(" and ")
        )
    })
}

/// The app's data folder (Tauri's app_data_dir for com.sbxdev.feuillet).
fn app_data_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| home.map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join("com.sbxdev.feuillet"))
}

/// Recognizes the chosen pages that have no text yet. Returns (pages done,
/// pages skipped, words).
pub fn ocr(engine: &Engine, doc: DocId, pages: Vec<u32>, models: &Path) -> Res<(u32, u32, u32)> {
    let m = OcrModels::load(&models.join(MODEL_FILES[0]), &models.join(MODEL_FILES[1])).map_err(message)?;
    let (mut found, mut skipped) = (Vec::new(), 0);
    let total = pages.len();
    for (i, page) in pages.into_iter().enumerate() {
        if engine.page_has_text(doc, page).map_err(message)? {
            skipped += 1;
            continue;
        }
        progress(&format!("feuillet-cli: recognizing page {} ({} of {total})…", page + 1, i + 1));
        let image = engine.ocr_image(doc, page).map_err(message)?;
        let words = m.recognize(&image).map_err(message)?;
        found.push((page, words));
    }
    progress_done();
    let words: usize = found.iter().map(|(_, w)| w.len()).sum();
    let done = found.iter().filter(|(_, w)| !w.is_empty()).count() as u32;
    if words > 0 {
        engine.add_text_layer(doc, found).map_err(message)?;
    }
    Ok((done, skipped, words as u32))
}

// ---- Compare ---------------------------------------------------------------------------

/// The differences as lines of text, and how many there are.
pub fn compare_report(engine: &Engine, old: DocId, new: DocId, text_only: bool) -> Res<(Vec<String>, usize)> {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let result = engine
        .compare(
            old,
            new,
            |p| progress(&format!("feuillet-cli: comparing… {}%", p.done * 100 / p.total.max(1))),
            &cancel,
        )
        .map_err(message)?;
    progress_done();
    let quote = |s: &str| {
        let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
        let short: String = s.chars().take(80).collect();
        if short.len() < s.len() { format!("\"{short}…\"") } else { format!("\"{short}\"") }
    };
    let page = |side: &Option<feuillet_core::ChangeSide>| side.as_ref().map(|s| s.page + 1);
    let mut lines = Vec::new();
    for c in &result.changes {
        let (o, n) = (page(&c.old), page(&c.new));
        let at = match (o, n) {
            (Some(o), Some(n)) if o == n => format!("page {o}"),
            (Some(o), Some(n)) => format!("page {o} → {n}"),
            (Some(o), None) => format!("old page {o}"),
            (None, Some(n)) => format!("new page {n}"),
            (None, None) => String::new(),
        };
        let text = |s: &Option<feuillet_core::ChangeSide>| quote(s.as_ref().map_or("", |s| s.text.as_str()));
        let line = match c.kind {
            ChangeKind::Inserted => format!("{at:<14} added     {}", text(&c.new)),
            ChangeKind::Deleted => format!("{at:<14} removed   {}", text(&c.old)),
            ChangeKind::Replaced => format!("{at:<14} changed   {} → {}", text(&c.old), text(&c.new)),
            ChangeKind::Visual if text_only => continue,
            ChangeKind::Visual => format!("{at:<14} looks different (same text)"),
            ChangeKind::PageAdded => format!("{at:<14} page added"),
            ChangeKind::PageRemoved => format!("{at:<14} page removed"),
        };
        lines.push(line);
    }
    let n = lines.len();
    if result.coarse {
        lines.push(
            "(the texts differ too much to compare word by word everywhere; some changes cover more)".into(),
        );
    }
    Ok((lines, n))
}

// ---- Headers, footers, Bates numbers -----------------------------------------------------

pub struct MarksArgs {
    pub header: [Option<String>; 3],
    pub footer: [Option<String>; 3],
    pub size: f32,
    pub margin: f32,
    pub color: String,
    pub start: u32,
    pub watermark: Option<String>,
    pub watermark_size: f32,
    pub watermark_color: String,
    pub watermark_opacity: f32,
    pub watermark_angle: f32,
    pub watermark_front: bool,
    pub bates_prefix: Option<String>,
    pub bates_suffix: String,
    pub bates_digits: u8,
    pub bates_start: u64,
}

pub fn colour(s: &str) -> Res<Color> {
    let s = s.trim();
    let hex = if s.starts_with('#') { s.to_string() } else { format!("#{s}") };
    Color::parse(&hex).ok_or_else(|| format!("{s} is not a colour like #1a2b3c"))
}

/// The marks the flags describe, with `{date}` filled in. `{file}` and
/// `{title}` are filled per file by [`fill_file`].
pub fn page_marks(a: &MarksArgs) -> Res<PageMarks> {
    let date = today();
    let band = |b: &[Option<String>; 3]| {
        let f = |s: &Option<String>| s.clone().unwrap_or_default().replace("{date}", &date);
        Band { left: f(&b[0]), center: f(&b[1]), right: f(&b[2]) }
    };
    let (header, mut footer) = (band(&a.header), band(&a.footer));
    let bates = a.bates_prefix.as_ref().map(|prefix| Bates {
        prefix: prefix.clone(),
        suffix: a.bates_suffix.clone(),
        digits: a.bates_digits,
        start: a.bates_start,
    });
    let uses = |b: &Band| [&b.left, &b.center, &b.right].iter().any(|s| s.contains("{bates}"));
    if bates.is_some() && !uses(&header) && !uses(&footer) {
        if !footer.right.is_empty() {
            return Err("say where the Bates number goes: put {bates} in a header or footer".into());
        }
        footer.right = "{bates}".into();
    }
    let watermark = match &a.watermark {
        Some(text) => Some(Watermark {
            text: text.replace("{date}", &date),
            size: a.watermark_size,
            color: colour(&a.watermark_color)?,
            opacity: a.watermark_opacity,
            angle: a.watermark_angle,
            behind: !a.watermark_front,
        }),
        None => None,
    };
    Ok(PageMarks {
        header,
        footer,
        size: a.size,
        color: colour(&a.color)?,
        margin: a.margin,
        first_number: a.start,
        watermark,
        pages: Vec::new(),
        bates,
    })
}

/// `{file}` and `{title}` for one file.
pub fn fill_file(marks: &mut PageMarks, path: &Path, title: Option<&str>) {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let title = title.filter(|t| !t.trim().is_empty()).unwrap_or(&stem).to_string();
    for band in [&mut marks.header, &mut marks.footer] {
        for s in [&mut band.left, &mut band.center, &mut band.right] {
            *s = s.replace("{file}", &stem).replace("{title}", &title);
        }
    }
    if let Some(w) = &mut marks.watermark {
        w.text = w.text.replace("{file}", &stem).replace("{title}", &title);
    }
}

/// Bates-numbers several files into `folder`, the counter running on.
pub fn bates_files(
    engine: &Engine,
    inputs: &[PathBuf],
    folder: &Path,
    marks: PageMarks,
    password: Option<String>,
) -> Outcome {
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let mut jobs = Vec::new();
    for input in inputs {
        let name = input.file_name().ok_or_else(|| format!("{} is not a file", input.display()))?;
        let output = folder.join(name);
        if crate::same_file(&output, input) {
            return Err("write the numbered copies to another folder than the files' own".into());
        }
        jobs.push(BatesJob { input: input.clone(), output, password: password.clone() });
    }
    let total = jobs.len();
    let done = engine
        .bates_files(jobs, marks, |i| {
            progress(&format!("feuillet-cli: numbering file {} of {total}…", i + 1))
        })
        .map_err(message)?;
    progress_done();
    for d in &done {
        println!(
            "{}  {} – {}  ({} {})",
            d.output,
            d.first,
            d.last,
            d.pages,
            plural(d.pages as usize, "page")
        );
    }
    println!("{} files numbered", done.len());
    Ok(())
}

/// Today as YYYY-MM-DD, from the system clock (UTC).
fn today() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = (secs / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

// ---- Protection ------------------------------------------------------------------------

/// A password given as "-" is read from standard input, one line each, so it
/// stays out of the process list and shell history.
pub fn password_arg(value: Option<String>, stdin: &mut impl BufRead) -> Res<Option<String>> {
    match value.as_deref() {
        Some("-") => {
            let mut line = String::new();
            stdin.read_line(&mut line).map_err(|e| format!("could not read the password: {e}"))?;
            let line = line.trim_end_matches(['\r', '\n']).to_string();
            if line.is_empty() {
                return Err("an empty password was read".into());
            }
            Ok(Some(line))
        }
        _ => Ok(value),
    }
}

pub fn protection(
    open: Option<String>,
    permissions: Option<String>,
    no_print: bool,
    no_copy: bool,
    no_changes: bool,
) -> Res<Protection> {
    let limited = no_print || no_copy || no_changes;
    if open.is_none() && !limited {
        return Err("give --open-password, limits (--no-print, --no-copy, --no-changes), or --remove".into());
    }
    if limited && permissions.is_none() {
        return Err("limits need a --permissions-password, which lifts them".into());
    }
    Ok(Protection::Set {
        open_password: open,
        permissions_password: permissions,
        allow_print: !no_print,
        allow_copy: !no_copy,
        allow_changes: !no_changes,
    })
}

// ---- Images ----------------------------------------------------------------------------

pub fn image_layout(page: &str, fill: bool, margin: f32, no_rotate: bool) -> Res<ImageLayout> {
    let size = |w: f32, h: f32| Some(ImagePageSize { width: w, height: h });
    let page = match page.to_ascii_lowercase().as_str() {
        "image" | "auto" => None,
        "a4" => size(595.28, 841.89),
        "a5" => size(419.53, 595.28),
        "a3" => size(841.89, 1190.55),
        "letter" => size(612.0, 792.0),
        "legal" => size(612.0, 1008.0),
        other => {
            let (w, h) = other
                .split_once('x')
                .and_then(|(w, h)| Some((w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?)))
                .ok_or_else(|| {
                    format!(
                        "--page is image, a3, a4, a5, letter, legal, or WIDTHxHEIGHT in points, not {other}"
                    )
                })?;
            size(w, h)
        }
    };
    if page.is_none() && (fill || margin > 0.0) {
        return Err("--fill and --margin need a page size (--page a4, letter…)".into());
    }
    Ok(ImageLayout { page, auto_rotate: !no_rotate, fit: if fill { Fit::Fill } else { Fit::Fit }, margin })
}

/// Reads image files; HEIC and AVIF are converted with `sips` on macOS.
pub fn read_images(paths: &[PathBuf]) -> Res<Vec<Vec<u8>>> {
    paths
        .iter()
        .map(|p| {
            let bytes = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            if is_heif(&bytes) { heif_to_jpeg(p) } else { Ok(bytes) }
        })
        .collect()
}

fn is_heif(b: &[u8]) -> bool {
    b.len() >= 12
        && &b[4..8] == b"ftyp"
        && matches!(
            &b[8..12],
            b"heic" | b"heix" | b"hevc" | b"hevx" | b"heim" | b"heis" | b"mif1" | b"msf1" | b"avif" | b"avis"
        )
}

#[cfg(target_os = "macos")]
fn heif_to_jpeg(path: &Path) -> Res<Vec<u8>> {
    let dir = std::env::temp_dir().join(format!("feuillet-cli-heic-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let out = dir.join("image.jpg");
    let ok = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "jpeg", "-s", "formatOptions", "92"])
        .arg(path)
        .arg("--out")
        .arg(&out)
        .output()
        .is_ok_and(|o| o.status.success());
    let bytes = if ok { std::fs::read(&out).ok() } else { None };
    let _ = std::fs::remove_dir_all(&dir);
    bytes.ok_or_else(|| format!("{}: this HEIC image could not be converted", path.display()))
}

#[cfg(not(target_os = "macos"))]
fn heif_to_jpeg(path: &Path) -> Res<Vec<u8>> {
    Err(format!("{}: HEIC images can be read on macOS only; convert it to JPEG first", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_layouts() {
        let d = today();
        assert_eq!(d.len(), 10);
        assert!(d.starts_with("20"), "{d}");
        assert!(image_layout("a4", true, 18.0, false).unwrap().page.is_some());
        assert_eq!(image_layout("300x400", false, 0.0, false).unwrap().page.unwrap().height, 400.0);
        assert!(image_layout("image", true, 0.0, false).is_err());
        assert!(image_layout("huge", false, 0.0, false).is_err());
        assert!(protection(None, None, false, false, false).is_err());
        assert!(protection(None, None, true, false, false).is_err());
        let mut input = std::io::Cursor::new(b"s3cret\nother\n".to_vec());
        assert_eq!(password_arg(Some("-".into()), &mut input).unwrap().as_deref(), Some("s3cret"));
        assert_eq!(password_arg(Some("-".into()), &mut input).unwrap().as_deref(), Some("other"));
        assert_eq!(colour("ff0000").unwrap(), Color { r: 255, g: 0, b: 0 });
    }
}
