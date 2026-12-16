# Feuillet

A calm, open-source PDF reader and editor for Windows, macOS and Linux.

A Rust core (`feuillet-core`) owns every PDF operation through [PDFium](https://pdfium.googlesource.com/pdfium/). A light Svelte UI runs inside a [Tauri 2](https://tauri.app) window. See [docs/architecture.md](docs/architecture.md) for the full design and roadmap.

> **Status:** Phase 1 (Foundation) of five. Feuillet opens PDFs, including password-protected ones, and shows their metadata, page sizes and outline. Page display arrives in Phase 2.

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
