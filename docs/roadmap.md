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

## Open decisions

- **Builds for Windows and Linux.** There is no CI, so these need a Windows and a Linux machine, or CI later with a token that has the `workflow` scope.
- **Signing.** macOS notarization needs an Apple Developer account. Windows needs a code-signing certificate, or SmartScreen warns on install. Updates also need an updater key pair.
- **More OCR languages.** The current models read the Latin alphabet only. Other scripts depend on models being available for `ocrs`, or a second engine.
- **Full paragraph reflow.** Still a research item, beyond the block editing in Phase 7.
- **A commercial edition.** The license allows one. If it is planned, decide which features it holds.
