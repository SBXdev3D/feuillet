//! Cropping pages: margins, trimming white borders, resetting, and undo.

mod common;

use common::{PdfBuilder, engine};
use feuillet_core::{Crop, Error};

const A4: (f32, f32) = (595.0, 842.0);

/// Three pages, each with a dark box from (100, 200) to (300, 500), the
/// second turned a quarter.
fn boxed() -> Vec<u8> {
    let ink = "0 g 100 200 200 300 re f";
    PdfBuilder::new()
        .page(A4.0, A4.1)
        .raw_content(ink)
        .rotated_page(A4.0, A4.1, 90)
        .raw_content(ink)
        .page(A4.0, A4.1)
        .raw_content(ink)
        .page(A4.0, A4.1)
        .build()
}

fn size(doc: feuillet_core::DocId, page: usize) -> (f32, f32) {
    let info = engine().info(doc).unwrap();
    (info.pages[page].width, info.pages[page].height)
}

#[test]
fn margins_crop_the_chosen_pages_and_undo() {
    let doc = engine().open_bytes(boxed(), None).unwrap().id;
    let state = engine()
        .crop_pages(doc, vec![0, 2], Crop::Margins { left: 50.0, bottom: 40.0, right: 45.0, top: 2.0 })
        .unwrap();
    assert!(state.dirty && state.changed.is_none(), "page sizes changed: {state:?}");
    assert_eq!(size(doc, 0), (500.0, 800.0));
    assert_eq!(size(doc, 2), (500.0, 800.0));
    assert_eq!(size(doc, 1), (A4.1, A4.0), "page 2 untouched");
    let crop = engine().page_geometry(doc, 0).unwrap().crop;
    assert_eq!((crop.left, crop.bottom, crop.right, crop.top), (50.0, 40.0, 550.0, 840.0));

    // Margins count from the full page, so cropping again replaces the crop.
    engine()
        .crop_pages(doc, vec![0], Crop::Margins { left: 10.0, bottom: 0.0, right: 0.0, top: 0.0 })
        .unwrap();
    assert_eq!(size(doc, 0), (585.0, A4.1));
    engine().undo(doc).unwrap();
    engine().undo(doc).unwrap();
    assert_eq!(size(doc, 0), A4);
    engine().close(doc).unwrap();
}

#[test]
fn trim_finds_the_content_on_each_page() {
    let doc = engine().open_bytes(boxed(), None).unwrap().id;
    let found = engine().content_box(doc, 0).unwrap().unwrap();
    let near = |a: f32, b: f32| (a - b).abs() <= 3.0;
    assert!(
        near(found.left, 100.0)
            && near(found.bottom, 200.0)
            && near(found.right, 300.0)
            && near(found.top, 500.0),
        "{found:?}"
    );
    assert_eq!(engine().content_box(doc, 3).unwrap(), None, "a blank page has no content");

    engine().crop_pages(doc, vec![0, 1, 2, 3], Crop::Trim { padding: 10.0 }).unwrap();
    let (w, h) = size(doc, 0);
    assert!(near(w, 220.0) && near(h, 320.0), "{w}×{h}");
    // The turned page is trimmed the same way, shown turned.
    let (w, h) = size(doc, 1);
    assert!(near(w, 320.0) && near(h, 220.0), "{w}×{h}");
    assert_eq!(size(doc, 3), A4, "the blank page is left alone");

    engine().crop_pages(doc, vec![0, 1, 2], Crop::Reset).unwrap();
    assert_eq!(size(doc, 0), A4);
    assert_eq!(size(doc, 1), (A4.1, A4.0));
    engine().close(doc).unwrap();
}

#[test]
fn bad_crops_change_nothing() {
    let doc = engine().open_bytes(boxed(), None).unwrap().id;
    let too_much = Crop::Margins { left: 300.0, bottom: 0.0, right: 290.0, top: 0.0 };
    assert!(matches!(engine().crop_pages(doc, vec![0, 1], too_much), Err(Error::InvalidRequest(_))));
    let negative = Crop::Margins { left: -1.0, bottom: 0.0, right: 0.0, top: 0.0 };
    assert!(matches!(engine().crop_pages(doc, vec![0], negative), Err(Error::InvalidRequest(_))));
    assert!(matches!(engine().crop_pages(doc, vec![9], Crop::Reset), Err(Error::PageOutOfRange { .. })));
    assert!(!engine().doc_state(doc).unwrap().dirty);
    assert_eq!(size(doc, 0), A4);
    engine().close(doc).unwrap();
}
