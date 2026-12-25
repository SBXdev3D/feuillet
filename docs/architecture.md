# Feuillet PDF – Architecture

Dec 16, 2026 · @Stéphane

## Overview

Feuillet is an open-source PDF reader and editor for Windows, macOS and Linux. It is built from one codebase: a Rust core that owns every PDF operation, and a light web UI shown through Tauri 2.

**Goals**

- Open a 500-page PDF in under 1 second and scroll at 60 fps.
- Installer under 15 MB on every platform.
- Real editing, not just viewing: annotations, text, images, forms, redaction and page operations.
- A calm interface: white canvas, thin lines, nothing in the way of the page.

**Out of scope for v1:** digital signing, OCR, PDF/A conversion, full paragraph reflow.

**License:** Apache-2.0. Every dependency is permissive (PDFium is BSD/Apache), so the project can stay open and still allow a commercial edition later.

## Tech stack

PDFium handles both reading and writing in v1, so one engine covers all edits and saves.

| Layer | Choice | License | Why |
| --- | --- | --- | --- |
| App shell | Tauri 2 | MIT / Apache-2.0 | Native window on Win/Mac/Linux, \~10 MB installers |
| UI | Svelte 5 + TypeScript + Vite | MIT | Small bundle, fast updates, no virtual DOM |
| Core | Rust (crate `feuillet-core`) | Apache-2.0 | Memory-safe, fast, testable without the UI |
| PDF engine | PDFium via `pdfium-render` 0.9 | BSD / Apache-2.0 | Chrome's engine: render, text, annotations, forms, page objects, save |
| Low-level writer (later) | `lopdf` | MIT | Repair, object-level fixes PDFium can't do |
| Fonts | `fontdb` | MIT | Finds system fonts for new text, including CJK |
| Shaping | `rustybuzz`, `unicode-bidi` | MIT, MIT/Apache-2.0 | Shapes and orders Arabic, Hebrew, Indic and Thai text |
| Images | `image` crate | MIT / Apache-2.0 | Decode inserted images, encode page tiles |
| Cache | `lru` | MIT | Rendered tile cache |

PDFium ships as a prebuilt shared library (about 5–6 MB per platform) bundled next to the app binary.

## System architecture

*Diagram: The Rust core owns every PDF operation; the UI only draws (System architecture · 4 layers)*

The UI never touches a PDF directly. Edits go down as commands, and pages come back as images through the feuillet:// protocol.

## Core modules

All PDF work happens in `feuillet-core` on one dedicated engine thread, because PDFium is not thread-safe. Other threads send it jobs through a queue and wait for the reply.

| Module | Responsibility |
| --- | --- |
| `engine` | Owns PDFium and all open documents; runs jobs in order; drops render jobs for pages that scrolled away |
| `document` | Open (from bytes, with password), metadata, page sizes, outline, revision counter |
| `images` | Pages from images: JPEG passed through (DCTDecode) and turned upright by matrix for EXIF orientations, other formats decoded; page sizes, fit or fill, margins. HEIC is converted by the app (`sips` on macOS) |
| `crop` | CropBox edits: margins from the MediaBox, trimming to the non-white area found by drawing each page small, resetting |
| `security` | What a file's encryption allows; protection chosen for the next save (AES-256 via lopdf), unlocking with the permissions password |
| `render` | Page or tile to bitmap at a given zoom, with annotations and form data drawn |
| `text` | Text runs with positions for the selection layer; text inside a rectangle |
| `search` | Find text across pages; returns page index and highlight rectangles |
| `annotate` | Create, list, edit, delete annotations |
| `content` | Page objects: add text, add image, edit a text run, delete objects, redact |
| `lowlevel` | Object-level work with `lopdf`: drop unreferenced objects, copy form XObjects into a page, remove form fields |
| `forms` | List fields; set text, checkbox, choice values |
| `pages` | Rotate, delete, insert blank, reorder, merge, extract |
| `history` | Undo/redo snapshots and dirty state |
| `fonts` | Pick a system font that covers the characters typed; for scripts that join letters or read right to left, keep the shaped glyphs in the subset |
| `shape` | Bidirectional ordering (`unicode-bidi`) and shaping (`rustybuzz`) of a line into glyph IDs |

The core has no Tauri dependency. It can be tested from plain Rust tests or reused in a CLI later.

## Rendering pipeline

Pages reach the UI as image tiles at a URL rather than as data over IPC. The webview then loads, caches and decodes them like ordinary images.

1. The viewer lists every page as an empty box sized from the page dimensions, so the scrollbar is right from the start.
2. An IntersectionObserver reports which pages are visible, plus one page of margin above and below.
3. For each visible page the UI sets an `<img>` source to `feuillet://doc/{id}/page/{n}?scale={s}&rev={r}`.
4. The protocol handler checks the LRU tile cache (about 256 MB) and returns the tile at once if it is there.
5. Otherwise it queues a render job. A low-resolution pass (scale 0.5) comes first, then the sharp tile at the real zoom.
6. The engine renders with PDFium and encodes the tile as PNG with fast compression, then the cache stores it.
7. Each edit increases the document's `rev`, which changes the URL, so edited pages reload and untouched pages stay cached.

Dark and sepia pages add `&colors=dark` or `&colors=sepia` to the URL, so each scheme has its own cache entries. The engine then renders through PDFium's colour scheme (`FPDF_RenderPageBitmapWithColorScheme_Start`): the background is filled with the scheme's colour and text and paths are drawn in its colours, while images keep theirs. Form fields are drawn afterwards with `FPDF_FFLDraw` as usual; on a dark page each visible field first gets a white backing so its value stays readable. Thumbnails and both sides of Compare follow the same setting.

**Attached files** (`attachments.rs` in both crates). The engine lists, reads, adds and removes the catalog's embedded files through PDFium's attachment API; dates come from each file's `/Params`, names in use get a number. The app writes a file being opened into a private folder emptied at each launch and not remembered among recent files. A PDF opens in a tab. Anything whose extension or first bytes say it runs (programs, scripts, installers, macro-enabled Office files, no extension) is refused, and the rest gets the quarantine attribute (the Mark of the Web on Windows) before the system opens it.

Two-page views only change the computed layout: `spreadRows` groups the pages into rows of one or two (the cover alone on the right when asked), the facing pages meet at a spine in the middle, and rows are top-aligned so `pageAt` can step back to a row's first page. Fitting measures a whole spread.

Presenting (`src/lib/presentation.svelte.ts`, `Presentation.svelte`) lays one page over the whole window and asks for a page image fitted to the screen at the screen's pixel ratio, loading the next and previous pages ahead. The window covers the screen through Tauri's simple full screen: on macOS that is instant and stays on the current display, with no separate Space. Keys go to the presentation first while it is open. In ordinary full screen the toolbar is taken out of the layout and slides in from the top edge.

Password protection is applied on saving. PDFium reads encrypted files but can't write new encryption, so the protection chosen stays with the open document and every save passes its bytes through `security::protect`: lopdf decrypts them and, unless protection is being removed, encrypts them again with AES-256 (revision 6, with Adobe's extension level 3 for 1.7 readers). The document in memory and its undo steps keep the encryption the file was opened with. lopdf decrypts RC4 and AES-128 files correctly only with the open password, so when a file was opened with its owner password `lowlevel::load` first recovers the open password from it (PDF 2.0, algorithm 7).

Read aloud (`src/lib/speech.svelte.ts`) uses the web view's speech synthesis, which speaks with the system's voices (AVSpeechSynthesizer on macOS, the Windows voices in WebView2). The engine's `page_words` gives each page's words in reading order with their boxes in view space (the same words Compare uses, grouped in unrotated space so turned pages hold together). The reader sends a few sentences at a time as one utterance, keeping where each word starts in its text; the voice's word boundaries map back to a word and its box, which `ReadAloudLayer.svelte` highlights and which a click on the page looks up. A counter on every start and stop drops events from cancelled utterances. With no voice chosen in the bar, a voice for the document's declared language (`DocInfo.language`, the catalog's /Lang) is used when the system has one.

Above 400% zoom, pages split into 512 px tiles so the app never renders a huge bitmap. A transparent text layer from `text` sits over each page image, so selection, copy and search highlights work like a web page.

On Windows the URL form is `http://feuillet.localhost/...`, while macOS and Linux use `feuillet://localhost/...`. One helper in the UI hides the difference.

## Editing features

Editing works at two levels. Annotations sit on top of the page and can be moved or removed later. Content edits change what is drawn on the page itself.

Every annotation Feuillet creates stores the spec it was built from under a private `FeuilletSpec` key. Restyling or moving it rebuilds it from that spec. Annotations from other apps can be moved, commented on and deleted.

| Feature | Level | How it works |
| --- | --- | --- |
| Highlight, underline, strike-out | Annotation | Selected text rectangles become the annotation's quad points |
| Sticky note | Annotation | Text annotation at the clicked point |
| Text box | Annotation | Stamp annotation whose appearance holds real text objects, subject "Text box"; size and colour editable. PDFium cannot embed a font in a free-text appearance, and a stamp draws the same in every reader |
| Freehand drawing | Annotation | Ink annotation; pointer strokes become its ink list, and PDFium draws the appearance |
| Rectangle, ellipse, arrow | Annotation | Square and circle annotations; an arrow is an ink annotation with two strokes, subject "Arrow", because PDFium cannot create line annotations |
| Add text | Content | New text object, font from `fonts` (Helvetica for Latin, otherwise an installed TrueType font that has every character, embedded as a subset). Text in Arabic, Hebrew, Indic, Thai and nearby scripts is reordered per line into visual runs and each run shaped in its direction; the glyph IDs are written with `FPDFText_SetCharcodes` (the font is loaded as Identity CID, so codes are glyph IDs). The subset keeps those glyphs, and gives the ones no character reaches a code point (the font's own, such as Arabic presentation forms, else private use) so PDFium writes their widths |
| Edit existing text | Content | Click a text run, change its string in place; same font and position |
| Insert image | Content | PNG/JPEG decoded, placed as an image object, resizable |
| Whiteout | Content | White filled rectangle drawn over an area |
| Redact | Content | Characters whose centre is in the area are removed (the rest of each run is redrawn in the same font and place); images, drawings and annotations in the area are removed, then a black box is drawn. Form XObjects that draw text are first copied into the page, so their text can be removed too. Form fields over the area go with their values. Unreferenced objects are then dropped (see below), and the result is checked: the redaction is refused if any text or field would survive, with an offer to redact as image |
| Find and redact | Content | Words and patterns (emails, phone numbers, card numbers with a Luhn check, IBANs with their check digits) are found in each page's text; the chosen matches are redacted together as one undo step |
| Edit a paragraph | Content | `paragraph_at` groups the clicked run with the lines above and below in the same font, size and colour, at an even pitch and about the same left edge. `edit_paragraph` wraps the new text greedily to the block's right edge, measured in the run's own font, keeps line breaks, reuses the existing runs for the lines (so they keep their place and colours), adds or removes runs, and refuses characters the font lacks (or redraws in a system font). Content after the block is not moved |
| Headers, footers, watermark | Pages | Text objects added to each chosen page, placed in the page's shown coordinates so they read upright on rotated pages, marked `/Artifact` with a `FeuilletMark` key; applying again first removes objects with that key. Watermarks use fill opacity and can go behind the content (inserted first). Pages are rewritten with `change_pages`, which reads and restores colours once for all of them. `{bates}` is filled from `PageMarks.bates`; `bates_files(jobs, marks)` opens each file in turn, marks every page, saves to a new path (never over an existing file) and carries the counter to the next |
| Split into files | Pages | Each group of pages is copied to a new document (`FPDF_ImportPagesByIndex`) and written; refused if any target exists |
| Compress | Document | With `lopdf`: the drawing transform is followed through pages and forms to find the largest size each image XObject is drawn at; RGB and gray 8-bit images with more pixels than the chosen dpi needs are resized and stored as JPEG, or Flate when that is within 30 % of the JPEG; kept only if 10 % smaller. Shared images stay shared. Uncompressed streams other than XMP are compressed. One undo step |
| Digital signatures | Signing | `signing.rs` builds a CMS SignedData by hand with RustCrypto types (`cms`, `x509-cert`, `rsa`, `p256`, `p384`): signed attributes are content type, message digest and ESS signing-certificate-v2 (PAdES B-B), the time goes in /M. The signature field, its appearance and the signature dictionary are appended as an incremental update (`incremental.rs`, which matches the file's cross-reference kind), with /Contents reserved and the byte range filled in afterwards. The visible appearance is Helvetica text whose wording comes from `SignOptions.labels` (the interface's language), English when a line needs characters outside WinAnsi. Digital IDs are PKCS#12 files read and written with `p12-keystore`; created ones are self-signed RSA-3072. Checking recomputes each signature's digest over its byte range and verifies it with the signer's key; trust and revocation are not checked. A file opened with signatures keeps its bytes, and saves append the objects that changed instead of rewriting the file |
| OCR | OCR | `ocrs` (pure Rust, on `rten`) recognizes pages rendered at 200 dpi without annotations. Recognition runs on a worker thread, not the engine's; the engine renders the pages and then writes every word as an invisible (render mode 3) Helvetica text object, scaled to its box and tagged `FeuilletOCR`, all in one edit. The models are downloaded on first use from the `ocr-models-1` release into the app's data folder and checked against their SHA-256 before loading. On macOS, other scripts go to Vision (`VNRecognizeTextRequest`, accurate level, the chosen language first and English second): the page image is passed as PNG, each line split into words (each Han or kana character on its own) and boxed with `boundingBoxForRange:`. Words outside WinAnsi are written in one installed font per page that has them all, subset and embedded once; a word no font has is left out. Windows (`Windows.Media.Ocr`) and Linux offer no system languages yet, so only the Latin models are offered there |
| Tabs and side by side | UI | Every open document stays open in the engine. The active one's state lives in the shared stores (viewer, editor, layers); switching keeps the active one's outline, view and undo state in its tab and loads the other's. An inactive document's wanted pages are cleared, so its pages render on request. The pane beside draws another tab's pages as images at the pane's width; it reads, it does not edit |
| Print and flatten | Print | `print_pdf` copies the chosen pages into a new document and flattens it (FPDFPage_Flatten, FLAT_PRINT, after generating missing appearances); without annotations, everything but form widgets is removed first. On macOS the app hands it to PDFKit (`printOperationForPrintInfo:scalingMode:autoRotate:`, shown as a sheet); elsewhere it opens in the system viewer. `flatten` does the same to the open document, as an undoable edit |
| Bookmarks | Bookmarks | `set_outline` writes the whole tree with lopdf (PDFium cannot). Each bookmark may name its position in the outline as read; an unchanged one keeps its /Dest or /A and its colour and style, and a closed one stays closed. New targets are `[page /XYZ null top null]`. Titles are UTF-16 when not ASCII |
| Links | Links | Read with PDFium (destination, GoTo or URI action; anything else is "other" and not followed). Added and changed with lopdf, as PDFium cannot write destinations. Only http, https and mailto addresses can be written, and only those are opened, by the system's opener with the address as a single argument |
| Comments and replies | Annotate | The author (/T) of new annotations comes from `set_author`. A reply is a hidden Text annotation whose /IRT points at its parent, set with lopdf since PDFium cannot write references; listing reads it back as `replyTo`. Deleting an annotation deletes its replies. Export (Markdown, CSV with formula-safe cells) is done by the UI |
| Measurements | Measure | A Stamp annotation whose appearance holds the line or shape (filled lightly for areas, ticks at a distance's ends) and the value on a white card upright as the page is shown, subject "Measurement", value in /Contents. Its spec keeps the points, mode and scale; the engine works out the value (shoelace formula for areas) and the label. Scales come from the user's known length, else the page's /VP viewports (/Measure /RL, first /X number format: `C` units per point, `U` unit), else the paper. Objects are added after the annotation's box is set, since PDFium sizes the appearance to it |
| Stamps and signatures | Annotate | A stamp is a Stamp annotation whose appearance is bold capitals in a stroked border (rebuilt from its spec when moved or restyled); the preset stamps are placed in the interface's language, and a label outside WinAnsi is drawn in a system font that has its characters, as are measurement labels. A signature is a Stamp annotation with the image in its appearance; its spec keeps only the box, and moving it moves the rectangle, onto which readers map the appearance. The signature for reuse is kept as `signature.img` in the app's config folder |
| Remove hidden data | Document | Metadata (Info, XMP on any object, PieceInfo, thumbnails), embedded files and file attachment annotations, JavaScript and active actions (Launch, SubmitForm, ImportData, Rendition, additional actions, XFA), and content in layers hidden by default (marked content, XObjects and annotations) are removed with `lopdf`; visible layers become plain content. One undo step |
| Redact as image | Content | The page is rendered at 200 dpi, the boxes are painted black, every object is removed and the image is placed over the page; annotations over the boxes and form fields go too |
| Fill forms | Form | Text, checkbox, radio and choice fields set through PDFium's form-fill API (focus and type, click, select), so PDFium updates values, appearances and radio groups |
| Rotate, delete, insert blank page | Pages | Direct PDFium page operations |
| Reorder pages | Pages | Drag thumbnails; the page order is rebuilt in one step |
| Merge, extract | Pages | Copy page ranges between documents |

"Edit existing text" only works when the embedded font contains the new characters. Many PDFs embed only the glyphs they use. When a glyph is missing, Feuillet offers to replace the run with new text in a system font.

## Undo/redo and saving

Undo uses whole-document snapshots. This is the simplest approach that is always correct, whatever the edit did.

- Before each edit, the engine saves the document to bytes and pushes them onto the undo stack (30 steps by default).
- Undo reloads the previous bytes, redo the next, and both bump `rev` so the view refreshes.
- Documents are always opened from bytes in memory, never streamed from disk. Saving over the original file is then safe.
- **Save** writes to a temporary file in the same folder, then renames it over the original, so a crash never leaves a half-written PDF.
- PDFium writes every object it has loaded, even ones nothing refers to any more: a deleted page, a removed image, an old field value. Before writing, the bytes go through `lopdf`, which drops those objects and keeps the file's encryption. If that fails, or the result does not load back with the same pages, PDFium's bytes are written as they are. Redaction does not fall back: it fails instead.
- **Save as** and **Export pages** write new files.
- The window title shows a dot while there are unsaved changes, and closing asks first.

Snapshots share their unchanged parts. Each one is cut into chunks of about 64 KB at points a rolling hash picks from the content, as backup tools do, and a chunk already held by another snapshot is reused. Chunks with the same key are compared byte for byte, so they are never mixed up. A small edit shifts the bytes after it, but the cut points move with them, so only the chunks around the change are new. On a 150 MB file, 12 steps hold 152 MB, where full copies would need 1.8 GB and the 512 MB limit kept only 3 steps. The cost is about 0.1 s more per edit on that file. Recording each edit's inverse was the other option. It was set aside because every kind of edit would need its own, and each one is a chance for undo to be subtly wrong.

## Command API

The UI talks to the core through typed Tauri commands. Every edit command returns the new `rev` and the pages it changed. All coordinates are PDF points, with the origin at the bottom left of the page.

| Group | Commands |
| --- | --- |
| Document | `open(path, password?)`, `close(doc)`, `save(doc)`, `save_as(doc, path)`, `info(doc)`, `outline(doc)` |
| Text | `page_text(doc, page)`, `search(doc, query, options)` |
| Annotations | `list_annots(doc, page)`, `all_annots(doc)`, `add_annot(doc, page, spec)`, `update_annot(doc, page, index, edit)`, `delete_annot(doc, page, index)`. A spec is one of markup, note, text box, ink, shape, arrow, stamp or measurement (`page_scales(doc, page)` lists the page's viewport scales); an edit replaces the spec, moves by an offset, or sets the text |
| Content | `content_objects(doc, page)`, `add_text(doc, page, at, text, size, color)`, `edit_text(doc, page, index, text, replace_font)`, `move_object(doc, page, index, rect)`, `delete_object`, `add_image(doc, page, path, rect)`, `whiteout(doc, page, rect)`, `redact(doc, page, rect)`, `find_for_redaction(doc, sought)`, `redact_areas(doc, areas)`, `redact_as_image(doc, page, rects)`, `hidden_data(doc)`, `sanitize(doc, what)`, `add_signature(doc, page, rect, image)`, `add_reply(doc, page, parent, text)`, `set_outline(doc, items)`, `print_pdf(doc, pages, annotations)`, `flatten(doc, pages)`, `links(doc, page)`, `add_link`, `update_link`, `delete_link`, `set_author(name)`, `add_page_marks(doc, marks)`, `split(doc, parts)`, `compress(doc, options)`, `remove_page_marks(doc)`, `bates_files(jobs, marks, progress)`, `images_to_pdf(images, layout)`, `insert_images(doc, at, images, layout)`, `paragraph_at(doc, page, index)`, `edit_paragraph(doc, page, indices, text, replace_font)` |
| Forms | `form_fields(doc)`, `set_field(doc, name, value)` |
| Compare | `compare(old, new, progress, cancel)` | `compare.rs` reads every word of both documents with its box (PDFium characters joined until whitespace, a gap or a new line), in view space. The two word sequences are diffed with `similar` (patience, with an 8 s deadline after which the result is coarser), and each run of deletions and insertions between equal runs becomes one change, with one area per line. Pages are paired by the equal words they share, in order, and pages between pairs one to one; pages left over were added or removed (and their text changes are folded into that). Each pair is drawn in gray at 0.75 px/pt; 6 px cells with two pixels differing by more than 48 are grouped into areas, and areas a text change already covers are dropped. Pages of different sizes differ as a whole. Work runs in jobs of 8 pages so the viewer keeps drawing |
| PDF/A | `pdfa_check(doc)`, `pdfa_convert(doc)` | `pdfa.rs` reads the file with lopdf and reports, each marked fixable or not: the XMP part and conformance, the output intent and the device colours drawn with (from content operators, colour space resources, images and groups), unembedded fonts (fonts only in the form's /DR are left out), JavaScript, forbidden actions and additional actions, embedded files, forbidden, hidden or appearance-less annotations, XFA and NeedAppearances, external streams, LZW, image Interpolate, Alternates and OPI, transfer functions, PostScript and reference XObjects, and layer configurations. Converting refuses while anything unfixable remains; otherwise, in one edit, it embeds a subset of an installed TrueType font (fontdb, by family and style) for each unembedded simple font, as TrueType with WinAnsi and /Differences and widths from that font; removes what is forbidden; makes annotations print; adds a generated ICC v2 sRGB profile as the GTS_PDFA1 output intent; writes uncompressed XMP (pdfaid 2/B, Dublin Core and dates matching the Info dictionary, whose dates get explicit zones); adds a file ID; and checks again, failing if anything is left |
| Form creation | `add_field(doc, page, rect, spec)`, `update_field(doc, name, spec)`, `delete_field(doc, name)` | `fields.rs` writes with lopdf one dictionary that is both field and widget (text, checkbox, combo or list box), with /MK colours and rotation, the required, multiline, combo and edit flags, and an appearance of its own (border and background; a drawn check for the on state, so it needs no font) drawn upright on rotated pages. The form gets /DR fonts Helv and ZaDb and a default /DA. Renaming keeps a nested field's parents; a kind can't change. Deleting removes the widgets from their pages and the field from its parent or the form |
| Pages | `rotate_pages(doc, pages, degrees)`, `delete_pages(doc, pages)`, `insert_blank(doc, at, size?)`, `reorder_pages(doc, order)`, `merge(doc, path, at, password?)`, `extract(doc, pages, path)` |
| History | `undo(doc)`, `redo(doc)` |

Page images do not use commands. They come through the `feuillet://` protocol described above.

## Interface design

The page is the interface. Everything else stays quiet, thin and out of the way.

**Layout**

- Top bar, 44 px: file name, page number and zoom, then the tool groups (Select, Markup, Draw, Text, Image, Redact, Forms) and Save.
- Left sidebar, collapsible: Thumbnails, Outline, Annotations. Thumbnails can be dragged to reorder.
- Centre: pages on a light grey canvas, one column, 16 px apart.
- A contextual bar appears under the top bar only while a tool is active (colour, stroke width, font size).

**Visual rules**

- White surfaces, 1 px hairline dividers, one accent colour for selection and focus.
- Corner radius 4–6 px; no pill-shaped buttons or tags. Buttons are icon-only or plain text.
- System fonts (Segoe UI, SF Pro, Cantarell/Inter) at 13 px.
- Light and dark themes from the start, following the OS setting.

**Keyboard first**

- Ctrl/⌘+K opens a command palette with every action.
- Single-letter tool keys: V select, H highlight, D draw, T text box, N note, E edit content, I image, R redact.
- Ctrl/⌘+Z / Shift+Z for undo and redo; Ctrl/⌘+F to search; Ctrl/⌘ with + or − to zoom.

**Accessibility** (`src/lib/a11y.svelte.ts`)

- Annotations (Select tool) and page objects (Edit content) are focusable buttons named by what they are and say; Enter edits, arrow keys nudge (presses are gathered into one move once the keys rest, so a held key is one undo step), + and − resize images, Delete removes. Focus returns to the item after the page's list reloads.
- One polite live region reads out results such as moves; radio groups take arrow keys with one tab stop.
- High contrast is a class on the root that swaps the colour variables, set from `prefers-contrast: more` unless the palette's override is saved in local storage. `forced-colors` keeps marks and selections as system-coloured outlines, and `prefers-reduced-motion` stops transitions.

**Language** (`src/lib/i18n.svelte.ts`)

- Text is written in English and passed through `t()`, which looks it up in the current language's dictionary and fills `{placeholders}`; text without a translation shows in English. Dictionaries are JSON, one per language (`src/lib/locales/<code>.json`, BCP 47 codes such as `pt-BR` and `zh-Hans`), loaded when the language is chosen; a language is offered as soon as its file exists. `tn()` picks the form for the count with `Intl.PluralRules`: an entry may be a string, or an object with a form per plural category the language has (`one`, `few`, `many`, `other`…), so Polish, Russian or Arabic get every form they need. Dates (`dateTime()`), numbers (`num()`) and the decimal separator written into measurement labels (`decimalComma()`) follow the interface language, not the system's.
- `scripts/check-i18n.mjs` (run by `npm run check`) lists, for every language, strings missing against the catalog (the literals passed to `t()` and `tn()`, plus the French dictionary for labels passed through variables), entries the interface doesn't use, placeholders that differ from the English, and plural forms the language doesn't have.
- Labels kept in English maps (tool names, annotation kinds, stamps, colours) are translated where they are shown, so code keeps comparing the English values. A word with two meanings takes a context before a bar (`"noun|Reply"`, `"file|Location"`), dropped in English.
- The language follows the first of `navigator.languages` Feuillet has (Portuguese from Brazil or Portugal, Traditional Chinese for Taiwan, Hong Kong and Macau, Norwegian to Bokmål) until the palette's choice is saved in local storage; choosing also sets the app's `AppleLanguages` on macOS, so from the next launch the system's panels follow, and `Info.plist` declares the translated languages. Right-to-left languages set `dir="rtl"` on the document. switching is reactive, with no reload. Engine errors are serialized as `{ kind, message, params }`: `errorMessage()` words fixed ones by kind and detailed ones (page out of range, missing glyphs, unremovable content) from their params; signature problems are looked up by their text. Numbers in `t()` params are formatted for the locale; `num()` gives fixed decimals.

**Updates** (`src/lib/updates.svelte.ts`)

- The Tauri updater reads `latest.json` from the newest GitHub release (`plugins.updater` in `tauri.conf.json`, with the public key). Installed builds check once a day, 8 s after launch; dev builds only when asked. The archive's minisign signature, and the version it was signed for, are checked before anything is installed; restarting goes through the same unsaved-changes prompt as quitting.
- `scripts/release-mac.sh` builds and signs the update files; the `updates` smoke mode checks and downloads from a local endpoint given through `FEUILLET_SMOKE_CONFIG`, without installing.

## Project structure

One repository holds a Cargo workspace and the UI package.

```text
feuillet/
  Cargo.toml              workspace
  crates/feuillet-core/   PDF logic, no Tauri
    src/engine.rs  document.rs  render.rs  text.rs  search.rs
    src/annotate.rs  content.rs  forms.rs  pages.rs  history.rs  fonts.rs
    tests/                sample PDFs + integration tests
  crates/feuillet-cli/    command-line tool (clap) on feuillet-core: info, merge, extract, split, rotate, redact, flatten, compress, ocr, pdfa, compare, marks, protect, images
  src-tauri/              app shell
    src/main.rs  commands.rs  protocol.rs  state.rs
    tauri.conf.json  capabilities/
  src/                    Svelte UI
    lib/api.ts  lib/stores.ts
    components/  Toolbar  Sidebar  Viewer  Page  TextLayer  AnnotLayer  CommandPalette
  scripts/fetch-pdfium.*  downloads PDFium binaries per platform
  .github/workflows/      build + release for Win, macOS (arm64/x64), Linux
```

CI builds signed installers for each platform on every tag: `.msi`/`.exe`, `.dmg`, and `.AppImage`/`.deb`.

## Risks and known limits

| Risk | Impact | Mitigation |
| --- | --- | --- |
| Text editing limited by embedded font subsets | Some edits can't keep the original font | Offer replacement in a system font; say so clearly in the UI |
| No paragraph reflow | Longer replacement text overflows its line | v1 edits one line at a time; reflow is a later research item |
| Redaction misses text drawn as vector paths or inside images | Hidden content may remain | Warn on redact; offer to redact the page as an image |
| PDFium's content writer drops colours outside the Device colour spaces (they turn black) | Pages look wrong after a content edit | Before rewriting a page, every object's colour is set again as DeviceRGB, so nothing turns black. Afterwards the colour operators each object had are put back with `lopdf` (`colours.rs`), matching objects by handle, type and colour; when anything does not line up, the RGB stays. Tests cover both |
| PDFium is single-threaded | Long renders block edits | Render jobs are cancellable and small; edits jump the queue |
| Snapshot undo on very large files | Memory use and lag | Snapshots share unchanged chunks, so a step costs about what it changed (see Undo/redo) |
| Linux webview (WebKitGTK) is slower than Chromium | Choppier scrolling on Linux | Tiles stay small; test on Ubuntu and Fedora in CI |
| Malformed PDFs | Open failures | PDFium repairs a wrong cross-reference itself. When it still refuses a file, `repair.rs` scans the bytes for objects (packed ones too), rebuilds the page list from the pages that survive, appends a fresh cross-reference stream and opens that; the UI says the file was repaired |

## Roadmap

*Diagram: v1.0 ships after five phases, viewing first and content editing last (Roadmap · 5 phases to v1.0)*

Each phase ends with a usable build. Digital signatures, OCR and paragraph reflow come after v1.0.

All five phases shipped in v1.0.0. What comes next is in [roadmap.md](roadmap.md).
