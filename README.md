# Feuillet

A calm, open-source PDF reader and editor for Windows, macOS and Linux.

A Rust core (`feuillet-core`) owns every PDF operation through [PDFium](https://pdfium.googlesource.com/pdfium/). A light Svelte UI runs inside a [Tauri 2](https://tauri.app) window. See [docs/architecture.md](docs/architecture.md) for the full design and roadmap.

> **Status:** 1.0, with 1.1 in progress. The plan is in [docs/roadmap.md](docs/roadmap.md).

## What it does

- **Read.** Open PDFs, including password-protected ones. Scrolling and zoom are fast, with sharp tiles up to 1600 %. Text is selectable, and there is search, thumbnails and the outline. Dark Pages and Sepia Pages in the palette redraw text and line art in those tones while photos keep their colours; the choice is kept, and is separate from the app's light or dark look. Form fields stay light on dark pages so their values can be read. Two Pages shows facing pages side by side, and Two Pages, Cover Alone puts the first page alone on the right as in a printed book; Single Page goes back. The choice is kept.
- **Attached files.** The Files tab in the sidebar lists the files embedded in the document with their size and date. Each can be saved or removed, and Attach… adds more (as undoable edits). Opening an attached PDF shows it in a new tab. Other files open in their own app after a warning, marked as downloaded so the system checks them first. Programs, scripts, installers and macro-enabled Office files are only offered for saving.
- **Present.** Present (⇧⌘↩, F5 elsewhere) shows one page at a time, fitted to the screen on black. Space, the arrow keys, Page Down and Page Up (what slide clickers send) or a click move through the pages. Home and End jump to the first and last page, B or . blacks the screen out, and Esc stops on the page shown. Enter Full Screen (⌃⌘F, F11 elsewhere) is in the palette too; in full screen the toolbar hides until the pointer reaches the top edge or Tab moves into it.
- **Crop.** Crop Pages (command palette) puts a box on the current page, starting around its content: drag it, its handles, or draw a new one (arrow keys move it, with Alt they resize it). Crop applies it to this page, all pages or a range; Trim White Margins cuts each chosen page to its own content with a little white; Show Whole Page undoes any crop. Crops can be undone, and a crop hides content without removing it (use redaction for that).
- **Measure.** Measure… (command palette) clicks out a distance, a perimeter or an area on drawings and plans, with the value shown live. Shift keeps lines level, upright or at 45°; a path or area ends with a double-click or Enter, Backspace takes back a point and Esc cancels. The scale comes from the drawing when the page declares one (the viewports CAD programs write), from Set Scale… (click a length you know and type its real size), or is the paper at actual size in mm, cm, in or pt. Each measurement is saved as an annotation that shows its value and carries it as its comment in other readers; it can be moved, deleted and undone.
- **Read aloud.** Read Aloud (⇧⌘U, Ctrl+Shift+U elsewhere, or the palette) reads the selection, or the page from the top of the window, with the system's voices, and highlights each word as it is read. While its bar is open, clicking a word reads from there; the bar pauses, picks the voice and the speed (both kept), and Esc stops. With no voice chosen, a document that declares its language is read by a system voice for that language. The view follows the reading until you scroll elsewhere. Pages without text (scans before Recognize Text) are skipped.
- **Annotate.**
  - Highlight, underline, strike out or squiggle text.
  - Add notes and text boxes.
  - Draw freehand, rectangles, ellipses and arrows.
  - Move, restyle and delete annotations, including ones made in other apps.
- **Fill forms.** Text fields, checkboxes, radio buttons and choice lists can be filled in place.
- **Organise pages.** From the thumbnails:
  - rotate, delete or insert blank pages
  - make pages from images: New PDF from Images (palette, or the start screen) and Insert Images take JPEG, PNG, GIF, WebP and HEIC (HEIC through macOS), one image per page, at each image's own size or on A4, Letter, Legal or A5 pages (turned to suit, the whole image or filling the page, with a margin). JPEGs go in without re-encoding and are turned upright as the camera recorded
  - drag pages into a new order
  - insert pages from another PDF
  - save chosen pages as a new file
- **Edit content.**
  - Change a line of existing text in place. If its embedded font lacks a character, Feuillet offers to redraw the line in a system font.
  - Add text that is part of the page, not an annotation. Text outside WinAnsi, such as Greek, Cyrillic or CJK, uses an installed font that has those characters, embedded with only the characters used. Arabic, Hebrew, Hindi, Thai and other scripts that join letters or read right to left are shaped and ordered as they should read.
  - Place, move and resize images (PNG, JPEG, GIF or WebP).
  - White out an area.
  - Headers, footers, page numbers and watermarks (Pages › Headers, Footers & Watermark): text at the left, centre or right of the top and bottom of every page or a range, with `{page}`, `{pages}`, `{date}`, `{file}` and `{title}`, and a rotated, see-through watermark behind or over the content. It is part of the page, so it prints; applying again replaces it, and it can be removed.
  - Bates numbering (same dialog): `{bates}` shows a prefix, a zero-padded counter and a suffix (ACME-00990). **Number Several Files…** numbers PDFs in order into a folder you choose, the counter running on from one file to the next, and lists each file's first and last number.
  - Sign with Digital ID (command palette): a certificate signature (PAdES, CMS with SHA-256) from a .p12 or .pfx digital ID with an RSA, P-256 or P-384 key, visible in a corner of the current page or invisible, with an optional reason and location. You can also create a self-signed digital ID there. Signing saves a signed copy, which opens in its own tab; the last ID used is remembered, never its password.
  - Signed files show a bar with their signatures' status, and the details on demand: who signed and when, whether the signed content is intact, and whether the file changed after signing. Saving a signed file appends the changes, so its signatures stay valid. Certificates are not checked against trusted authorities or for revocation.
  - Recognize Text (OCR, in the command palette): makes scanned pages searchable and lets you select and copy their text, with an invisible text layer; the pages look the same. Pages that already have text are skipped. For the Latin alphabet, the models (12.2 MB) are downloaded once from Feuillet's GitHub releases and checked against their SHA-256. On macOS, other scripts (Chinese, Japanese, Korean, Cyrillic, Arabic, Thai…) are read by the system's own text recognition, with nothing to download: pick the language of the text in the dialog; it starts on the document's language when that isn't written in the Latin alphabet. They come from [Ocrs](https://github.com/robertknight/ocrs-models), trained on Google Research's HierText dataset, and are licensed CC BY-SA 4.0.
  - PDF/A Archive (command palette): checks the document against PDF/A-2b, the standard for keeping documents readable for decades, and lists what keeps it from conforming. Converting embeds a system font for each standard font that isn't embedded, adds the sRGB colour profile and the PDF/A label (XMP metadata matching the document's properties), and removes scripts, attachments, actions that launch or play things, and media annotations; the pages look the same, and it can be undone. Files with CMYK colours, a password, annotations without an appearance or fonts no installed font can stand in for are not converted, and the dialog says why. The check covers the usual problems; it is not a full validator.
  - Tabs: every document you open gets a tab (opening one that is already open switches to it). Each keeps its page, zoom, edits and undo. Switch with a click, Ctrl+Tab, or ⇧⌘] and ⇧⌘[ on a Mac; close one with its × or a middle-click. Closing the window asks about each document with unsaved changes.
  - Side by Side: another open document beside the active one, read only, following its page (In step), with Swap to edit the other one.
  - Compare Documents (command palette, or Compare in the Side by Side pane): what changed from the document on the left to the one beside it. Deleted and replaced text is marked in red on the left, added text in green on the right, and areas that look different without any change of text (drawings, images, moved content) are outlined in amber; added and removed pages are framed. Text is compared as one stream of words, so changes are found even when text moves to another page, and pages are matched up by their text. The bar above the pages steps through the changes (⌥↓ and ⌥↑) and shows both places; after either document is edited, Compare Again brings it up to date.
  - Print (⌘P): all pages, the current one or ranges, with or without annotations. On macOS the system print panel follows, with its preview, printer, copies and paper; pages print as vectors, as in Preview. On Windows and Linux the pages open in your PDF viewer to print from there (untested so far).
  - Flatten Annotations (command palette): annotations, stamps, signatures and form fields become part of the pages, as they print. Undoable until the document is closed.
  - Form fields: the Form tool (F) adds a text field (one line or several), checkbox, dropdown or list by dragging a box, or by clicking for one of the usual size. Give it a name, options and whether it's required; click a field to change or delete it. Other readers fill the fields too; they are filled here with the Select tool.
  - Links: click one to follow it (pages in the document; web and e-mail links open in your browser or mail app). The Link tool (L) adds a link by dragging a box and choosing a page or web address, and changes or deletes one you click.
  - Bookmarks: Edit Bookmarks in the Outline tab adds a bookmark for the page you're on, renames, reorders, nests and retargets them, or deletes them. Bookmarks you don't retarget keep their original target and style.
  - Comments (sidebar): every annotation in threads with its replies, filters by type and author, replies written in place, and export of what is shown as Markdown or CSV. New annotations and replies carry your name, which defaults to your account's name (Change it at the top of the panel). Replies are standard PDF replies (/IRT), so other readers show them in the same threads; deleting an annotation deletes its replies.
  - Sign and stamp (G): a signature drawn, typed in a handwriting font or taken from an image, saved on this computer for reuse, placed with a click or a dragged box; stamps (Approved, Draft, Confidential, Rejected, Final, or any text). Both are annotations: move them with Select, delete them, or make them part of the page with Flatten Annotations. Placed signatures are images, not certified digital signatures.
  - Split into Files (Pages): each range, or every N pages, becomes its own file in a folder you choose; existing files are never overwritten.
  - Compress (File): images with more detail than their size on the page needs are downsampled (Screen 96, Standard 150 or Print 300 dpi) and stored as JPEG, or kept lossless when that is about as small; an image used on many pages stays one image. A 150 MB scan of 50 pages became 30 MB.
  - Edit a paragraph: clicking text that belongs to a block of lines opens the whole block. The new text is wrapped to the block's width, in the same font, size, colour and line spacing. Text after the block is not moved, so a block that grows can overlap it; Feuillet says when a paragraph gained lines.
  - Redact an area: the text underneath is removed character by character, including text drawn by form XObjects, along with images and drawings entirely inside the area, form fields with their values, and annotations over it. Then a black box is drawn. What was removed is gone from the file too, not only from the page. Before applying a redaction, Feuillet checks the result and refuses if any text would survive; it then offers to turn the page into an image instead.
  - Find and Redact: look for words, email addresses, phone numbers, card numbers or IBANs across the document, review each match on its page, untick the ones to keep, and redact the rest as one undo step.
  - Password Protection (command palette): a password to open the file, and limits on printing, copying and changes with a separate permissions password, encrypted with AES-256 when you save; or no protection at all. Files whose owner set limits need their permissions password before their protection can change, and signed files keep theirs (changing it would break the signatures).
  - Remove Hidden Data (File, or Document Info): metadata, XMP, private app data and thumbnails; attached files; JavaScript and actions that launch apps or send data; content in hidden layers. Each kind shows what was found and can be kept. Saving always writes the whole file afresh, so earlier versions appended by other apps never survive.
  - Redact as image: the page becomes a 200 dpi image with the boxes burned in, so nothing under them survives, not even drawings or text inside pictures. The page's text is no longer selectable.
- **Undo and save.** Every change is one undo step. Saving is atomic, and closing with unsaved changes asks first. Saved files leave out what nothing refers to any more, such as deleted pages and removed images.
- **Command palette.** ⌘/Ctrl+K reaches every action by name.
- **Updates (macOS).** Once a day at launch, Feuillet looks for a newer release on GitHub and offers to install it; Check for Updates… in the palette looks at any time. Updates are signed with Feuillet's own update key and refused if the signature doesn't match. Before restarting, unsaved changes are asked about as when quitting.
- **Opening files.** Double-click a PDF, use "Open With", or drop one on the window. Opening a second file reuses the window. Recent files are listed on the start screen and in the palette, and each reopens at the page and zoom it was left at. A damaged file that cannot be opened as it is (cut off, with a lost trailer, or with junk before its header) is repaired in memory: the pages that survive open, a notice says so, and saving writes a sound copy. The command-line tool repairs its inputs the same way and says so.

### Accessibility

- Every control has a name for screen readers; pages, annotations and page objects are announced with what they are (for example "Note by Ada: Check the totals"), and moves and other results are read out.
- Annotations and page objects can be reached, edited, moved, resized and deleted from the keyboard (see Keyboard).
- High contrast follows the system's Increase Contrast setting; Turn High Contrast On or Off in the command palette overrides it. Windows' forced colours are respected, and animations stop when the system asks for reduced motion.

### Language

- The interface is in English, French, German, Spanish, Italian, Portuguese (Brazil and Portugal), Dutch, Swedish, Danish, Norwegian, Finnish, Polish, Russian, Ukrainian, Czech, Turkish, Indonesian, Vietnamese, Chinese (Simplified and Traditional), Japanese and Korean, with more languages coming (see the roadmap). It follows the system's language the first time; each language is listed in the command palette under its own name (Français, English…) and switching is immediate and remembered. On macOS, the system's Open and Save panels follow the choice from the next launch.
- Numbers and dates are written the way the chosen language writes them (2,5 Mo; 1 450 pages; 24 déc. 2026). Engine messages are translated, including those with details such as a page out of range or why a redaction or a signature check failed; only rare technical errors (file system and PDFium failures) stay in English. Comments exported to Markdown or CSV use the interface's language for their headings and file name.

### Known limits

- Redaction covers, but cannot remove, vector drawings and images that reach outside the area, and it cannot remove text inside pictures. The notice after redacting says when that happened; use Redact as image for those pages.
- Editing page content rewrites the page's content stream. Objects keep their colours (CMYK, spot, Lab, ICC-based) and tagged-PDF marked content. New or redrawn objects, such as the rest of a partly redacted line, are written in RGB.

## Keyboard

| Keys | Action |
| --- | --- |
| ⌘/Ctrl+O | Open a PDF |
| ⌘/Ctrl+F | Find; Enter / Shift+Enter for next / previous; Esc closes |
| ⌘/Ctrl + / − | Zoom in / out; ⌘/Ctrl+wheel or pinch zooms at the pointer |
| ⌘/Ctrl+0 | Actual size; ⌘/Ctrl+9 fits the width |
| ⌘/Ctrl+S, ⇧⌘/Ctrl+S | Save, Save As |
| ⌘/Ctrl+Z, ⇧⌘/Ctrl+Z | Undo, redo (Ctrl+Y also redoes on Windows and Linux) |
| ⌘/Ctrl+K | Command palette |
| V, H, D, T, N | Select, Markup, Draw, Text box, Note |
| E, I, R, G, L | Edit content, Image, Redact (Redact and White out share R), Sign & stamp, Link |
| Delete or Backspace | Delete the selected annotation or image; double-click an annotation to edit its text |
| Delete in thumbnails | Delete the picked pages; ⌘A picks every page, ⌘-click and Shift-click pick several |
| Tab in a form | Move to the next field; Return commits a text field, Esc reverts it |
| Esc | Clear the selection, then go back to Select |
| Tab on a page | With Select, reaches each annotation; with Edit content, each text run and image. Enter edits its text, arrow keys move it by a point (10 with Shift), + and − resize an image, Delete removes it |
| Arrow keys in a choice | Move between the options of a group, such as the markup styles or the colours |
| ⌥↓, ⌥↑ | Next and previous change while comparing |

## Prerequisites

- [Rust](https://rustup.rs) (stable)
- [Node.js](https://nodejs.org) LTS
- Platform webview dependencies for Tauri: see [Tauri prerequisites](https://tauri.app/start/prerequisites/). On Linux this means `libwebkit2gtk-4.1-dev` and related packages.

## Getting started

```sh
# 1. Download the PDFium library for your platform into vendor/pdfium/
scripts/fetch-pdfium.sh          # macOS / Linux
scripts\fetch-pdfium.ps1         # Windows (PowerShell)

# 2. Install UI dependencies
npm install

# 3. Run the app with hot reload
npm run tauri dev
```

Pass a PDF path to open it on launch: `npm run tauri dev -- -- path/to/file.pdf`.

## Tests and checks

```sh
cargo test -p feuillet-core            # core, against the real PDFium
cargo test -p feuillet-cli             # the command-line tool, run as a program
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run check                          # svelte-check + TypeScript
```

The OCR tests run only when `FEUILLET_OCR_MODELS` names a folder holding `text-detection.onnx` and `text-recognition.onnx` (from the `ocr-models-1` release); without it they are skipped. Likewise, the test that reads Cyrillic and Chinese through macOS's Vision runs only with `FEUILLET_VISION_TEST=1`.

The core tests generate their own PDFs, including encrypted ones, so the repo ships no sample files. Set `FEUILLET_PDFIUM` to use a PDFium library somewhere other than `vendor/pdfium/`.

For a scripted UI walk-through in a debug build, run `scripts/smoke.sh <mode> <file.pdf> [log] [seconds]`. It prints each step, stops the app and everything it started when the mode finishes, fails or runs past the time limit (180 s by default; the last step reached is shown), and exits with 0 only when the mode finished. Runs get a throwaway settings folder (`FEUILLET_CONFIG_DIR`), so your recent files, signature and digital IDs are left alone. Set `FEUILLET_SMOKE_PORT` (say 1430) to run beside a Feuillet already started with `npm run tauri dev`; scripted runs skip the one-window-only check. The modes, also usable directly by running the app with `FEUILLET_SMOKE=viewer` (search, selection, 600 % tiles, page jumps) `FEUILLET_SMOKE=edit:/tmp/out.pdf` (every annotation tool, undo and redo, then Save As to that path) `FEUILLET_SMOKE=forms:/tmp/out.pdf` on a form (fills every field, then rotates, inserts, drags and deletes pages, undoes, and saves) or `FEUILLET_SMOKE=content:/tmp/out.pdf` (edits and adds text, places `pic.png` from the same folder, moves it, whites out, redacts, runs a command from the palette, finds and redacts a word on every page, redacts a page as an image, edits a paragraph, and saves) `FEUILLET_SMOKE=marks:/tmp/out.pdf` (page numbers and a watermark on every page, then save), `FEUILLET_SMOKE=tools:/tmp/folder` (split every 10 pages into that folder, then compress), `FEUILLET_SMOKE=sign:/tmp/out.pdf` (draws in the signature dialog without saving, places a stamp and a test signature, moves it, saves), `FEUILLET_SMOKE=comments:/tmp/folder` (notes by two authors, a reply typed in the panel, filters, export into that folder, deleting a thread; your author name is put back), `FEUILLET_SMOKE=links:/tmp/out.pdf` (bookmarks added, renamed, nested and undone; a page link and a web link drawn; the page link followed; saves), `FEUILLET_SMOKE=a11y` (high contrast on and off; a note reached, moved and deleted with the keyboard; a page object moved; arrow keys in a choice; checks every control has a name), `FEUILLET_SMOKE=compare:/path/copy.pdf` (opens a copy of the file, deletes its page 5 and adds a line, compares from the palette, steps through the changes, edits the left one and compares again), `FEUILLET_SMOKE=pdfa:/folder` (PDF/A Archive: lists the issues, converts, checks again, saves a copy into that folder, undoes), `FEUILLET_SMOKE=fields` (the Form tool: adds, fills, edits, deletes and undoes fields), `FEUILLET_SMOKE=digisign:/folder` (creates a digital ID and a signed copy in that folder, checks the dialog and the signatures bar, then saves a change and checks the signature still holds), `FEUILLET_SMOKE=ocr:word` (on a scanned file: downloads the models if needed, cancels a run, recognizes every page and searches for that word, then checks a second run skips every page; `ocr:word:ru-RU` reads with the system's engine in that language instead), `FEUILLET_SMOKE=tabs:/path/other.pdf` (opens a second tab; switching keeps each tab's page, edits and undo; side by side in step, swapped; closing a tab), `FEUILLET_SMOKE=print:/tmp/printed.pdf` (the Print dialog checked and cancelled; pages 2-3 printed through the system into that file with no panel, or `print:sheet` to open the real print sheet; flatten and undo) `FEUILLET_SMOKE=sanitize:/tmp/out.pdf` (Remove Hidden Data from the palette, undo, redo, save), `FEUILLET_SMOKE=lang:fr` (or any language code; `french` still works: switches language from the palette, checks the window and four dialogs for English left over and cut-off text, plurals, numbers and engine errors, then switches back) `FEUILLET_SMOKE=attachments:/folder` (with `table.csv`, `run.sh` and `inner.pdf` in that folder: attaches them, refuses to open the script, opens the PDF in a tab, saves copies into `/folder/out`, removes one and undoes), `FEUILLET_SMOKE=spreads` (both two-page views from the palette: where the pages sit around the spine, both pages of a row drawn, the page kept when switching), `FEUILLET_SMOKE=present` (presents from the palette, steps with clicker and keyboard keys, blacks out, clicks and stops; native full screen holds only with the app in front, which a run started from a terminal is not), `FEUILLET_SMOKE=measure` (a distance at actual size, an area, a scale set from a known length, undo), `FEUILLET_SMOKE=bates:/folder` (with `a.pdf`, `b.pdf` and `c.pdf` and an empty `out` folder there: a Bates number on the open file, then the three files numbered into `out` with the counter running on), `FEUILLET_SMOKE=images:/folder` (with `wide.png`, `wide.jpg` and `tall.heic` in that folder: a new PDF on A4 with the images reordered, then two inserted at their own size and undone), `FEUILLET_SMOKE=crop` (Crop Pages: the box resized by a handle, one page and a range cropped, every page trimmed, the whole pages shown again, undone, Esc), `FEUILLET_SMOKE=protect:/tmp/locked.pdf` (Password Protection: an open password and no printing, saved to that file, reopened through the password prompt, then unlocked with the permissions password and removed), `FEUILLET_SMOKE=speech` (Read Aloud with the voice silenced: the shortcut, word highlighting, pause and resume, the view left alone when scrolled away, a click on a word, the speed, a selection read to its end, Esc), `FEUILLET_SMOKE=colors` (dark, sepia and normal pages from the palette, checking the page images and thumbnails follow and the choice is kept), `FEUILLET_SMOKE=opened` (reports the page count, any notice such as a repair, and whether page 1 drew) or `FEUILLET_SMOKE=updates` with `FEUILLET_SMOKE_CONFIG` naming a local update endpoint (finds the update and downloads it, checking its signature, without installing). Each step logs a `feuillet ui [smoke]` line to the terminal.

## Command-line tool

`feuillet-cli` does the common whole-file jobs with the same engine, without opening the app:

```sh
cargo install --path crates/feuillet-cli        # or: cargo run -p feuillet-cli -- <command>

feuillet-cli info report.pdf
feuillet-cli merge a.pdf b.pdf c.pdf -o all.pdf
feuillet-cli extract report.pdf 1-3,8,10- -o picked.pdf
feuillet-cli split report.pdf --every 10 -o parts/       # or --ranges "1-3;4-10;11-"
feuillet-cli rotate scan.pdf 90 --pages 2-4 --in-place
feuillet-cli redact contract.pdf --text "Project Falcon" --emails --phones -o public.pdf
feuillet-cli flatten form.pdf -o filled.pdf
feuillet-cli compress big.pdf --dpi 150 -o smaller.pdf
feuillet-cli ocr scan.pdf -o searchable.pdf             # pages that already have text are left alone
feuillet-cli pdfa report.pdf --check                    # or -o archive.pdf to convert to PDF/A-2b
feuillet-cli compare v1.pdf v2.pdf --text-only          # what changed, page by page
feuillet-cli marks report.pdf --footer-center "Page {page} of {pages}" --watermark DRAFT -o marked.pdf
feuillet-cli marks a.pdf b.pdf c.pdf --bates ACME- --bates-start 990 --output-dir numbered/
feuillet-cli protect report.pdf --open-password - --permissions-password - --no-print -o locked.pdf
feuillet-cli images IMG_01.heic IMG_02.jpg --page a4 --margin 18 -o photos.pdf   # or --into doc.pdf --after 3
```

Pages are counted from 1; `10-` runs to the end and `last` is the last page. Every command writes a new file with `-o` (and refuses to replace one without `--force`) or changes the input with `--in-place`. `redact --dry-run` lists what would be removed and writes nothing; redaction removes the text and what lies under it for good. Protected files take `--password`. The tool looks for PDFium in `--pdfium`, `FEUILLET_PDFIUM`, next to itself, in `/Applications/Feuillet.app` on a Mac, and in the repository's `vendor/pdfium/`. `feuillet-cli help <command>` lists each command's options.

`ocr` uses the models the app downloads on first use (Recognize Text); point it at another copy with `--models` or `FEUILLET_OCR_MODELS`. `pdfa --check` exits with an error when the file does not conform. `marks` fills `{page}`, `{pages}`, `{date}`, `{file}`, `{title}` and `{bates}`; with several files it writes copies to `--output-dir` and the Bates counter runs on from one file to the next. A password given to `protect` as `-` is read from standard input, so it stays out of the shell history. HEIC photos are converted with macOS's `sips`.

## Building installers

```sh
npm run tauri build
```

On macOS, `npm run tauri build -- --bundles app,dmg` makes `Feuillet.app` and a `.dmg` under `target/release/bundle/`. They are not signed yet, so macOS asks for confirmation the first time the app opens: Control-click it and choose Open. Windows and Linux installers have to be built on those systems; the repo doesn't include CI workflows yet.

To publish a macOS update, tag the release on GitHub, then run `scripts/release-mac.sh --upload`. It builds the app and `.dmg`, signs the update archive with the private key in `~/.tauri/feuillet-updater.key` (or `FEUILLET_UPDATER_KEY`), writes `latest.json` and attaches all four files to release `v<version>`. Installed copies read `latest.json` from the newest release. Keep a backup of the private key: without it, no update can be signed for copies already installed. Only Apple silicon builds are made on this Mac, so Intel Macs see no updates yet.

To check that opening from the system works, run `open -a target/release/bundle/macos/Feuillet.app some.pdf`. It sends the same event as a double-click in the Finder.

## Layout

```text
crates/feuillet-core/   PDF engine: no UI, no Tauri
crates/feuillet-cli/    command-line tool on the engine
src-tauri/              app shell: commands and PDFium loading
src/                    Svelte UI
scripts/                PDFium download scripts
docs/                   architecture and roadmap
```

## License

Apache-2.0. PDFium is distributed under its own BSD-style license, bundled with the app as `PDFIUM-LICENSE`.
