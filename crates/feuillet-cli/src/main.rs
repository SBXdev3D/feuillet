//! `feuillet-cli`: merge, split, rotate, redact, flatten and more, from the
//! command line, with the same engine as the Feuillet app.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use feuillet_core::{Compress, DocId, Engine, Error, PageAreas, Sought, pdfium_library_name};

mod ranges;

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

type Outcome = std::result::Result<(), String>;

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
    }
}

impl Output {
    /// Where to write, refusing to replace a file unless asked.
    fn target(&self, input: &Path) -> std::result::Result<PathBuf, String> {
        if self.in_place {
            return Ok(input.to_path_buf());
        }
        let out = self.output.clone().expect("clap requires --output or --in-place");
        if out.exists() && !self.force && !same_file(&out, input) {
            return Err(format!("{} exists: use --force to replace it", out.display()));
        }
        if same_file(&out, input) {
            return Ok(input.to_path_buf());
        }
        Ok(out)
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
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

fn message(e: Error) -> String {
    let s = e.to_string();
    s.strip_prefix("invalid request: ").map(str::to_string).unwrap_or(s)
}

fn plural(n: usize, word: &str) -> String {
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
