//! Find text across pages.

use std::collections::BTreeMap;

use pdfium_render::prelude::{PdfSearchDirection, PdfSearchOptions};
use serde::{Deserialize, Serialize};

use crate::engine::{DocId, Engine};
use crate::error::{Error, Result};
use crate::geometry::{PageGeometry, Rect};
use crate::text::with_page;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchOptions {
    pub match_case: bool,
    pub whole_word: bool,
}

/// One match. A match that wraps across lines has several rects.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub page: u32,
    pub rects: Vec<Rect>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchResults {
    /// In page order, then reading order.
    pub hits: Vec<SearchHit>,
    /// Geometry of every page with a hit, to place the highlights.
    pub pages: BTreeMap<u32, PageGeometry>,
    /// True when the search stopped at [`MAX_HITS`].
    pub truncated: bool,
}

/// Stop after this many matches; the UI says "1000+".
pub const MAX_HITS: usize = 1000;

/// Pages searched per engine job, so renders and edits can run in between.
const PAGES_PER_JOB: u32 = 16;

impl Engine {
    pub fn search(&self, doc: DocId, query: &str, options: SearchOptions) -> Result<SearchResults> {
        let query = query.trim().to_string();
        let mut results = SearchResults { hits: Vec::new(), pages: BTreeMap::new(), truncated: false };
        if query.is_empty() {
            return Ok(results);
        }
        let count = self.call(move |ws| Ok(ws.doc(doc)?.pdf.pages().len() as u32))?;

        let mut start = 0;
        while start < count && !results.truncated {
            let end = (start + PAGES_PER_JOB).min(count);
            let room = MAX_HITS - results.hits.len();
            let q = query.clone();
            let chunk = self.call(move |ws| {
                let mut out = Vec::new();
                for index in start..end {
                    let page_hits = with_page(ws, doc, index, |page| search_page(page, &q, options))?;
                    if !page_hits.1.is_empty() {
                        out.push((index, page_hits.0, page_hits.1));
                    }
                    if out.iter().map(|(_, _, h)| h.len()).sum::<usize>() >= room {
                        break;
                    }
                }
                Ok(out)
            })?;
            for (index, geometry, rects) in chunk {
                results.pages.insert(index, geometry);
                for r in rects {
                    if results.hits.len() == MAX_HITS {
                        results.truncated = true;
                        break;
                    }
                    results.hits.push(SearchHit { page: index, rects: r });
                }
            }
            start = end;
        }
        Ok(results)
    }
}

fn search_page(
    page: &pdfium_render::prelude::PdfPage<'_>,
    query: &str,
    options: SearchOptions,
) -> Result<(PageGeometry, Vec<Vec<Rect>>)> {
    let text = page.text()?;
    let opts = PdfSearchOptions::new().match_case(options.match_case).match_whole_word(options.whole_word);
    let search = text.search(query, &opts).map_err(|e| Error::InvalidRequest(format!("{e:?}")))?;
    let hits = search
        .iter(PdfSearchDirection::SearchForward)
        .take(MAX_HITS + 1)
        .map(|segments| segments.iter().map(|s| Rect::from(s.bounds())).collect())
        .collect();
    Ok((PageGeometry::of(page), hits))
}
