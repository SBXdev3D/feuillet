//! `feuillet-cli`: merge, split, rotate, redact, flatten, OCR, PDF/A,
//! compare, headers and footers, passwords and more, from the command line,
//! with the same engine as the Feuillet app.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use feuillet_core::{Compress, DocId, Engine, Error, PageAreas, Sought, pdfium_library_name};

mod ranges;
mod tools;

#[derive(Parser)]
#[command(name = "feuillet-cli", version, about = "Work on PDF files with Feuillet's engine.")]
struct Cli {
    #[command(subcommand)]
    command: Command,
    /// The PDFium library to use; FEUILLET_PDFIUM also sets it.
    #[arg(long, global = true, value_name = "PATH")]
    pdfium: Option<PathBuf>,
    /// The password of protected input files.
    #[arg(long, global = true)]
    password: Option<String>,
}

// Parsed once at startup: the size of the largest variant doesn't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
enum Command {
    /// Show a file's pages, version and properties.
    Info { input: PathBuf },
    /// Join files into one, in the order given.
    Merge {
        #[arg(required = true, num_args = 2..)]
        inputs: Vec<PathBuf>,
        #[command(flatten)]
        out: Output,
    },
    /// Write chosen pages, in the order given, to a new file.
    Extract {
        input: PathBuf,
        /// Pages such as "1-3,8,10-" (1 is the first page; "10-" runs to the end).
        pages: String,
        #[command(flatten)]
        out: Output,
    },
    /// Split a file into several: every N pages, or at the ranges given.
    Split {
        input: PathBuf,
        /// Pages per file.
        #[arg(long, conflicts_with = "ranges", required_unless_present = "ranges")]
        every: Option<u32>,
        /// One file per range, separated by semicolons: "1-3;4-10;11-".
        #[arg(long)]
        ranges: Option<String>,
        /// The folder to write to; files are named after the input.
        #[arg(short, long, value_name = "FOLDER", default_value = ".")]
        output: PathBuf,
    },
    /// Turn pages by 90, 180 or 270 degrees clockwise (negative: anticlockwise).
    Rotate {
        input: PathBuf,
        #[arg(allow_hyphen_values = true)]
        degrees: i32,
        /// Pages to turn; all when left out.
        #[arg(long)]
        pages: Option<String>,
        #[command(flatten)]
        out: Output,
    },
    /// Remove text, and what lies under it, for good: words, emails, phone
    /// numbers, card numbers or IBANs.
    Redact {
        input: PathBuf,
        /// Text to remove; may be repeated.
        #[arg(long = "text", value_name = "TEXT")]
        texts: Vec<String>,
        #[arg(long)]
        match_case: bool,
        #[arg(long)]
        whole_word: bool,
        #[arg(long)]
        emails: bool,
        #[arg(long)]
        phones: bool,
        /// Payment card numbers that pass the Luhn check.
        #[arg(long)]
        cards: bool,
        /// IBANs that pass their check digits.
        #[arg(long)]
        ibans: bool,
        /// List what would be removed, and write nothing.
        #[arg(long)]
        dry_run: bool,
        #[command(flatten)]
        out: OptionalOutput,
    },
    /// Draw annotations and form fields into the pages.
    Flatten {
        input: PathBuf,
        #[command(flatten)]
        out: Output,
    },
    /// Make the file smaller by resizing images to what their size on the page needs.
    Compress {
        input: PathBuf,
        /// Images are kept at least this sharp where they are drawn largest.
        #[arg(long, default_value_t = 150)]
        dpi: u32,
        /// JPEG quality, 30 to 95.
        #[arg(long, default_value_t = 80)]
        quality: u8,
        #[command(flatten)]
        out: Output,
    },
    /// Recognize the text of scanned pages, so it can be searched and copied.
    /// Pages that already have text are left alone.
    Ocr {
        input: PathBuf,
        /// Pages to read; all when left out.
        #[arg(long)]
        pages: Option<String>,
        /// The folder with the OCR models (FEUILLET_OCR_MODELS also sets it);
        /// by default, the copy the Feuillet app downloaded.
        #[arg(long, value_name = "FOLDER")]
        models: Option<PathBuf>,
        #[command(flatten)]
        out: Output,
    },
    /// Check a file against PDF/A-2b (for archiving), or convert it.
    Pdfa {
        input: PathBuf,
        /// Only report what stands in the way; write nothing. Exits with an
        /// error when the file does not conform.
        #[arg(long)]
        check: bool,
        #[command(flatten)]
        out: OptionalOutput,
    },
    /// List what changed between two versions of a file, page by page.
    Compare {
        old: PathBuf,
        new: PathBuf,
        /// Leave out places that only look different (same text).
        #[arg(long)]
        text_only: bool,
        /// The password of the new file, when it differs from --password.
        #[arg(long)]
        new_password: Option<String>,
    },
    /// Add headers, footers, page numbers, Bates numbers or a watermark.
    /// In the text, {page}, {pages}, {date}, {file}, {title} and {bates} are
    /// filled in. Several files need --output-dir; Bates numbers run on from
    /// one file to the next.
    Marks {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(long, value_name = "TEXT")]
        header_left: Option<String>,
        #[arg(long, value_name = "TEXT")]
        header_center: Option<String>,
        #[arg(long, value_name = "TEXT")]
        header_right: Option<String>,
        #[arg(long, value_name = "TEXT")]
        footer_left: Option<String>,
        #[arg(long, value_name = "TEXT")]
        footer_center: Option<String>,
        #[arg(long, value_name = "TEXT")]
        footer_right: Option<String>,
        /// Text size, in points.
        #[arg(long, default_value_t = 10.0)]
        size: f32,
        /// Distance from the page edges, in points.
        #[arg(long, default_value_t = 28.0)]
        margin: f32,
        #[arg(long, default_value = "#000000")]
        color: String,
        /// The number {page} shows on the first page marked.
        #[arg(long, default_value_t = 1)]
        start: u32,
        /// Pages to mark; all when left out (one file only).
        #[arg(long)]
        pages: Option<String>,
        /// Watermark text, drawn diagonally behind the content.
        #[arg(long, value_name = "TEXT")]
        watermark: Option<String>,
        #[arg(long, default_value_t = 96.0)]
        watermark_size: f32,
        #[arg(long, default_value = "#e5484d")]
        watermark_color: String,
        /// 0 (invisible) to 1 (solid).
        #[arg(long, default_value_t = 0.25)]
        watermark_opacity: f32,
        /// Degrees, anticlockwise.
        #[arg(long, default_value_t = 45.0, allow_hyphen_values = true)]
        watermark_angle: f32,
        /// Draw the watermark over the content instead of behind it.
        #[arg(long)]
        watermark_front: bool,
        /// Add a Bates number with this prefix (at the bottom right unless
        /// {bates} is placed elsewhere).
        #[arg(long, value_name = "PREFIX")]
        bates: Option<String>,
        #[arg(long, default_value = "", value_name = "SUFFIX")]
        bates_suffix: String,
        /// Digits in the counter, padded with zeros.
        #[arg(long, default_value_t = 6)]
        bates_digits: u8,
        /// The first Bates number.
        #[arg(long, default_value_t = 1)]
        bates_start: u64,
        /// Take off the headers, footers and watermarks Feuillet added instead.
        #[arg(long)]
        remove: bool,
        /// With several files: the folder for the marked copies, under the same names.
        #[arg(long, value_name = "FOLDER")]
        output_dir: Option<PathBuf>,
        #[command(flatten)]
        out: OptionalOutput,
    },
    /// Add a password (AES-256) or limits on printing, copying and changes;
    /// or remove the protection. A password given as "-" is read from
    /// standard input.
    Protect {
        input: PathBuf,
        /// Needed to open the file.
        #[arg(long, value_name = "PASSWORD")]
        open_password: Option<String>,
        /// Lifts the limits; needed with --no-print, --no-copy or --no-changes.
        #[arg(long, value_name = "PASSWORD")]
        permissions_password: Option<String>,
        #[arg(long)]
        no_print: bool,
        #[arg(long)]
        no_copy: bool,
        #[arg(long)]
        no_changes: bool,
        /// Save without any password or limits (give the current one with --password).
        #[arg(long, conflicts_with_all = ["open_password", "permissions_password", "no_print", "no_copy", "no_changes"])]
        remove: bool,
        #[command(flatten)]
        out: Output,
    },
    /// Make a PDF from images, one per page (JPEG, PNG, GIF, WebP; HEIC on
    /// macOS), or add them as pages to a PDF with --into.
    Images {
        #[arg(required = true)]
        images: Vec<PathBuf>,
        /// image (each image's own size), a3, a4, a5, letter, legal, or WIDTHxHEIGHT in points.
        #[arg(long, default_value = "image")]
        page: String,
        /// Cover the page, cutting off what overflows, instead of showing the whole image.
        #[arg(long)]
        fill: bool,
        /// White around each image, in points.
        #[arg(long, default_value_t = 0.0)]
        margin: f32,
        /// Keep every page upright instead of turning it to suit wide images.
        #[arg(long)]
        no_rotate: bool,
        /// Add the images to this PDF instead of making a new one.
        #[arg(long, value_name = "PDF")]
        into: Option<PathBuf>,
        /// With --into: the page to add them after (0 for the start); the end by default.
        #[arg(long)]
        after: Option<u32>,
        #[command(flatten)]
        out: OptionalOutput,
    },
}

#[derive(Args)]
struct Output {
    /// The file to write.
    #[arg(short, long, value_name = "FILE", required_unless_present = "in_place")]
    output: Option<PathBuf>,
    /// Overwrite the input instead.
    #[arg(long, conflicts_with = "output")]
    in_place: bool,
    /// Replace the output file if it exists.
    #[arg(short, long)]
    force: bool,
}

/// An output that a dry run does without.
#[derive(Args)]
struct OptionalOutput {
    /// The file to write.
    #[arg(short, long, value_name = "FILE")]
    output: Option<PathBuf>,
    /// Overwrite the input instead.
    #[arg(long, conflicts_with = "output")]
    in_place: bool,
    /// Replace the output file if it exists.
    #[arg(short, long)]
    force: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("feuillet-cli: {msg}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) type Outcome = std::result::Result<(), String>;

fn run(cli: Cli) -> Outcome {
    let engine = start(cli.pdfium.as_deref())?;
    let password = cli.password;
    let open_info = |path: &Path| -> std::result::Result<feuillet_core::DocInfo, String> {
        let info = engine.open(path, password.clone()).map_err(|e| match e {
            Error::PasswordRequired => format!("{} is protected: give its --password", path.display()),
            Error::WrongPassword => format!("wrong password for {}", path.display()),
            e => format!("{}: {}", path.display(), message(e)),
        })?;
        if let Some(pages) = info.repaired {
            eprintln!("feuillet-cli: {} was damaged; repaired, {pages} pages could be read", path.display());
        }
        Ok(info)
    };
    let open = |path: &Path| open_info(path).map(|d| d.id);
    let fail = |e: Error| message(e);

    match cli.command {
        Command::Info { input } => {
            let info = open_info(&input)?;
            let m = &info.metadata;
            println!("File:      {}", input.display());
            println!("Pages:     {}", info.page_count);
            if let Some(first) = info.pages.first() {
                let same = info
                    .pages
                    .iter()
                    .all(|p| (p.width - first.width).abs() < 0.5 && (p.height - first.height).abs() < 0.5);
                let size = format!(
                    "{:.0} × {:.0} pt ({:.0} × {:.0} mm)",
                    first.width,
                    first.height,
                    first.width * 25.4 / 72.0,
                    first.height * 25.4 / 72.0
                );
                println!("Page size: {size}{}", if same { "" } else { " on page 1; others differ" });
            }
            if let Some(v) = &info.pdf_version {
                println!("Version:   PDF {v}");
            }
            for (label, value) in [
                ("Title", &m.title),
                ("Author", &m.author),
                ("Subject", &m.subject),
                ("Keywords", &m.keywords),
                ("Creator", &m.creator),
                ("Producer", &m.producer),
                ("Created", &m.created),
                ("Modified", &m.modified),
            ] {
                if let Some(v) = value {
                    println!("{:<10} {v}", format!("{label}:"));
                }
            }
            println!("Bookmarks: {}", if info.has_outline { "yes" } else { "no" });
            Ok(())
        }
        Command::Merge { inputs, out } => {
            let target = out.target(&inputs[0])?;
            let doc = open(&inputs[0])?;
            for input in &inputs[1..] {
                let count = engine.info(doc).map_err(fail)?.page_count;
                engine
                    .merge(doc, input, count, password.clone())
                    .map_err(|e| format!("{}: {}", input.display(), message(e)))?;
            }
            let pages = engine.info(doc).map_err(fail)?.page_count;
            write(&engine, doc, &target)?;
            println!("Wrote {} ({pages} pages from {} files)", target.display(), inputs.len());
            Ok(())
        }
        Command::Extract { input, pages, out } => {
            let target = out.target(&input)?;
            let doc = open(&input)?;
            let count = engine.info(doc).map_err(fail)?.page_count;
            let list = ranges::parse(&pages, count)?;
            if target == input {
                return Err("extract writes a new file: give --output".into());
            }
            engine.extract(doc, list.clone(), &target).map_err(fail)?;
            println!("Wrote {} ({} pages)", target.display(), list.len());
            Ok(())
        }
        Command::Split { input, every, ranges: spec, output } => {
            let doc = open(&input)?;
            let count = engine.info(doc).map_err(fail)?.page_count;
            let groups: Vec<Vec<u32>> = match (every, spec) {
                (Some(0), _) => return Err("--every needs at least 1 page".into()),
                (Some(n), _) => {
                    (0..count).collect::<Vec<_>>().chunks(n as usize).map(<[u32]>::to_vec).collect()
                }
                (None, Some(spec)) => spec
                    .split(';')
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| ranges::parse(s, count))
                    .collect::<std::result::Result<_, _>>()?,
                (None, None) => unreachable!("clap requires one"),
            };
            if !output.is_dir() {
                return Err(format!("{} is not a folder", output.display()));
            }
            let stem = input.file_stem().map_or("part".into(), |s| s.to_string_lossy().into_owned());
            let width = groups.len().to_string().len();
            let parts: Vec<(Vec<u32>, PathBuf)> = groups
                .into_iter()
                .enumerate()
                .map(|(i, g)| (g, output.join(format!("{stem}-{:0width$}.pdf", i + 1))))
                .collect();
            let names: Vec<String> = parts.iter().map(|(_, p)| p.display().to_string()).collect();
            let n = engine.split(doc, parts).map_err(fail)?;
            for name in names {
                println!("Wrote {name}");
            }
            println!("{n} files");
            Ok(())
        }
        Command::Rotate { input, degrees, pages, out } => {
            if degrees % 90 != 0 {
                return Err("degrees must be a multiple of 90".into());
            }
            let target = out.target(&input)?;
            let doc = open(&input)?;
            let count = engine.info(doc).map_err(fail)?.page_count;
            let list = match pages {
                Some(spec) => ranges::parse(&spec, count)?,
                None => (0..count).collect(),
            };
            let n = list.len();
            engine.rotate_pages(doc, list, degrees).map_err(fail)?;
            write(&engine, doc, &target)?;
            println!("Turned {n} {} by {degrees}°; wrote {}", plural(n, "page"), target.display());
            Ok(())
        }
        Command::Redact {
            input,
            texts,
            match_case,
            whole_word,
            emails,
            phones,
            cards,
            ibans,
            dry_run,
            out,
        } => {
            let mut sought: Vec<Sought> =
                texts.into_iter().map(|query| Sought::Text { query, match_case, whole_word }).collect();
            for (on, s) in [
                (emails, Sought::Emails),
                (phones, Sought::Phones),
                (cards, Sought::CardNumbers),
                (ibans, Sought::Ibans),
            ] {
                if on {
                    sought.push(s);
                }
            }
            if sought.is_empty() {
                return Err("say what to redact: --text, --emails, --phones, --cards or --ibans".into());
            }
            let target = if dry_run {
                None
            } else {
                Some(Output { output: out.output, in_place: out.in_place, force: out.force }.target(&input)?)
            };
            let doc = open(&input)?;
            let found = engine.find_for_redaction(doc, sought).map_err(fail)?;
            for f in &found.findings {
                println!("page {:>4}  {:<6} {}", f.page + 1, f.kind, f.text);
            }
            if found.truncated {
                println!("(stopped after {} matches)", found.findings.len());
            }
            let n = found.findings.len();
            let Some(target) = target else {
                println!("{n} {} found; nothing written", plural(n, "match"));
                return Ok(());
            };
            if n == 0 {
                println!("Nothing found; nothing written");
                return Ok(());
            }
            let areas =
                found.findings.into_iter().map(|f| PageAreas { page: f.page, rects: f.rects }).collect();
            let report = engine.redact_areas(doc, areas).map_err(fail)?.value;
            write(&engine, doc, &target)?;
            println!(
                "Redacted {n} {}: {} characters, {} objects, {} annotations removed{}; wrote {}",
                plural(n, "match"),
                report.characters,
                report.objects,
                report.annotations,
                if report.images_covered > 0 {
                    format!(", {} images covered", report.images_covered)
                } else {
                    String::new()
                },
                target.display()
            );
            Ok(())
        }
        Command::Flatten { input, out } => {
            let target = out.target(&input)?;
            let doc = open(&input)?;
            let count = engine.info(doc).map_err(fail)?.page_count;
            let n = engine.flatten(doc, (0..count).collect()).map_err(fail)?.value;
            write(&engine, doc, &target)?;
            println!("Flattened {n} {}; wrote {}", plural(n as usize, "page"), target.display());
            Ok(())
        }
        Command::Compress { input, dpi, quality, out } => {
            let target = out.target(&input)?;
            let doc = open(&input)?;
            let before = std::fs::metadata(&input).map(|m| m.len()).unwrap_or(0);
            let report = engine.compress(doc, Compress { max_dpi: dpi, quality }).map_err(fail)?.value;
            write(&engine, doc, &target)?;
            let after = std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0);
            println!(
                "{} images made smaller; {} → {}; wrote {}",
                report.images,
                size(before),
                size(after),
                target.display()
            );
            Ok(())
        }
        Command::Ocr { input, pages, models, out } => {
            let models = tools::models_dir(models)?;
            let target = out.target(&input)?;
            let doc = open(&input)?;
            let count = engine.info(doc).map_err(fail)?.page_count;
            let list = match pages {
                Some(spec) => ranges::parse(&spec, count)?,
                None => (0..count).collect(),
            };
            let (done, skipped, words) = tools::ocr(&engine, doc, list, &models)?;
            let skipped = if skipped > 0 {
                format!("; {skipped} {} already had text", plural(skipped as usize, "page"))
            } else {
                String::new()
            };
            if words == 0 {
                println!("No text found{skipped}; nothing written");
                return Ok(());
            }
            write(&engine, doc, &target)?;
            println!(
                "Recognized {words} {} on {done} {}{skipped}; wrote {}",
                plural(words as usize, "word"),
                plural(done as usize, "page"),
                target.display()
            );
            Ok(())
        }
        Command::Pdfa { input, check, out } => {
            let target = if check { None } else { Some(out.require().target(&input)?) };
            let doc = open(&input)?;
            let report = engine.pdfa_check(doc).map_err(fail)?;
            if let Some(c) = &report.claimed {
                println!("Claims PDF/A-{c}");
            }
            for i in &report.issues {
                println!("{}  {}", if i.fixable { "fixable    " } else { "not fixable" }, i.message);
            }
            let Some(target) = target else {
                if report.issues.is_empty() {
                    println!("Meets PDF/A-2b as far as Feuillet checks");
                    return Ok(());
                }
                return Err(format!(
                    "{} {} in the way of PDF/A-2b",
                    report.issues.len(),
                    plural(report.issues.len(), "problem")
                ));
            };
            engine.pdfa_convert(doc).map_err(fail)?;
            write(&engine, doc, &target)?;
            println!("Converted to PDF/A-2b; wrote {}", target.display());
            Ok(())
        }
        Command::Compare { old, new, text_only, new_password } => {
            let a = open(&old)?;
            let b = match new_password {
                Some(p) => {
                    engine.open(&new, Some(p)).map_err(|e| format!("{}: {}", new.display(), message(e)))?.id
                }
                None => open(&new)?,
            };
            let (lines, n) = tools::compare_report(&engine, a, b, text_only)?;
            for l in &lines {
                println!("{l}");
            }
            println!(
                "{}",
                if n == 0 {
                    "No differences".to_string()
                } else {
                    format!("{n} {}", plural(n, "difference"))
                }
            );
            Ok(())
        }
        Command::Marks {
            inputs,
            header_left,
            header_center,
            header_right,
            footer_left,
            footer_center,
            footer_right,
            size,
            margin,
            color,
            start,
            pages,
            watermark,
            watermark_size,
            watermark_color,
            watermark_opacity,
            watermark_angle,
            watermark_front,
            bates,
            bates_suffix,
            bates_digits,
            bates_start,
            remove,
            output_dir,
            out,
        } => {
            let args = tools::MarksArgs {
                header: [header_left, header_center, header_right],
                footer: [footer_left, footer_center, footer_right],
                size,
                margin,
                color,
                start,
                watermark,
                watermark_size,
                watermark_color,
                watermark_opacity,
                watermark_angle,
                watermark_front,
                bates_prefix: bates,
                bates_suffix,
                bates_digits,
                bates_start,
            };
            if inputs.len() > 1 {
                let Some(folder) = output_dir else {
                    return Err("with several files, give --output-dir for the marked copies".into());
                };
                if remove || pages.is_some() || out.output.is_some() || out.in_place {
                    return Err(
                        "with several files, only --output-dir is taken (no --remove, --pages or --output)"
                            .into(),
                    );
                }
                let mut marks = tools::page_marks(&args)?;
                if marks.bates.is_none() {
                    // A counter of zero digits would be refused; number pages instead.
                    marks.bates = Some(feuillet_core::Bates {
                        prefix: String::new(),
                        suffix: String::new(),
                        digits: 1,
                        start: 1,
                    });
                }
                return tools::bates_files(&engine, &inputs, &folder, marks, password.clone());
            }
            if output_dir.is_some() {
                return Err("--output-dir is for several files; give --output for one".into());
            }
            let input = &inputs[0];
            let target = out.require().target(input)?;
            let info = open_info(input)?;
            let doc = info.id;
            if remove {
                let n = engine.remove_page_marks(doc).map_err(fail)?.value;
                write(&engine, doc, &target)?;
                println!("Removed {n} {}; wrote {}", plural(n as usize, "mark"), target.display());
                return Ok(());
            }
            let mut marks = tools::page_marks(&args)?;
            tools::fill_file(&mut marks, input, info.metadata.title.as_deref());
            if let Some(spec) = pages {
                marks.pages = ranges::parse(&spec, info.page_count)?;
            }
            let n = engine.add_page_marks(doc, marks.clone()).map_err(fail)?.value;
            write(&engine, doc, &target)?;
            let bates = marks
                .bates
                .as_ref()
                .map(|b| format!(" ({} – {})", b.label(0), b.label(u64::from(n.max(1)) - 1)))
                .unwrap_or_default();
            println!("Marked {n} {}{bates}; wrote {}", plural(n as usize, "page"), target.display());
            Ok(())
        }
        Command::Protect {
            input,
            open_password,
            permissions_password,
            no_print,
            no_copy,
            no_changes,
            remove,
            out,
        } => {
            let mut stdin = std::io::stdin().lock();
            let protection = if remove {
                feuillet_core::Protection::Remove
            } else {
                let open_pw = tools::password_arg(open_password, &mut stdin)?;
                let perm_pw = tools::password_arg(permissions_password, &mut stdin)?;
                tools::protection(open_pw, perm_pw, no_print, no_copy, no_changes)?
            };
            let target = out.target(&input)?;
            let doc = open(&input)?;
            engine.set_protection(doc, protection.clone()).map_err(fail)?;
            write(&engine, doc, &target)?;
            match protection {
                feuillet_core::Protection::Remove => {
                    println!("Removed the protection; wrote {}", target.display())
                }
                feuillet_core::Protection::Set {
                    open_password,
                    allow_print,
                    allow_copy,
                    allow_changes,
                    ..
                } => {
                    let mut limits = Vec::new();
                    for (allowed, what) in
                        [(allow_print, "printing"), (allow_copy, "copying"), (allow_changes, "changes")]
                    {
                        if !allowed {
                            limits.push(what);
                        }
                    }
                    println!(
                        "Protected with AES-256{}{}; wrote {}",
                        if open_password.is_some() { ", a password to open it" } else { "" },
                        if limits.is_empty() { String::new() } else { format!(", no {}", limits.join(", ")) },
                        target.display()
                    );
                }
            }
            Ok(())
        }
        Command::Images { images, page, fill, margin, no_rotate, into, after, out } => {
            let layout = tools::image_layout(&page, fill, margin, no_rotate)?;
            let bytes = tools::read_images(&images)?;
            let n = images.len();
            match into {
                None => {
                    if after.is_some() || out.in_place {
                        return Err("--after and --in-place go with --into".into());
                    }
                    let Some(target) = out.output.clone() else {
                        return Err("give --output for the new PDF".into());
                    };
                    if target.exists() && !out.force {
                        return Err(format!("{} exists: use --force to replace it", target.display()));
                    }
                    let info = engine.images_to_pdf(bytes, layout).map_err(fail)?;
                    write(&engine, info.id, &target)?;
                    println!("Wrote {} ({n} {})", target.display(), plural(n, "page"));
                }
                Some(pdf) => {
                    let target = out.require().target(&pdf)?;
                    let doc = open(&pdf)?;
                    let count = engine.info(doc).map_err(fail)?.page_count;
                    let at = after.unwrap_or(count);
                    if at > count {
                        return Err(format!("{} has {count} pages", pdf.display()));
                    }
                    engine.insert_images(doc, at, bytes, layout).map_err(fail)?;
                    write(&engine, doc, &target)?;
                    println!("Added {n} {} after page {at}; wrote {}", plural(n, "image"), target.display());
                }
            }
            Ok(())
        }
    }
}

impl OptionalOutput {
    /// For commands that write unless told otherwise.
    fn require(self) -> Output {
        Output { output: self.output, in_place: self.in_place, force: self.force }
    }
}

impl Output {
    /// Where to write, refusing to replace a file unless asked.
    fn target(&self, input: &Path) -> std::result::Result<PathBuf, String> {
        if self.in_place {
            return Ok(input.to_path_buf());
        }
        let out = self.output.clone().ok_or("give --output, or --in-place to overwrite the input")?;
        if out.exists() && !self.force && !same_file(&out, input) {
            return Err(format!("{} exists: use --force to replace it", out.display()));
        }
        if same_file(&out, input) {
            return Ok(input.to_path_buf());
        }
        Ok(out)
    }
}

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Writes the document to `target`: saves it when that is its own file.
fn write(engine: &Engine, doc: DocId, target: &Path) -> Outcome {
    let own = engine.info(doc).map_err(message)?.path.is_some_and(|p| same_file(Path::new(&p), target));
    if own { engine.save(doc).map(drop) } else { engine.save_as(doc, target).map(drop) }
        .map_err(|e| format!("could not write {}: {}", target.display(), message(e)))
}

fn start(flag: Option<&Path>) -> std::result::Result<Engine, String> {
    let name = pdfium_library_name();
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = flag {
        candidates.push(p.to_path_buf());
    } else {
        if let Some(p) = std::env::var_os("FEUILLET_PDFIUM") {
            candidates.push(p.into());
        }
        if let Some(dir) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
            candidates.push(dir.join(&name));
            candidates.push(dir.join("../lib").join(&name));
            candidates.push(dir.join("../Frameworks").join(&name));
        }
        if cfg!(target_os = "macos") {
            candidates.push(Path::new("/Applications/Feuillet.app/Contents/Frameworks").join(&name));
        }
        // A build from the repository finds the copy fetched for development.
        candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/pdfium").join(&name));
    }
    let Some(lib) = candidates.iter().find(|p| p.is_file()) else {
        return Err(format!(
            "PDFium not found; looked for {}. Install Feuillet, run scripts/fetch-pdfium.sh, or give --pdfium PATH.",
            candidates.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        ));
    };
    Engine::start(lib).map_err(message)
}

pub(crate) fn message(e: Error) -> String {
    let s = e.to_string();
    s.strip_prefix("invalid request: ").map(str::to_string).unwrap_or(s)
}

pub(crate) fn plural(n: usize, word: &str) -> String {
    if n == 1 {
        word.to_string()
    } else if word.ends_with("ch") {
        format!("{word}es")
    } else {
        format!("{word}s")
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.0} KB", b as f64 / (1 << 10) as f64),
        b => format!("{b} bytes"),
    }
}
