//! Measurements: saved as annotations with their value, drawn on the page,
//! moved, and scales read from a page's viewports.

mod common;

use common::{PdfBuilder, engine, render_rgb};
use feuillet_core::{AnnotEdit, AnnotSpec, Color, MeasureMode, Point, Scale};

const RED: Color = Color { r: 220, g: 30, b: 30 };

fn spec(mode: MeasureMode, points: &[(f32, f32)], scale: Scale) -> AnnotSpec {
    AnnotSpec::Measure {
        mode,
        points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
        scale,
        color: RED,
        width: 1.5,
        comma: false,
        value: 0.0,
        label: String::new(),
        rotation: None,
    }
}

fn feet() -> Scale {
    // 1 inch on paper = 10 ft.
    Scale { factor: 10.0 / 72.0, unit: "ft".into() }
}

#[test]
fn measurements_are_annotations_with_their_value() {
    let doc = engine().open_bytes(PdfBuilder::new().pages(1, 612.0, 792.0).build(), None).unwrap().id;
    // 144 pt = 2 in = 20 ft.
    engine()
        .add_annotation(doc, 0, spec(MeasureMode::Distance, &[(100.0, 400.0), (244.0, 400.0)], feet()))
        .unwrap();
    // 72 × 72 pt square = 10 × 10 ft.
    engine()
        .add_annotation(
            doc,
            0,
            spec(
                MeasureMode::Area,
                &[(300.0, 100.0), (372.0, 100.0), (372.0, 172.0), (300.0, 172.0)],
                feet(),
            ),
        )
        .unwrap();
    engine()
        .add_annotation(
            doc,
            0,
            spec(MeasureMode::Perimeter, &[(100.0, 600.0), (172.0, 600.0), (172.0, 672.0)], feet()),
        )
        .unwrap();
    let list = engine().annotations(doc, 0).unwrap().annotations;
    let got: Vec<(&str, String, String)> = list
        .iter()
        .map(|a| {
            let Some(AnnotSpec::Measure { label, .. }) = &a.spec else { panic!("{a:?}") };
            (a.kind, label.clone(), a.contents.clone().unwrap_or_default())
        })
        .collect();
    assert_eq!(
        got,
        vec![
            ("measure", "20.00 ft".into(), "20.00 ft".into()),
            ("measure", "100.0 ft²".into(), "100.0 ft²".into()),
            ("measure", "20.00 ft".into(), "20.00 ft".into()),
        ]
    );
    // The line is drawn, red, along its length (away from the label).
    let img = render_rgb(doc, 0, 1.0);
    let red_at = |x: u32, y: f32| {
        let (w, h, rgb) = &img;
        let y = (*h as f32 - y) as u32;
        (y.saturating_sub(2)..=y + 2).any(|y| {
            let i = ((y * w + x) * 3) as usize;
            rgb[i] > 150 && rgb[i + 1] < 100
        })
    };
    assert!(red_at(110, 400.0) && red_at(235, 400.0), "the distance line is drawn");
    assert!(!red_at(110, 420.0));

    // Moving it keeps the value and moves the points.
    let a = list[0].index;
    engine().update_annotation(doc, 0, a, AnnotEdit::Move { dx: 0.0, dy: -100.0 }).unwrap();
    let moved = engine().annotations(doc, 0).unwrap().annotations;
    let m = moved
        .iter()
        .find(|a| a.contents.as_deref() == Some("20.00 ft") && a.rect.top < 320.0)
        .expect("moved measurement");
    let Some(AnnotSpec::Measure { points, .. }) = &m.spec else { panic!() };
    assert_eq!(points[0], Point { x: 100.0, y: 300.0 });
    engine().close(doc).unwrap();
}

#[test]
fn bad_measurements_are_refused() {
    let doc = engine().open_bytes(PdfBuilder::new().pages(1, 612.0, 792.0).build(), None).unwrap().id;
    for bad in [
        spec(MeasureMode::Area, &[(0.0, 0.0), (10.0, 0.0)], feet()),
        spec(MeasureMode::Distance, &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0)], feet()),
        spec(MeasureMode::Distance, &[(0.0, 0.0), (10.0, 0.0)], Scale { factor: -1.0, unit: "m".into() }),
        spec(MeasureMode::Distance, &[(0.0, 0.0), (10.0, 0.0)], Scale { factor: 1.0, unit: "".into() }),
    ] {
        assert!(engine().add_annotation(doc, 0, bad).is_err());
    }
    assert!(engine().annotations(doc, 0).unwrap().annotations.is_empty());
    engine().close(doc).unwrap();
}

#[test]
fn scales_come_from_the_page_viewports() {
    use lopdf::{Object, dictionary};
    let mut low = lopdf::Document::load_mem(&PdfBuilder::new().pages(1, 612.0, 792.0).build()).unwrap();
    let page = *low.get_pages().get(&1).unwrap();
    let measure = dictionary! {
        "Type" => "Measure",
        "Subtype" => "RL",
        "R" => Object::string_literal("1 in = 10 ft"),
        "X" => vec![Object::Dictionary(dictionary! { "U" => Object::string_literal("ft"), "C" => 0.138_888_9 })],
        "D" => vec![Object::Dictionary(dictionary! { "U" => Object::string_literal("ft"), "C" => 1 })],
        "A" => vec![Object::Dictionary(dictionary! { "U" => Object::string_literal("sq ft"), "C" => 1 })],
    };
    let small = dictionary! { "Type" => "Viewport", "BBox" => vec![0.into(), 0.into(), 100.into(), 100.into()],
    "Measure" => Object::Dictionary(dictionary! { "Subtype" => "RL", "X" => vec![Object::Dictionary(dictionary! { "U" => Object::string_literal("m"), "C" => 0.01 })] }) };
    let big = dictionary! { "Type" => "Viewport", "Name" => Object::string_literal("Plan"),
    "BBox" => vec![36.into(), 36.into(), 576.into(), 756.into()], "Measure" => Object::Dictionary(measure) };
    low.get_dictionary_mut(page).unwrap().set("VP", vec![Object::Dictionary(small), Object::Dictionary(big)]);
    let mut bytes = Vec::new();
    low.save_to(&mut bytes).unwrap();

    let doc = engine().open_bytes(bytes, None).unwrap().id;
    let scales = engine().page_scales(doc, 0).unwrap();
    assert_eq!(scales.len(), 2);
    assert_eq!(scales[0].ratio.as_deref(), Some("1 in = 10 ft"));
    assert_eq!(scales[0].name.as_deref(), Some("Plan"));
    assert_eq!(scales[0].scale.unit, "ft");
    assert!((scales[0].scale.factor - 0.138_888_9).abs() < 1e-6);
    assert_eq!((scales[1].scale.unit.as_str(), scales[1].rect.right), ("m", 100.0));
    engine().close(doc).unwrap();

    let plain = engine().open_bytes(PdfBuilder::new().pages(1, 612.0, 792.0).build(), None).unwrap().id;
    assert!(engine().page_scales(plain, 0).unwrap().is_empty());
    engine().close(plain).unwrap();
}

#[test]
fn labels_in_other_scripts_use_a_font_that_has_them() {
    // The same distance, labelled in feet and in a Japanese unit. The label's
    // white card breaks the line; with a font that has the characters, the
    // Japanese label's card is the wider one.
    let card = |unit: &str| {
        let doc = engine().open_bytes(PdfBuilder::new().pages(1, 612.0, 792.0).build(), None).unwrap().id;
        let scale = Scale { factor: 10.0 / 72.0, unit: unit.into() };
        let added = engine().add_annotation(
            doc,
            0,
            spec(MeasureMode::Distance, &[(100.0, 400.0), (500.0, 400.0)], scale),
        );
        let added = match added {
            Ok(_) => true,
            Err(feuillet_core::Error::InvalidRequest(m)) => {
                eprintln!("skipped: {m}");
                false
            }
            Err(err) => panic!("{err}"),
        };
        let (w, _, rgb) = render_rgb(doc, 0, 1.0);
        engine().close(doc).unwrap();
        added.then(|| {
            let y = 792 - 400;
            (110..490)
                .filter(|&x| {
                    rgb[((y * w + x) * 3) as usize] > 200 && rgb[((y * w + x) * 3 + 1) as usize] > 200
                })
                .count()
        })
    };
    let (Some(feet), Some(japanese)) = (card("ft"), card("メートル")) else { return };
    assert!(feet > 5 && japanese > feet + 15, "feet {feet}, japanese {japanese}");
}
