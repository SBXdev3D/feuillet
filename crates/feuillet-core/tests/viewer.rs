//! Rendering, text and search: what the viewer needs.

mod common;

use std::collections::HashSet;
use std::sync::Arc;

use common::{PdfBuilder, engine};
use feuillet_core::{DocId, Error, RenderRequest, SearchOptions, TILE_SIZE, Tile};

const A4: (f32, f32) = (595.0, 842.0);

fn req(doc: DocId, page: u32, scale: f32) -> RenderRequest {
    RenderRequest { doc, page, rev: 0, scale, tile: None, preview: false, colors: Default::default() }
}

/// Decodes a tile to (width, height, RGB bytes).
fn decode(tile: &Tile) -> (u32, u32, Vec<u8>) {
    let decoder = png::Decoder::new(std::io::Cursor::new(tile.png.as_slice()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn dark_pixels(rgb: &[u8]) -> usize {
    rgb.chunks_exact(3).filter(|p| p.iter().all(|&c| c < 128)).count()
}

fn text_doc() -> DocId {
    let pdf = PdfBuilder::new()
        .page(A4.0, A4.1)
        .text(72.0, 770.0, 24.0, "Hello Feuillet")
        .text(72.0, 700.0, 12.0, "The quick brown fox jumps over the lazy dog.")
        .page(A4.0, A4.1)
        .text(72.0, 770.0, 12.0, "Second page says hello again, HELLO.")
        .rotated_page(A4.0, A4.1, 90)
        .text(72.0, 770.0, 12.0, "Sideways hello")
        .build();
    engine().open_bytes(pdf, None).unwrap().id
}

#[test]
fn renders_whole_pages_as_png() {
    let doc = text_doc();
    let tile = engine().render(&req(doc, 0, 1.0)).unwrap();
    let (w, h, rgb) = decode(&tile);
    assert_eq!((w, h), (595, 842));
    assert_eq!((tile.width, tile.height), (595, 842));
    // Background is white, and the text drew something dark near the top.
    assert_eq!(&rgb[..3], &[255, 255, 255]);
    let top_band = &rgb[..(w * 120 * 3) as usize];
    assert!(dark_pixels(top_band) > 50, "expected text in the top band");

    let blank = engine().render(&req(doc, 0, 0.5)).unwrap();
    assert_eq!((blank.width, blank.height), (298, 421));
    engine().close(doc).unwrap();
}

#[test]
fn rotated_pages_render_in_display_orientation() {
    let doc = text_doc();
    let tile = engine().render(&req(doc, 2, 1.0)).unwrap();
    assert_eq!((tile.width, tile.height), (842, 595));
    engine().close(doc).unwrap();
}

#[test]
fn tiles_match_the_whole_page() {
    let doc = text_doc();
    let scale = 2.0;
    let full = engine().render(&req(doc, 0, scale)).unwrap();
    let (fw, fh, full_rgb) = decode(&full);
    assert_eq!((fw, fh), (1190, 1684));

    // Edge tile is clipped to the page.
    let edge = engine().render(&RenderRequest { tile: Some((2, 3)), ..req(doc, 0, scale) }).unwrap();
    assert_eq!((edge.width, edge.height), (1190 - 2 * TILE_SIZE, 1684 - 3 * TILE_SIZE));

    // Tile (0, 0) holds the title text; compare it with the same region of the page.
    let tile = engine().render(&RenderRequest { tile: Some((0, 0)), ..req(doc, 0, scale) }).unwrap();
    let (tw, th, tile_rgb) = decode(&tile);
    assert_eq!((tw, th), (TILE_SIZE, TILE_SIZE));
    let mut diff = 0u64;
    for y in 0..th {
        for x in 0..tw {
            for c in 0..3 {
                let a = tile_rgb[((y * tw + x) * 3 + c) as usize];
                let b = full_rgb[((y * fw + x) * 3 + c) as usize];
                diff += u64::from(a.abs_diff(b));
            }
        }
    }
    assert!(dark_pixels(&tile_rgb) > 50, "tile should contain the title");
    let mean = diff as f64 / f64::from(tw * th * 3);
    assert!(mean < 1.0, "tile differs from the page region (mean diff {mean})");

    let err = engine().render(&RenderRequest { tile: Some((3, 0)), ..req(doc, 0, scale) }).unwrap_err();
    assert!(matches!(err, Error::InvalidRequest(_)), "{err:?}");
    engine().close(doc).unwrap();
}

#[test]
fn repeated_requests_hit_the_cache() {
    let doc = text_doc();
    let a = engine().render(&req(doc, 1, 1.25)).unwrap();
    let b = engine().render(&req(doc, 1, 1.2501)).unwrap();
    assert!(Arc::ptr_eq(&a, &b), "nearly equal scales share a cache entry");
    let c = engine().render(&RenderRequest { rev: 1, ..req(doc, 1, 1.25) }).unwrap();
    assert!(!Arc::ptr_eq(&a, &c), "a new revision renders again");
    engine().close(doc).unwrap();
}

#[test]
fn bad_requests_are_rejected() {
    let doc = text_doc();
    assert!(matches!(engine().render(&req(doc, 9, 1.0)), Err(Error::PageOutOfRange { page: 9, count: 3 })));
    assert!(matches!(engine().render(&req(doc, 0, 0.0)), Err(Error::InvalidRequest(_))));
    assert!(matches!(engine().render(&req(doc, 0, f32::NAN)), Err(Error::InvalidRequest(_))));
    engine().close(doc).unwrap();
    assert!(matches!(engine().render(&req(doc, 0, 1.0)), Err(Error::UnknownDocument(_))));
}

#[test]
fn renders_for_pages_no_longer_shown_are_cancelled() {
    let doc = text_doc();
    engine().set_wanted_pages(doc, Some(HashSet::from([0])));
    assert!(matches!(engine().render(&req(doc, 1, 1.0)), Err(Error::Cancelled)));
    assert!(engine().render(&req(doc, 0, 1.0)).is_ok());
    engine().set_wanted_pages(doc, None);
    assert!(engine().render(&req(doc, 1, 1.0)).is_ok());
    engine().close(doc).unwrap();
}

#[test]
fn scrolling_away_drops_queued_renders() {
    let pdf = PdfBuilder::new().pages(120, A4.0, A4.1).build();
    let doc = engine().open_bytes(pdf, None).unwrap().id;
    let handles: Vec<_> = (0..120)
        .map(|page| std::thread::spawn(move || engine().render(&req(doc, page, 3.0)).map(|_| ())))
        .collect();
    std::thread::sleep(std::time::Duration::from_millis(30));
    engine().set_wanted_pages(doc, Some(HashSet::new()));

    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let cancelled = results.iter().filter(|r| matches!(r, Err(Error::Cancelled))).count();
    assert!(results.iter().all(|r| r.is_ok() || matches!(r, Err(Error::Cancelled))));
    assert!(cancelled > 0, "some queued renders should have been dropped");
    engine().close(doc).unwrap();
}

#[test]
fn page_text_has_runs_with_positions() {
    let doc = text_doc();
    let text = engine().page_text(doc, 0).unwrap();
    assert_eq!(text.page, 0);
    assert_eq!((text.geometry.width, text.geometry.height, text.geometry.rotation), (A4.0, A4.1, 0));

    let all: Vec<&str> = text.runs.iter().map(|r| r.text.as_str()).collect();
    let title =
        text.runs.iter().find(|r| r.text.contains("Hello Feuillet")).unwrap_or_else(|| panic!("{all:?}"));
    // Baseline at y=770, 24 pt: the box sits around it.
    assert!((title.rect.left - 72.0).abs() < 3.0, "{:?}", title.rect);
    assert!(title.rect.bottom > 760.0 && title.rect.top < 795.0, "{:?}", title.rect);
    assert!(all.iter().any(|t| t.contains("quick brown fox")));

    let view = text.geometry.rect_to_view(&title.rect);
    assert!(view.y > 45.0 && view.y < 85.0, "{view:?}");

    let sideways = engine().page_text(doc, 2).unwrap();
    assert_eq!(sideways.geometry.rotation, 90);
    assert_eq!((sideways.geometry.width, sideways.geometry.height), (A4.1, A4.0));
    engine().close(doc).unwrap();
}

#[test]
fn page_words_come_in_reading_order_with_boxes() {
    let doc = text_doc();
    let words = engine().page_words(doc, 0).unwrap();
    let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(
        text,
        ["Hello", "Feuillet", "The", "quick", "brown", "fox", "jumps", "over", "the", "lazy", "dog."]
    );
    // View space: top-left origin, so the title is near the top and words
    // on one line run left to right.
    let (hello, feuillet, the) = (words[0].rect, words[1].rect, words[2].rect);
    assert!(hello.y > 45.0 && hello.y < 85.0, "{hello:?}");
    assert!(feuillet.x > hello.x + hello.width - 1.0, "{hello:?} {feuillet:?}");
    assert!(the.y > hello.y + 50.0, "{the:?}");
    assert!(words.iter().all(|w| w.rect.width > 0.0 && w.rect.height > 0.0));

    // On a turned page the boxes are in the turned page's space.
    let sideways = engine().page_words(doc, 2).unwrap();
    assert_eq!(sideways.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["Sideways", "hello"]);
    let r = sideways[0].rect;
    assert!(r.height > r.width, "a turned word stands upright: {r:?}");
    assert!(r.x + r.width <= A4.1 && r.y + r.height <= A4.0, "{r:?}");
    engine().close(doc).unwrap();
}

#[test]
fn search_finds_matches_across_pages() {
    let doc = text_doc();
    let results = engine().search(doc, "hello", SearchOptions::default()).unwrap();
    let pages: Vec<u32> = results.hits.iter().map(|h| h.page).collect();
    assert_eq!(pages, vec![0, 1, 1, 2], "case-insensitive by default");
    assert!(!results.truncated);
    assert_eq!(results.pages.keys().copied().collect::<Vec<_>>(), vec![0, 1, 2]);
    assert_eq!(results.pages[&2].rotation, 90);
    let first = &results.hits[0].rects[0];
    assert!(first.left >= 70.0 && first.right > first.left);

    let exact = engine().search(doc, "HELLO", SearchOptions { match_case: true, whole_word: false }).unwrap();
    assert_eq!(exact.hits.len(), 1);

    let word = engine().search(doc, "fox", SearchOptions { match_case: false, whole_word: true }).unwrap();
    assert_eq!(word.hits.len(), 1);
    let part = engine().search(doc, "fo", SearchOptions { match_case: false, whole_word: true }).unwrap();
    assert_eq!(part.hits.len(), 0);

    assert!(engine().search(doc, "   ", SearchOptions::default()).unwrap().hits.is_empty());
    engine().close(doc).unwrap();
}

#[test]
fn search_stops_at_the_hit_limit() {
    let mut builder = PdfBuilder::new().page(A4.0, A4.1);
    let line = "na ".repeat(40);
    for i in 0..30 {
        builder = builder.text(20.0, 820.0 - i as f32 * 26.0, 8.0, &line);
    }
    let doc =
        engine().open_bytes(builder.page(A4.0, A4.1).text(20.0, 800.0, 8.0, "na").build(), None).unwrap().id;
    let results = engine().search(doc, "na", SearchOptions::default()).unwrap();
    assert_eq!(results.hits.len(), feuillet_core::MAX_HITS);
    assert!(results.truncated);
    engine().close(doc).unwrap();
}

#[test]
fn dark_and_sepia_pages_recolour_text_and_keep_images() {
    use feuillet_core::PageColors;
    // Black text on the left, a red inline image on the right.
    let pdf = common::PdfBuilder::new()
        .page(300.0, 200.0)
        .raw_content("q 100 0 0 100 180 50 cm BI /W 2 /H 2 /CS /RGB /BPC 8 /F /AHx ID FF0000FF0000FF0000FF0000> EI Q\n")
        .text(20.0, 100.0, 28.0, "Dark")
        .build();
    let doc = engine().open_bytes(pdf, None).unwrap().id;
    let draw = |colors| {
        let tile = engine().render(&RenderRequest { colors, ..req(doc, 0, 1.0) }).unwrap();
        let img = image::load_from_memory(&tile.png).unwrap().to_rgb8();
        let at = |x: u32, y: u32| img.get_pixel(x, y).0;
        // Brightest pixel where the text is (view y = 200 - pdf y).
        let text =
            (20..110).flat_map(|x| (75..105).map(move |y| (x, y))).map(|(x, y)| at(x, y)[1]).max().unwrap();
        let darkest =
            (20..110).flat_map(|x| (75..105).map(move |y| (x, y))).map(|(x, y)| at(x, y)[1]).min().unwrap();
        (at(5, 5), at(230, 100), text, darkest)
    };

    let (blank, image, _, darkest) = draw(PageColors::Normal);
    assert_eq!(blank, [255, 255, 255]);
    assert!(image[0] > 200 && image[1] < 60, "red image: {image:?}");
    assert!(darkest < 80, "black text");

    let (blank, image, text, _) = draw(PageColors::Dark);
    assert_eq!(blank, [0x1E, 0x1E, 0x1E], "dark background");
    assert!(text > 180, "text drawn light: {text}");
    assert!(image[0] > 200 && image[1] < 60, "image keeps its colours: {image:?}");

    let (blank, image, _, darkest) = draw(PageColors::Sepia);
    assert_eq!(blank, [0xF4, 0xEC, 0xD8], "sepia background");
    assert!(darkest < 0x80, "text in sepia brown");
    assert!(image[0] > 200 && image[1] < 60, "image keeps its colours: {image:?}");

    engine().close(doc).unwrap();
}
