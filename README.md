# Feuillet

A calm, open-source PDF reader and editor for Windows, macOS and Linux.

A Rust core (`feuillet-core`) owns every PDF operation through [PDFium](https://pdfium.googlesource.com/pdfium/). A light Svelte UI runs inside a [Tauri 2](https://tauri.app) window. See [docs/architecture.md](docs/architecture.md) for the full design and roadmap.

> **Status:** Phase 2 (Viewer) of five. Feuillet opens PDFs, including password-protected ones. It shows pages with fast scrolling and zoom, selectable text, search, thumbnails and the outline. Annotations, undo and saving come in Phase 3.

## Keyboard

| Keys | Action |
| --- | --- |
| ⌘/Ctrl+O | Open a PDF |
| ⌘/Ctrl+F | Find; Enter / Shift+Enter for next / previous; Esc closes |
| ⌘/Ctrl + / − | Zoom in / out; ⌘/Ctrl+wheel or pinch zooms at the pointer |
| ⌘/Ctrl+0 | Actual size; ⌘/Ctrl+9 fits the width |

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
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
npm run check                          # svelte-check + TypeScript
```

The core tests generate their own PDFs, including encrypted ones, so the repo ships no sample files. Set `FEUILLET_PDFIUM` to use a PDFium library somewhere other than `vendor/pdfium/`.

For a scripted UI walk-through in a debug build (search, selection, 600 % tiles, page jumps), run the app with `FEUILLET_SMOKE=1`. Each step logs a `feuillet ui [smoke]` line to the terminal.

## Building installers

```sh
npm run tauri build
```

The repo doesn't include CI workflows yet.

## Layout

```text
crates/feuillet-core/   PDF engine: no UI, no Tauri
src-tauri/              app shell: commands and PDFium loading
src/                    Svelte UI
scripts/                PDFium download scripts
docs/                   architecture and roadmap
```

## License

Apache-2.0. PDFium is distributed under its own BSD-style license, bundled with the app as `PDFIUM-LICENSE`.
