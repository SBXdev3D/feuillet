//! Bates numbering: the {bates} token, and a counter running across files.

mod common;

use common::{PdfBuilder, TempDir, engine};
use feuillet_core::{Band, Bates, BatesJob, Error, PageMarks};

fn text_of(doc: feuillet_core::DocId, page: u32) -> String {
    engine().page_text(doc, page).unwrap().runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ")
}

fn bates_marks(start: u64) -> PageMarks {
    PageMarks {
        footer: Band { right: "{bates}".into(), ..Band::default() },
        bates: Some(Bates { prefix: "ABC".into(), suffix: "-X".into(), digits: 6, start }),
        ..PageMarks::default()
    }
}

#[test]
fn the_token_shows_a_padded_running_number() {
    assert_eq!(
        Bates { prefix: "ABC".into(), suffix: String::new(), digits: 6, start: 123 }.label(0),
        "ABC000123"
    );
    let doc = engine().open_bytes(PdfBuilder::new().pages(3, 300.0, 400.0).build(), None).unwrap().id;
    engine().add_page_marks(doc, bates_marks(41)).unwrap();
    assert!(text_of(doc, 0).contains("ABC000041-X"), "{}", text_of(doc, 0));
    assert!(text_of(doc, 2).contains("ABC000043-X"));

    // {bates} without a number, and bad numbers, are refused.
    let none = PageMarks { bates: None, ..bates_marks(1) };
    assert!(matches!(engine().add_page_marks(doc, none), Err(Error::InvalidRequest(_))));
    let digits = PageMarks { bates: Some(Bates { digits: 0, ..Bates::default() }), ..bates_marks(1) };
    assert!(matches!(engine().add_page_marks(doc, digits), Err(Error::InvalidRequest(_))));
    engine().close(doc).unwrap();
}

#[test]
fn the_counter_runs_across_files() {
    let dir = TempDir::new("bates");
    let inputs: Vec<_> = [2, 3, 1]
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            let path = dir.0.join(format!("in{i}.pdf"));
            std::fs::write(&path, PdfBuilder::new().pages(n, 300.0, 400.0).build()).unwrap();
            path
        })
        .collect();
    let out = dir.0.join("out");
    std::fs::create_dir(&out).unwrap();
    let jobs: Vec<BatesJob> = inputs
        .iter()
        .map(|p| BatesJob { input: p.clone(), output: out.join(p.file_name().unwrap()), password: None })
        .collect();
    let seen = std::sync::Mutex::new(Vec::new());
    let done =
        engine().bates_files(jobs.clone(), bates_marks(100), |i| seen.lock().unwrap().push(i)).unwrap();
    assert_eq!(*seen.lock().unwrap(), vec![0, 1, 2]);
    let ranges: Vec<(&str, &str, u32)> =
        done.iter().map(|d| (d.first.as_str(), d.last.as_str(), d.pages)).collect();
    assert_eq!(
        ranges,
        vec![
            ("ABC000100-X", "ABC000101-X", 2),
            ("ABC000102-X", "ABC000104-X", 3),
            ("ABC000105-X", "ABC000105-X", 1)
        ]
    );
    let second = engine().open(out.join("in1.pdf"), None).unwrap().id;
    assert!(text_of(second, 2).contains("ABC000104-X"));
    engine().close(second).unwrap();
    // The inputs are untouched, and existing outputs are never replaced.
    let first = engine().open(&inputs[0], None).unwrap().id;
    assert!(!text_of(first, 0).contains("ABC"));
    engine().close(first).unwrap();
    assert!(
        matches!(engine().bates_files(jobs, bates_marks(1), |_| {}), Err(Error::InvalidRequest(m)) if m.contains("already exists"))
    );
}
