# pdfium-render 0.9.7, vendored

This is [pdfium-render](https://github.com/ajrcarey/pdfium-render) 0.9.7, from crates.io, under its own MIT/Apache-2.0 license (`LICENSE.md`).

Feuillet needs parts of the PDFium C API that the crate does not wrap: annotation appearance streams, ink lists, border widths and form actions. The crate keeps its PDFium handles private, so it is vendored with one small patch.

## Changes from upstream

- `src/lib.rs`: `#![allow(warnings, clippy::all)]` at the top, and a new `pub mod raw` exposes the loaded bindings and the raw `FPDF_DOCUMENT`, `FPDF_FORMHANDLE`, `FPDF_PAGE` and `FPDF_ANNOTATION` handles, plus the bindgen types. The `bindgen` module now includes only the `pdfium_8179` bindings.
- `rustfmt.toml`: turns formatting off, so `cargo fmt --all` leaves upstream code as it is.
- Removed: `.github/` (upstream CI), the bindgen files for every other PDFium version, `include/` (C headers, used only by the `bindings` feature) and `test/`.

## Updating

1. Copy the new release from `~/.cargo/registry/src/*/pdfium-render-<version>`.
2. Delete the same files and reapply the `raw` module.
3. Keep the `pdfium_*` feature in step with `PDFIUM_BUILD` in `scripts/fetch-pdfium.*`.
