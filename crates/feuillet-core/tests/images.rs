//! Pages from images: a new PDF, page sizes and fitting, camera orientation,
//! inserting into a document.

mod common;

use common::{PdfBuilder, engine, render_rgb};
use feuillet_core::{Error, Fit, ImageLayout, ImagePageSize};

const A4: ImagePageSize = ImagePageSize { width: 595.0, height: 842.0 };
const RED: [u8; 3] = [230, 20, 20];
const BLUE: [u8; 3] = [20, 20, 230];

/// `w`×`h` pixels, the left half red and the right half blue.
fn halves(w: u32, h: u32) -> image::RgbImage {
    image::RgbImage::from_fn(w, h, |x, _| image::Rgb(if x < w / 2 { RED } else { BLUE }))
}

fn png(img: &image::RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
    out
}

fn jpeg(img: &image::RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95).encode_image(img).unwrap();
    out
}

/// `jpeg` with an EXIF block saying how the camera was held (1 to 8).
fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    // TIFF, big-endian: one IFD entry, tag 0x0112 (Orientation), SHORT.
    let mut tiff = b"MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01".to_vec();
    tiff.extend_from_slice(&orientation.to_be_bytes());
    tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend_from_slice(&tiff);
    let mut out = jpeg[..2].to_vec();
    out.extend_from_slice(&[0xFF, 0xE1]);
    out.extend_from_slice(&((app1.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(&app1);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn layout(page: Option<ImagePageSize>, fit: Fit, margin: f32) -> ImageLayout {
    ImageLayout { page, auto_rotate: true, fit, margin }
}

fn sizes(doc: feuillet_core::DocId) -> Vec<(f32, f32)> {
    engine().info(doc).unwrap().pages.iter().map(|p| (p.width.round(), p.height.round())).collect()
}

/// The colour at (fx, fy), as fractions of the rendered page from its top left.
fn colour_at(img: &(u32, u32, Vec<u8>), fx: f32, fy: f32) -> [u8; 3] {
    let (w, h, rgb) = img;
    let (x, y) = (((*w as f32) * fx) as u32, ((*h as f32) * fy) as u32);
    let i = ((y * w + x) * 3) as usize;
    [rgb[i], rgb[i + 1], rgb[i + 2]]
}

fn is(c: [u8; 3], want: [u8; 3]) -> bool {
    c.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 40)
}

#[test]
fn a_new_pdf_takes_each_images_own_size() {
    let info = engine()
        .images_to_pdf(vec![png(&halves(300, 150)), jpeg(&halves(150, 600))], layout(None, Fit::Fit, 0.0))
        .unwrap();
    assert!(info.dirty && info.path.is_none(), "a new document is unsaved");
    // 150 pixels per inch: 300 px = 2 in = 144 pt.
    assert_eq!(sizes(info.id), vec![(144.0, 72.0), (72.0, 288.0)]);
    let page = render_rgb(info.id, 0, 1.0);
    assert!(is(colour_at(&page, 0.25, 0.5), RED) && is(colour_at(&page, 0.75, 0.5), BLUE));
    let page = render_rgb(info.id, 1, 1.0);
    assert!(is(colour_at(&page, 0.2, 0.5), RED) && is(colour_at(&page, 0.8, 0.5), BLUE));
    engine().close(info.id).unwrap();
}

#[test]
fn fixed_pages_turn_fit_and_fill() {
    let wide = png(&halves(400, 200));
    let fit = engine().images_to_pdf(vec![wide.clone()], layout(Some(A4), Fit::Fit, 36.0)).unwrap();
    assert_eq!(sizes(fit.id), vec![(842.0, 595.0)], "a wide image gets a landscape page");
    let page = render_rgb(fit.id, 0, 0.5);
    assert!(is(colour_at(&page, 0.3, 0.5), RED) && is(colour_at(&page, 0.7, 0.5), BLUE));
    // The image is 2:1 on a 1.41:1 page: white above and below it.
    assert!(is(colour_at(&page, 0.5, 0.05), [255, 255, 255]), "{:?}", colour_at(&page, 0.5, 0.05));

    let fill = engine().images_to_pdf(vec![wide], layout(Some(A4), Fit::Fill, 0.0)).unwrap();
    let page = render_rgb(fill.id, 0, 0.5);
    assert!(is(colour_at(&page, 0.3, 0.02), RED), "filled to the top edge");
    assert!(is(colour_at(&page, 0.02, 0.5), RED) && is(colour_at(&page, 0.98, 0.5), BLUE));
    engine().close(fit.id).unwrap();
    engine().close(fill.id).unwrap();
}

#[test]
fn camera_orientation_turns_jpegs_upright() {
    // Stored wide, red on the left; orientation 6 means "turn 90° clockwise",
    // so it shows tall with red on top.
    let turned = with_orientation(&jpeg(&halves(300, 150)), 6);
    let info = engine().images_to_pdf(vec![turned], layout(None, Fit::Fit, 0.0)).unwrap();
    assert_eq!(sizes(info.id), vec![(72.0, 144.0)]);
    let page = render_rgb(info.id, 0, 2.0);
    assert!(is(colour_at(&page, 0.5, 0.25), RED), "{:?}", colour_at(&page, 0.5, 0.25));
    assert!(is(colour_at(&page, 0.5, 0.75), BLUE), "{:?}", colour_at(&page, 0.5, 0.75));

    // Orientation 8 (90° anticlockwise): red at the bottom. 3 (180°): red on the right.
    for (o, (fx, fy)) in [(8u16, (0.5, 0.75)), (3, (0.75, 0.5))] {
        let info = engine()
            .images_to_pdf(vec![with_orientation(&jpeg(&halves(300, 150)), o)], layout(None, Fit::Fit, 0.0))
            .unwrap();
        let page = render_rgb(info.id, 0, 2.0);
        assert!(is(colour_at(&page, fx, fy), RED), "orientation {o}: {:?}", colour_at(&page, fx, fy));
        engine().close(info.id).unwrap();
    }
    engine().close(info.id).unwrap();
}

#[test]
fn images_insert_as_pages_and_undo() {
    let pdf = PdfBuilder::new().pages(2, 595.0, 842.0).build();
    let doc = engine().open_bytes(pdf, None).unwrap().id;
    let state = engine()
        .insert_images(
            doc,
            1,
            vec![png(&halves(200, 100)), png(&halves(100, 200))],
            layout(Some(A4), Fit::Fit, 18.0),
        )
        .unwrap();
    assert!(state.dirty);
    assert_eq!(sizes(doc), vec![(595.0, 842.0), (842.0, 595.0), (595.0, 842.0), (595.0, 842.0)]);
    engine().undo(doc).unwrap();
    assert_eq!(sizes(doc).len(), 2);
    engine().close(doc).unwrap();
}

#[test]
fn bad_images_change_nothing() {
    let pdf = PdfBuilder::new().pages(1, 595.0, 842.0).build();
    let doc = engine().open_bytes(pdf, None).unwrap().id;
    let err = engine().insert_images(
        doc,
        0,
        vec![png(&halves(10, 10)), b"not an image".to_vec()],
        layout(None, Fit::Fit, 0.0),
    );
    assert!(matches!(&err, Err(Error::InvalidRequest(m)) if m.starts_with("image 2:")), "{err:?}");
    assert!(matches!(
        engine().insert_images(doc, 5, vec![png(&halves(10, 10))], layout(None, Fit::Fit, 0.0)),
        Err(Error::PageOutOfRange { .. })
    ));
    assert!(matches!(
        engine().images_to_pdf(vec![], layout(None, Fit::Fit, 0.0)),
        Err(Error::InvalidRequest(_))
    ));
    assert!(matches!(
        engine().images_to_pdf(vec![png(&halves(10, 10))], layout(Some(A4), Fit::Fit, 400.0)),
        Err(Error::InvalidRequest(_))
    ));
    assert_eq!(sizes(doc).len(), 1);
    assert!(!engine().doc_state(doc).unwrap().dirty);
    engine().close(doc).unwrap();
}
