//! Printing. On macOS the pages go to PDFKit's print operation: the system
//! print panel with its preview, as in Preview. Elsewhere they open in the
//! system's PDF viewer, to print from there.

/// What printing did: showed the print panel, or opened the pages in the
/// system's viewer.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Printed {
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Panel,
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    Viewer,
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::path::Path;

    use objc2::rc::Retained;
    use objc2::{AllocAnyThread, MainThreadMarker, msg_send};
    use objc2_app_kit::{NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob, NSWindow};
    use objc2_foundation::{NSData, NSString, NSURL};
    use objc2_pdf_kit::{PDFDocument, PDFPrintScalingMode};

    thread_local! {
        /// The pages being printed and their operation, kept alive while the
        /// print sheet is open.
        static RUNNING: RefCell<Option<(Retained<PDFDocument>, Retained<NSPrintOperation>)>> =
            const { RefCell::new(None) };
    }

    /// Shows the print panel as a sheet on `window`; with `to`, prints into
    /// that PDF file instead, without a panel.
    pub fn print(
        mtm: MainThreadMarker,
        pdf: &[u8],
        title: &str,
        window: Option<&NSWindow>,
        to: Option<&Path>,
    ) -> Result<(), String> {
        let data = NSData::with_bytes(pdf);
        let doc = unsafe { PDFDocument::initWithData(PDFDocument::alloc(), &data) }
            .ok_or("could not read the pages to print")?;
        let shared = NSPrintInfo::sharedPrintInfo();
        let info: Retained<NSPrintInfo> = unsafe { msg_send![&*shared, copy] };
        if let Some(path) = to {
            let path = path.to_str().ok_or("the file name is not valid Unicode")?;
            info.setJobDisposition(unsafe { NSPrintSaveJob });
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            unsafe { info.dictionary().insert(NSPrintJobSavingURL, &url) };
        }
        let op = unsafe {
            doc.printOperationForPrintInfo_scalingMode_autoRotate(
                Some(&info),
                PDFPrintScalingMode::PageScaleDownToFit,
                true,
                mtm,
            )
        }
        .ok_or("could not prepare printing")?;
        op.setJobTitle(Some(&NSString::from_str(title)));
        if to.is_some() {
            op.setShowsPrintPanel(false);
            op.setShowsProgressPanel(false);
            return if op.runOperation() { Ok(()) } else { Err("printing failed".into()) };
        }
        match window {
            Some(w) => unsafe {
                op.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                    w,
                    None,
                    None,
                    std::ptr::null_mut(),
                )
            },
            None => {
                op.runOperation();
            }
        }
        RUNNING.with(|r| *r.borrow_mut() = Some((doc, op)));
        Ok(())
    }
}

/// Prints `pdf` titled `title`, from `window`; with `to`, into that PDF file.
pub async fn print(
    window: tauri::WebviewWindow,
    pdf: Vec<u8>,
    title: String,
    to: Option<std::path::PathBuf>,
) -> Result<Printed, String> {
    #[cfg(target_os = "macos")]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let w = window.clone();
        window
            .run_on_main_thread(move || {
                let Some(mtm) = objc2::MainThreadMarker::new() else {
                    let _ = tx.send(Err("not on the main thread".to_string()));
                    return;
                };
                let ns = w.ns_window().ok().map(|p| p as *const objc2_app_kit::NSWindow);
                // SAFETY: Tauri gives the window's live NSWindow, used here on
                // the main thread while the window exists.
                let ns = ns.and_then(|p| unsafe { p.as_ref() });
                let _ = tx.send(mac::print(mtm, &pdf, &title, ns, to.as_deref()));
            })
            .map_err(|e| e.to_string())?;
        tauri::async_runtime::spawn_blocking(move || rx.recv())
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())??;
        Ok(Printed::Panel)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (&window, &title);
        if let Some(path) = to {
            std::fs::write(path, pdf).map_err(|e| e.to_string())?;
            return Ok(Printed::Viewer);
        }
        let file = std::env::temp_dir().join(format!("Feuillet print {}.pdf", std::process::id()));
        std::fs::write(&file, pdf).map_err(|e| e.to_string())?;
        open_file(&file)?;
        Ok(Printed::Viewer)
    }
}

#[cfg(not(target_os = "macos"))]
fn open_file(file: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let mut cmd = std::process::Command::new("explorer.exe");
    #[cfg(not(target_os = "windows"))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(file).spawn().map(|_| ()).map_err(|e| e.to_string())
}
