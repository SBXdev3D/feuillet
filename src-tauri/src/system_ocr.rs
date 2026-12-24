//! Text recognition through the operating system's own engine, for the
//! scripts Feuillet's downloaded models don't read: Vision on macOS reads
//! Chinese, Japanese, Korean, Cyrillic, Arabic and more, with nothing to
//! download. Elsewhere there is no system engine yet, so [`languages`] is
//! empty and the downloaded Latin models are the only choice.

use feuillet_core::{OcrImage, OcrWord};

/// The languages the system can read, as BCP 47 tags (`zh-Hans`, `ru-RU`…);
/// empty when there is no system engine.
pub fn languages() -> Vec<String> {
    imp::languages()
}

/// The words in `image`, read as `language` (one of [`languages`]).
pub fn recognize(image: &OcrImage, language: &str) -> Result<Vec<OcrWord>, String> {
    imp::recognize(image, language)
}

/// Splits a recognized line into the words laid over the page: runs between
/// spaces, with each Chinese or Japanese character on its own, since those
/// scripts don't put spaces between words. Each word comes with its range in
/// UTF-16 code units, as the system engines count.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn words(line: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut start = 0;
    let mut at = 0;
    let flush = |word: &mut String, start: usize, at: usize, out: &mut Vec<_>| {
        if !word.is_empty() {
            out.push((std::mem::take(word), start, at - start));
        }
    };
    for c in line.chars() {
        let len = c.len_utf16();
        if c.is_whitespace() {
            flush(&mut word, start, at, &mut out);
        } else if stands_alone(c) {
            flush(&mut word, start, at, &mut out);
            out.push((c.to_string(), at, len));
        } else {
            if word.is_empty() {
                start = at;
            }
            word.push(c);
        }
        at += len;
    }
    flush(&mut word, start, at, &mut out);
    out
}

/// Characters that are words of their own for selection: Han, kana, and
/// full-width punctuation.
fn stands_alone(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x30FF       // CJK punctuation, hiragana, katakana
        | 0x3400..=0x4DBF     // Han extension A
        | 0x4E00..=0x9FFF     // Han
        | 0xF900..=0xFAFF     // Han compatibility
        | 0xFF00..=0xFF60     // full-width forms
        | 0x20000..=0x2FFFF) // Han extensions B and later
}

#[cfg(target_os = "macos")]
mod imp {
    use feuillet_core::{OcrImage, OcrWord, ViewRect};
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::{AnyThread, msg_send};
    use objc2_core_foundation::CGRect;
    use objc2_foundation::{NSArray, NSData, NSDictionary, NSError, NSRange, NSString};
    use objc2_vision::{
        VNImageRequestHandler, VNRecognizeTextRequest, VNRectangleObservation, VNRequest,
        VNRequestTextRecognitionLevel,
    };

    fn request() -> Retained<VNRecognizeTextRequest> {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request
    }

    pub fn languages() -> Vec<String> {
        autoreleasepool(|_| match unsafe { request().supportedRecognitionLanguagesAndReturnError() } {
            Ok(list) => list.iter().map(|tag| tag.to_string()).collect(),
            Err(_) => Vec::new(),
        })
    }

    pub fn recognize(image: &OcrImage, language: &str) -> Result<Vec<OcrWord>, String> {
        let png = super::png(image)?;
        autoreleasepool(|_| {
            let data = NSData::with_bytes(&png);
            let handler = VNImageRequestHandler::initWithData_options(
                VNImageRequestHandler::alloc(),
                &data,
                &NSDictionary::new(),
            );
            let request = request();
            request.setUsesLanguageCorrection(true);
            // Documents in other scripts often quote English too; the order
            // gives the chosen language the first say.
            let mut tags = vec![NSString::from_str(language)];
            if !language.starts_with("en") {
                tags.push(NSString::from_str("en-US"));
            }
            request.setRecognitionLanguages(&NSArray::from_retained_slice(&tags));
            let as_request: &VNRequest = &request;
            handler
                .performRequests_error(&NSArray::from_slice(&[as_request]))
                .map_err(|e| format!("text recognition failed: {}", e.localizedDescription()))?;
            let Some(lines) = request.results() else {
                return Ok(Vec::new());
            };
            let (w, h, s) = (f64::from(image.width), f64::from(image.height), f64::from(image.scale));
            let mut out = Vec::new();
            for line in lines.iter() {
                let Some(best) = line.topCandidates(1).firstObject() else { continue };
                for (text, start, len) in super::words(&best.string().to_string()) {
                    // Not in the generated bindings: -boundingBoxForRange:error:.
                    let found: Result<Retained<VNRectangleObservation>, Retained<NSError>> =
                        unsafe { msg_send![&*best, boundingBoxForRange: NSRange::new(start, len), error: _] };
                    let Ok(found) = found else { continue };
                    let r: CGRect = unsafe { found.boundingBox() };
                    // Normalized, with the origin at the bottom-left.
                    out.push(OcrWord {
                        text,
                        rect: ViewRect {
                            x: (r.origin.x * w / s) as f32,
                            y: ((1.0 - r.origin.y - r.size.height) * h / s) as f32,
                            width: ((r.size.width * w).max(1.0) / s) as f32,
                            height: ((r.size.height * h).max(1.0) / s) as f32,
                        },
                    });
                }
            }
            Ok(out)
        })
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use feuillet_core::{OcrImage, OcrWord};

    pub fn languages() -> Vec<String> {
        Vec::new()
    }

    pub fn recognize(_: &OcrImage, _: &str) -> Result<Vec<OcrWord>, String> {
        Err("this system has no text recognition engine of its own".into())
    }
}

/// The page image as a PNG, which every system engine takes.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn png(image: &OcrImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, image.width, image.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&image.rgb).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::words;

    fn texts(line: &str) -> Vec<String> {
        words(line).into_iter().map(|w| w.0).collect()
    }

    #[test]
    fn words_split_at_spaces_and_around_han_and_kana() {
        assert_eq!(texts("Привет,  мир"), ["Привет,", "мир"]);
        assert_eq!(texts("中文文本"), ["中", "文", "文", "本"]);
        assert_eq!(texts("PDFを開く"), ["PDF", "を", "開", "く"]);
        assert_eq!(texts("안녕 세계"), ["안녕", "세계"]);
        assert_eq!(texts("مرحبا بالعالم"), ["مرحبا", "بالعالم"]);
    }

    #[test]
    fn word_ranges_count_utf16_units() {
        // 𠀀 is outside the BMP: two UTF-16 units.
        let w = words("a 𠀀b");
        assert_eq!(w, [("a".into(), 0, 1), ("𠀀".into(), 2, 2), ("b".into(), 4, 1)]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn vision_offers_other_scripts() {
        let langs = super::languages();
        for want in ["ru", "zh-Hans", "ja", "ko"] {
            assert!(langs.iter().any(|l| l.starts_with(want)), "{want} not in {langs:?}");
        }
    }

    /// Runs only with FEUILLET_VISION_TEST=1: recognition goes through the
    /// system's Vision service, which can fail to prepare its models in a
    /// sandboxed or headless session.
    #[cfg(target_os = "macos")]
    #[test]
    fn vision_reads_cyrillic_and_chinese() {
        use feuillet_core::{Color, Engine, Point};
        if std::env::var_os("FEUILLET_VISION_TEST").is_none() {
            eprintln!("skipped: set FEUILLET_VISION_TEST=1 to run text recognition through Vision");
            return;
        }
        let lib = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../vendor/pdfium")
            .join(feuillet_core::pdfium_library_name());
        let engine = Engine::start(&lib).expect("engine starts");
        let pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 500 220]>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";
        let doc = engine.open_bytes(pdf.to_vec(), None).expect("opens").id;
        let black = Color { r: 0, g: 0, b: 0 };
        engine.add_text(doc, 0, Point { x: 30.0, y: 200.0 }, "Привет мир".into(), 36.0, black).expect("adds");
        engine.add_text(doc, 0, Point { x: 30.0, y: 110.0 }, "中文文本".into(), 36.0, black).expect("adds");
        let image = engine.ocr_image(doc, 0).expect("renders");

        let ru = super::recognize(&image, "ru-RU").expect("reads");
        let ru_text: Vec<&str> = ru.iter().map(|w| w.text.as_str()).collect();
        assert!(ru_text.contains(&"Привет"), "{ru_text:?}");
        let word = ru.iter().find(|w| w.text == "Привет").unwrap();
        // Placed with its top-left 200 pt up a page 220 pt tall: about 20 pt
        // from the top as shown, 30 pt in.
        assert!((20.0..45.0).contains(&word.rect.x), "{:?}", word.rect);
        assert!((12.0..45.0).contains(&word.rect.y), "{:?}", word.rect);

        let zh = super::recognize(&image, "zh-Hans").expect("reads");
        let zh_text: String = zh.iter().map(|w| w.text.as_str()).collect();
        assert!(zh_text.contains("中文"), "{zh_text}");
        let han = zh.iter().find(|w| w.text == "中").expect("one word per character");
        assert!((100.0..135.0).contains(&han.rect.y), "{:?}", han.rect);
    }
}
