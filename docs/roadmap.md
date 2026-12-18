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

## Open decisions

- **Builds for Windows and Linux.** There is no CI, so these need a Windows and a Linux machine, or CI later with a token that has the `workflow` scope.
- **Signing.** macOS notarization needs an Apple Developer account. Windows needs a code-signing certificate, or SmartScreen warns on install. Updates also need an updater key pair.
- **A commercial edition.** The license allows one. If it is planned, decide which features it holds.
