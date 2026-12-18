mod common;

use std::sync::atomic::AtomicBool;

use common::{PdfBuilder, engine};
use feuillet_core::{ChangeKind, Comparison, DocId};

fn compare(old: Vec<u8>, new: Vec<u8>) -> Comparison {
    let e = engine();
    let a = e.open_bytes(old, None).unwrap().id;
    let b = e.open_bytes(new, None).unwrap().id;
    let r = run(a, b);
    e.close(a).unwrap();
    e.close(b).unwrap();
    r
}

fn run(a: DocId, b: DocId) -> Comparison {
    engine().compare(a, b, |_| {}, &AtomicBool::new(false)).unwrap()
}

fn letter(total: &str) -> Vec<u8> {
    PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 760.0, 14.0, "Dear customer,")
        .text(
            72.0,
            730.0,
            12.0,
            &format!("The total of your order is {total} euros, due within thirty days."),
        )
        .text(72.0, 700.0, 12.0, "Kind regards")
        .build()
}

#[test]
fn identical_documents_have_no_changes() {
    let r = compare(letter("120"), letter("120"));
    assert!(r.changes.is_empty(), "{:?}", r.changes);
    assert_eq!(r.pairs, [(0, 0)]);
}

#[test]
fn a_replaced_word_is_found_and_placed() {
    let r = compare(letter("120"), letter("1,450"));
    assert_eq!(r.changes.len(), 1, "{:?}", r.changes);
    let c = &r.changes[0];
    assert_eq!(c.kind, ChangeKind::Replaced);
    let (old, new) = (c.old.as_ref().unwrap(), c.new.as_ref().unwrap());
    assert_eq!((old.text.as_str(), new.text.as_str()), ("120", "1,450"));
    // On the second line: 842 - 730 = 112 points from the top, give or take
    // the glyphs' height.
    let a = old.areas[0].rect;
    assert!((100.0..115.0).contains(&a.y) && a.height < 16.0 && a.x > 150.0, "{a:?}");
    assert!(new.areas[0].rect.width > a.width, "the new number is longer");
}

#[test]
fn added_and_removed_text_and_pages() {
    let old = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 760.0, 12.0, "Chapter one begins here")
        .page(595.0, 842.0)
        .text(72.0, 760.0, 12.0, "Chapter two continues the story")
        .page(595.0, 842.0)
        .text(72.0, 760.0, 12.0, "An appendix nobody reads")
        .build();
    let new = PdfBuilder::new()
        .page(595.0, 842.0)
        .text(72.0, 760.0, 12.0, "Chapter one begins right here")
        .page(595.0, 842.0)
        .raw_content("q 0.2 0.4 0.8 rg 100 100 300 300 re f Q")
        .page(595.0, 842.0)
        .text(72.0, 760.0, 12.0, "Chapter two continues the story")
        .build();
    let r = compare(old, new);
    assert_eq!(r.pairs, [(0, 0), (1, 2)], "page two found again after the new page");
    let kinds: Vec<ChangeKind> = r.changes.iter().map(|c| c.kind).collect();
    assert_eq!(
        kinds,
        [ChangeKind::Inserted, ChangeKind::PageAdded, ChangeKind::PageRemoved],
        "{:?}",
        r.changes
    );
    assert_eq!(r.changes[0].new.as_ref().unwrap().text, "right");
    assert_eq!(r.changes[1].new.as_ref().unwrap().page, 1);
    let removed = r.changes[2].old.as_ref().unwrap();
    assert_eq!(removed.page, 2);
}

#[test]
fn a_drawing_change_is_a_visual_change() {
    let base = || PdfBuilder::new().page(595.0, 842.0).text(72.0, 760.0, 12.0, "Site plan, revision B");
    let old = base().raw_content("q 0 0 0 RG 2 w 100 300 m 400 300 l S Q").build();
    let new = base()
        .raw_content("q 0 0 0 RG 2 w 100 300 m 400 300 l S 0.9 0.1 0.1 rg 300 500 60 40 re f Q")
        .build();
    let r = compare(old, new);
    assert_eq!(r.changes.len(), 1, "{:?}", r.changes);
    let c = &r.changes[0];
    assert_eq!(c.kind, ChangeKind::Visual);
    let a = c.new.as_ref().unwrap().areas[0].rect;
    // The square is 300..360 across and 842-540..842-500 = 302..342 down.
    assert!(a.x <= 302.0 && a.x + a.width >= 358.0 && a.y <= 304.0 && a.y + a.height >= 340.0, "{a:?}");
    assert!(a.width < 90.0 && a.height < 70.0, "only around the square: {a:?}");
}

#[test]
fn a_text_change_is_not_also_a_visual_one() {
    let r = compare(letter("120"), letter("980"));
    assert!(r.changes.iter().all(|c| c.kind != ChangeKind::Visual), "{:?}", r.changes);
}

#[test]
fn cancelling_stops_the_comparison() {
    let e = engine();
    let a = e.open_bytes(letter("1"), None).unwrap().id;
    let b = e.open_bytes(letter("2"), None).unwrap().id;
    let err = e.compare(a, b, |_| {}, &AtomicBool::new(true)).unwrap_err();
    assert!(matches!(err, feuillet_core::Error::Cancelled), "{err:?}");
    let mut seen = Vec::new();
    let progress = std::sync::Mutex::new(&mut seen);
    e.compare(a, b, |p| progress.lock().unwrap().push((p.done, p.total)), &AtomicBool::new(false)).unwrap();
    assert_eq!(seen.last(), Some(&(3, 3)), "{seen:?}");
    e.close(a).unwrap();
    e.close(b).unwrap();
}
