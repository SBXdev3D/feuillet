//! The `feuillet://` protocol: page images as URLs.
//!
//! `feuillet://localhost/doc/{id}/page/{n}?scale={s}&rev={r}[&tx={x}&ty={y}][&preview=1]`
//! (on Windows the webview sees `http://feuillet.localhost/...`).
//!
//! The webview loads, caches and decodes these like any image. Each request
//! runs on a blocking thread so slow renders never hold up the UI.

use feuillet_core::{Error, RenderRequest};
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{AppHandle, Manager, UriSchemeContext, UriSchemeResponder, Wry};

use crate::state::AppState;

pub const SCHEME: &str = "feuillet";

pub fn handle(ctx: UriSchemeContext<'_, Wry>, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let app = ctx.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || responder.respond(respond(&app, &request)));
}

fn respond(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    let req = match parse(request.uri().path(), request.uri().query().unwrap_or("")) {
        Some(req) => req,
        None => return status(StatusCode::BAD_REQUEST, "bad page image URL"),
    };
    let engine = match app.state::<AppState>().engine() {
        Ok(engine) => engine,
        Err(err) => return status(StatusCode::SERVICE_UNAVAILABLE, &err.to_string()),
    };
    match engine.render(&req) {
        Ok(tile) => Response::builder()
            .header(header::CONTENT_TYPE, "image/png")
            // The URL names the revision and scale, so the bytes never change.
            .header(header::CACHE_CONTROL, "max-age=31536000, immutable")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
            .body(tile.png.clone())
            .unwrap_or_else(|_| status(StatusCode::INTERNAL_SERVER_ERROR, "response")),
        // Not an error: the page scrolled away. 503 is not cached, so the
        // image loads again if the page comes back.
        Err(Error::Cancelled) => status(StatusCode::SERVICE_UNAVAILABLE, "cancelled"),
        Err(err @ (Error::UnknownDocument(_) | Error::PageOutOfRange { .. })) => {
            status(StatusCode::NOT_FOUND, &err.to_string())
        }
        Err(err @ Error::InvalidRequest(_)) => status(StatusCode::BAD_REQUEST, &err.to_string()),
        Err(err) => status(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
    }
}

fn status(code: StatusCode, message: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(code)
        .header(header::CONTENT_TYPE, "text/plain")
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(message.as_bytes().to_vec())
        .expect("static response")
}

/// Parses `/doc/{id}/page/{n}` and its query string.
fn parse(path: &str, query: &str) -> Option<RenderRequest> {
    let mut parts = path.trim_matches('/').split('/');
    let (Some("doc"), Some(doc), Some("page"), Some(page), None) =
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    let mut req = RenderRequest {
        doc: doc.parse().ok()?,
        page: page.parse().ok()?,
        rev: 0,
        scale: 1.0,
        tile: None,
        preview: false,
        colors: Default::default(),
    };
    let (mut tx, mut ty) = (None, None);
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "scale" => req.scale = value.parse().ok()?,
            "rev" => req.rev = value.parse().ok()?,
            "tx" => tx = Some(value.parse().ok()?),
            "ty" => ty = Some(value.parse().ok()?),
            "preview" => req.preview = value == "1",
            "colors" => req.colors = feuillet_core::PageColors::parse(value)?,
            _ => {} // unknown keys (cache busters, retries) are ignored
        }
    }
    req.tile = match (tx, ty) {
        (Some(x), Some(y)) => Some((x, y)),
        (None, None) => None,
        _ => return None,
    };
    Some(req)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn parses_page_urls() {
        let r = parse("/doc/3/page/12", "scale=1.5&rev=4&preview=1&retry=2").unwrap();
        assert_eq!((r.doc, r.page, r.rev, r.scale, r.tile, r.preview), (3, 12, 4, 1.5, None, true));

        let r = parse("/doc/1/page/0/", "scale=8&tx=2&ty=5").unwrap();
        assert_eq!(r.tile, Some((2, 5)));

        assert!(parse("/doc/1/page/0", "scale=8&tx=2").is_none(), "half a tile");
        assert!(parse("/doc/x/page/0", "").is_none());
        assert!(parse("/doc/1/page/0/extra", "").is_none());
        assert!(parse("/doc/1/page/0", "scale=big").is_none());
        assert_eq!(
            parse("/doc/1/page/0", "scale=1&colors=sepia").unwrap().colors,
            feuillet_core::PageColors::Sepia
        );
        assert_eq!(parse("/doc/1/page/0", "scale=1").unwrap().colors, feuillet_core::PageColors::Normal);
        assert!(parse("/doc/1/page/0", "scale=1&colors=pink").is_none());
    }
}
