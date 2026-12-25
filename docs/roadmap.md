# Feuillet roadmap after 1.0

Version 1.0.0 covers the five phases in [architecture.md](architecture.md). This roadmap picks up what v1.0 left out: the "out of scope for v1" list, the risks and known limits, and what could not be tested.

Each phase ends with a release. The order can change; 1.1 comes first because 1.0 can only be used by building it from source.

1.1.0 was released early, with the finished parts of Phase 6 and the first three parts of Phase 7, because v1.0.0 left redacted and deleted content in saved files.

## Phase 6 · 1.1 Reliability and distribution

Goal: people can install Feuillet and trust it on every platform.

- **Opening from the system** (done). Double-clicking a PDF or using "Open With" opens it, on macOS through the system's open-file event. On Windows and Linux, a second launch hands its file to the running window.
- **Recent files** (done). The start screen and the command palette list them, and each file reopens at the page and zoom it was left at.
- **Smaller files** (done). A system font added for new text is embedded with only the glyphs it uses, instead of whole. This is several megabytes saved for CJK fonts.
- **Large files** (done). Undo snapshots share their unchanged parts, so a step on a large file costs about what the edit changed instead of a full copy.
- **Windows and Linux.** Check the PDFium loading, file dialogs, system font discovery and drag-to-reorder there.
- **End-to-end tests with real input.** Use `tauri-driver` (WebDriver) on Windows and Linux; macOS keeps the scripted smoke runs.
- **Installers.** A signed and notarized macOS `.dmg`, a Windows `.msi`, a Linux AppImage and `.deb`, and updates through the Tauri updater.

## Phase 7 · 1.2 Redaction and editing fidelity

Goal: lift the known limits of 1.0.

- **Thorough redaction.** Removed content leaves the file too, not only the page (done: PDFium kept removed images and deleted pages as unreferenced objects). Text drawn by form XObjects and form fields with their values are redacted (done). An option turns the redacted page into an image, so vector drawings and text inside pictures cannot survive; it is offered when a redaction cannot remove something (done).
- **Search and redact.** Every match of a word or pattern (emails, phone numbers, ID numbers) can be redacted, after review in a list (done: words, emails, phone numbers, card numbers checked with Luhn, IBANs checked with their check digits; one undo step).
- **Sanitise before sharing.** Remove metadata, attachments, JavaScript, hidden layers and earlier incremental versions (done: File › Remove Hidden Data, also from Document Info; earlier versions never survive a save).
- **Keep colours and structure.** ICC colours and marked content survive a content edit (done: marked content already survived; colours are put back with `lopdf` after PDFium writes the page, which it only does in RGB).
- **Paragraph editing.** Edit several lines as one block with simple wrapping (done: lines in the same font, size and colour, evenly spaced and left-aligned, form a block; the new text is wrapped to its width in its font, and a short line keeps its line break). Full reflow stays a research item.

## Phase 8 · 1.3 Productivity

- Tabs, and two documents side by side (done: a tab per open document; Side by Side shows another one, read only, in step).
- A comments panel: every annotation with its replies, filters by author and type, and comment export (done: the Comments tab in the sidebar).
- A visual signature (drawn, typed or from an image) saved for reuse, and stamps (Approved, Draft, Confidential) (done: the Sign & stamp tool, G).
- Page numbers, headers and footers, watermarks (done: Pages › Headers, Footers & Watermark; added text is tagged as an artifact, so applying again replaces it and it can be removed), split by page ranges (done: Pages › Split into Files, by ranges or every N pages), and compress or optimise (done: File › Compress downsamples images to 96, 150 or 300 dpi where they are drawn largest, and compresses streams stored as is).
- Edit bookmarks (the outline) and links (done: Edit Bookmarks in the Outline tab, the Link tool, L).
- Print (done: ⌘P; on macOS through PDFKit's print panel; Flatten Annotations in the command palette).

## Phase 9 · 2.0 The large items deferred from v1

- **OCR.** Make scanned PDFs searchable and selectable with an invisible text layer (done: Recognize Text, with `ocrs`; models downloaded on first use).
- **Digital signatures.** Sign with a certificate (PAdES) and check existing signatures (done: Sign with Digital ID, the signatures bar, and saves that keep signatures valid).
- **Form creation.** Add text fields, checkboxes and lists to any PDF (done: the Form tool).
- **PDF/A.** Convert to it and check files against it (done: PDF/A Archive, for PDF/A-2b).
- **Compare.** Show the text and visual differences between two PDFs (done: Compare Documents, on Side by Side).

## Phase 10 · Platform and reach

- **A command-line tool** on `feuillet-core`: merge, split, rotate, redact and flatten (done: `feuillet-cli`, also with info, extract and compress).
- **Accessibility.** Screen-reader labels, keyboard access to annotations and page objects, and high-contrast mode (done: named controls and page items, announcements, Tab, Enter, arrows and Delete on annotations and objects, high contrast with the system or from the palette).
- **A translated interface**, French first (done: English and French, following the system or chosen in the palette).

## Phase 11 · 2.2 Fixes and polish

Goal: close the gaps 2.0 and 2.1 left, before adding more.

- **Damaged files.** When PDFium cannot open a file, rebuild its cross-reference table and objects with `lopdf` and try again, and say the file was repaired. The architecture lists this fallback, but it was never built. (done: the objects are found by scanning the file, object streams included, and the pages that survive open; the app and the command-line tool say the file was repaired.)
- **French throughout.** Format numbers with decimals for the locale ("2,5 Mo", "11,7 points"). Give the engine's detailed errors (missing characters, content that can't be removed, a page out of range) a kind and values the interface can translate, instead of English text. Translate the last English pieces: the exported comments' default file name, the signature problems in the signatures bar, and "1 words" in OCR. (done: numbers follow the locale, detailed engine errors carry params, and those phrases are translated; only file-system and PDFium failures stay in English.)
- **Updates on macOS.** Create the updater key pair and turn on the Tauri updater, reading releases from GitHub, so an installed copy offers each new version. This works for the unsigned app too; signing can come later (see Open decisions). (done: `scripts/release-mac.sh` and Check for Updates…; Apple silicon only for now.)
- **Smoke runs that can't stall or leak.** Give smoke runs their own app-data folder, so they never write to the real recent-files list. Stop the whole process tree even when the app hangs, fail at once when the dev port is taken, and give every mode a time limit that reports the last step reached (done: `scripts/smoke.sh`).

## Phase 12 · 2.3 Reading comfort

Goal: make long reading sessions easier.

- **Dark and sepia pages.** Show pages in dark or sepia tones, with photos left as they are, separately from the app's own light and dark theme. (done: Dark Pages and Sepia Pages in the palette.)
- **Full screen and presentation.** Full screen keeps the toolbar out of the way. Presentation mode shows one page per screen and moves with the arrow keys, the space bar and slide clickers. (done: Present and Enter Full Screen in the palette.)
- **Two-page view.** Facing pages, with the cover alone on the right as in a printed book, for both scrolling and single-page viewing. (done: Two Pages and Two Pages, Cover Alone in the palette, while scrolling; there is no one-page-at-a-time view other than Present.)
- **Attachments.** A sidebar tab lists files embedded in the PDF. They can be opened, saved and added, and the list shows each file's size and date. (done: the Files tab; files can also be removed.)
- **Read aloud.** Read the page or the selection with the system's voices, highlighting the words as they are read, starting from where you click. (done: Read Aloud, with voice and speed choices and pause.)

## Phase 13 · 2.4 Document tools

Goal: the everyday jobs people still open another app for.

- **Password protection.** Add a password to open the file, or limits on printing and copying (AES-256), and remove a password from a file you can open. Today Feuillet opens protected files and keeps their protection, but can't add or remove it. (done: Password Protection in the palette; the command line follows with `protect`.)
- **Crop pages.** Drag a crop box on a page and apply it to one page, a range or all pages, with a margin trim that finds the white border automatically. (done: Crop Pages, with Trim White Margins and Show Whole Page.)
- **Images to PDF.** Build a PDF from images (JPEG, PNG, HEIC) or add them as new pages, with page size and fit options. Insert Blank Page and Insert Pages from PDF already exist; this adds images. (done: New PDF from Images and Insert Images; HEIC on macOS.)
- **Bates numbering.** Number pages across several files with a prefix and running counter (ABC000123), for legal work, using the existing headers and footers. (done: `{bates}` with prefix, digits, start and suffix; Number Several Files… writes numbered copies to a folder.)
- **Measure.** Distance, perimeter and area on drawings and plans, with a scale taken from the document or set by measuring a known length. Measurements are saved as annotations. (done: Measure… with Distance, Perimeter and Area; scales from the drawing's viewports, Set Scale… or actual size.)
- **More in the command line.** Add `ocr`, `pdfa`, `compare` (a text report), `marks` (headers, footers and watermarks), `protect` and `images` to `feuillet-cli`, so the app's main jobs can run on many files at once. (done: all six, with tests; `marks` numbers several files into a folder.)

## Phase 14 · 3.0 International release

Goal: Feuillet in the main languages of its users, with the formats, scripts and writing directions they expect, released as 3.0. It comes before Phases 15–17, so their features are translated once, as they are built.

Today the interface is in English and French. Strings are written in English and looked up in one dictionary per language (about 700 entries). Plurals have two forms only, and a few things are tied to French by name.

**Languages**, in three waves. 3.0 ships when the first wave is complete and reviewed; the others follow in 3.x releases, alongside Phases 15–17, whose new strings are translated as they come.
- Already there: English and French. French gets a review pass against the glossary below.
- Wave 1: German, Spanish, Italian, Portuguese (Brazil), Chinese (Simplified), Chinese (Traditional), Japanese and Korean (done: all eight, awaiting native review).
- Wave 2: Dutch, Polish, Russian, Ukrainian, Turkish, Swedish, Danish, Norwegian, Finnish, Czech, Portuguese (Portugal), Indonesian and Vietnamese (done, awaiting native review).
- Wave 3, scripts written right to left or needing shaping: Arabic, Hebrew, Persian, Hindi and Thai.

**Work**
- **Foundations for many languages.** (done: `Intl.PluralRules` with every form, `Intl` dates and numbers, no code tied to French.)
  - Plurals with every form a language has, through `Intl.PluralRules`: one, few, many and other (Polish, Russian and Arabic need more than two; Chinese and Japanese need one).
  - Numbers, sizes and dates through `Intl` for every language.
  - Typography rules for each language: French spaces before : ; ? !, «» and „“ quotes, no spaces in Chinese and Japanese.
  - Placeholders that translators can reorder.
  - Nothing in the code tied to one language. For example, the decimal comma in measurement labels is chosen by name for French today.
- **Translation files and checks in the repository.** (done: `src/lib/locales/<code>.json` and `scripts/check-i18n.mjs`, run by `npm run check`.)
  - Move the dictionaries to a format translators and their tools know (JSON or XLIFF), one file per language.
  - Add a check that runs with the tests and lists missing, unused and duplicated strings, plus placeholders that don't match the English.
  - Today this check is a script outside the repository.
- **Layouts that fit every language.**
  - German and Finnish run 30–40 % longer than English; Chinese and Japanese are shorter and taller.
  - Toolbars, bars and dialogs wrap or shorten instead of cutting text off.
  - A smoke mode per language, like today's `french` mode, checks that no English is left and that no control's text is clipped.
- **Choosing the language.** (done: the palette lists each language by its own name; system language with fallbacks; macOS panels follow from the next launch.)
  - The picker lists each language in its own name.
  - The system language is followed, with sensible fallbacks: Portuguese from Portugal or Brazil, and Traditional Chinese for Taiwan and Hong Kong.
  - The macOS menu bar, the system's Open and Save panels and the Windows and Linux installers follow the language too (declared localizations in the app bundle).
- **Right-to-left interface** (wave 3).
  - The layout mirrors: sidebar, toolbar, arrows and the order of the Previous and Next buttons. It uses CSS logical properties throughout.
  - Two-page view follows a document that reads right to left (/Direction /R2L in the PDF).
- **Typing in every script** (done).
  - New text in text boxes, headers and footers, stamps and edited paragraphs comes out right in Chinese, Japanese and Korean, using an installed TrueType font that has those characters.
  - Arabic, Hebrew, Hindi, Thai and the other scripts that join letters or read right to left are put in display order line by line (`unicode-bidi`) and shaped (`rustybuzz`), and the shaped glyphs are written as they are, since PDFium on its own writes characters one by one. Copying the text back gives what was typed in Arabic and Hebrew.
  - Limits: Hindi conjuncts display right but copy as private-use characters (no ToUnicode entry for glyphs the font maps to no character), and editing a run that is already in the document in these scripts is not shaped.
  - Search, selection and read aloud already work in these scripts through PDFium and the system voices.
- **Words written into documents** (done).
  - Labels Feuillet writes into PDFs follow the interface language: stamp presets (APPROVED, DRAFT…), the default watermark, header and footer presets, measurement labels, the headings of exported comments, and the wording of a visible digital signature. Stamps and measurement labels outside WinAnsi use an installed font that has their characters.
  - Limit: the visible signature is drawn in Helvetica, so in Chinese, Japanese and Korean its wording stays English (the name and reason as typed).
  - Read Aloud picks a voice for the document's language when the PDF declares one and no voice is chosen.
- **OCR beyond the Latin alphabet.** Done on macOS: the system's own text recognition (Vision) reads Chinese, Japanese, Korean, Cyrillic, Arabic, Thai and more, with nothing to download, and the text layer uses an installed font that has those scripts. Still to do: Windows, through `Windows.Media.Ocr`, which needs a Windows machine to build and test; Linux keeps the Latin models.
- **Glossary and review.**
  - Keep one glossary of PDF terms per language (annotation, redact, flatten, bookmark, crop) so the same word is used everywhere.
  - Each language is reviewed by a native speaker before its release.
  - The README, release notes and update notes are translated for wave 1.
- **The command line stays in English**, so scripts that read its output keep working; only its help text could be translated later.

## Phase 15 · 3.1 Finishing touches

Goal: round off what 2.3 and 2.4 started, and fix the limits their release notes list.

- **Measurements other apps understand.** Save measurements as standard line, polyline and polygon annotations with a /Measure dictionary, so Acrobat and other viewers show them as measurements, not only as stamps. Show each segment's length on a path, and let a measurement's points be dragged after it is placed.
- **Keep the scale with the file.** Save Set Scale… on the page as a viewport (/VP), so the scale is there the next time the file opens, in Feuillet or elsewhere. Today it lasts only until the document is closed.
- **One page at a time.** A single-page view that moves a page (or a two-page spread) at a time with the arrow keys and Page Down, without scrolling. Today only Present does this.
- **Dates in Feuillet's language.** (done with Phase 14's foundations.) Dates in the Files tab, Document Info and comments follow the language chosen in Feuillet, not the system's.
- **Bates follow-through.** After numbering the open file, the next number moves on as it does for several files, and the dialog remembers the whole setup (bands, size, margin) as well as the counter.
- **HEIC everywhere.** Read HEIC and AVIF photos on Windows and Linux as well, with a decoder built in (libheif or a Rust crate), instead of relying on macOS's `sips`.

## Phase 16 · 3.2 Forms and repeated work

Goal: fill, collect and process many documents without doing each by hand.

- **Form data in and out.** Export a form's values to FDF, XFDF, JSON or CSV, and import them back, so answers can be moved between copies of a form or loaded into a spreadsheet.
- **Fill from a spreadsheet.** Choose a form and a CSV: Feuillet writes one filled copy per row, named from a column, the way a mail merge works. Also in the command line as `feuillet-cli fill`.
- **Field checks and totals.** Number, date and email formats; required fields marked and checked before saving; simple totals and sums between fields, without running JavaScript from the file.
- **Saved action lists.** Record a list of steps (OCR, compress, headers and footers, protect, PDF/A…), give it a name and run it on a folder of files, from the app or with `feuillet-cli run <list>`.
- **Page labels.** Show and edit page labels (i, ii, iii, then 1, 2, 3; or A-1, A-2), use them in Go to Page and in the thumbnails, and write them into the file.
- **Custom redaction patterns.** Search for and redact text by a pattern the user writes (case numbers, client codes), saved for reuse beside the built-in emails, phone numbers, cards and IBANs.

## Phase 17 · 3.3 Sharing and printing

Goal: get documents out of Feuillet in the shape others need.

- **Export pages as images.** Save the chosen pages as PNG or JPEG at a chosen resolution, or copy a page or an area to the clipboard as a picture.
- **Export text.** Save a document's text as plain text or Markdown, in reading order, with OCR text included.
- **Booklets and several pages per sheet.** Print or save 2, 4 or 6 pages per sheet, and booklets that fold in the middle (pages put in order for double-sided printing), from the Print dialog and the command line.
- **A comparison report.** Save Compare's result as a PDF: both versions side by side with the changes marked, and a list of them, to send to someone without Feuillet.
- **Trusted signing times.** Add a time-stamp from a time-stamping server to digital signatures, and the information needed to check them years later (long-term validation), so they stay valid after the certificate expires.
- **Accessibility check.** List what stands in the way of an accessible PDF: no tags, images without alternative text, no document language or title. Let alternative text be added to images, and the language and title set.

## Open decisions

- **Builds for Windows and Linux.** There is no CI, so these need a Windows and a Linux machine, or CI later with a token that has the `workflow` scope.
- **Signing.** macOS notarization needs an Apple Developer account. Windows needs a code-signing certificate, or SmartScreen warns on install. Updates also need an updater key pair.
- **Time-stamping servers.** Trusted signing times need a time-stamping server. Pick a free default (several certificate authorities run one) and let it be changed, or leave the choice to the user.
- **More OCR languages.** Decided: the system's own OCR (Vision on macOS, done; Windows.Media.Ocr on Windows, to do). Linux has no system engine; it keeps the Latin models unless `ocrs` gains models for other scripts.
- **Who translates.** Machine drafts reviewed by native speakers, a paid translation service, or volunteers on a platform such as Weblate or Crowdin (free for open-source projects). The choice decides how fast waves 2 and 3 can come.
- **Translating new features.** From Phase 15 on, each feature's strings go to translators with it, so a release never ships with untranslated text in the wave-1 languages.
- **Full paragraph reflow.** Still a research item, beyond the block editing in Phase 7.
- **A commercial edition.** The license allows one. If it is planned, decide which features it holds.
