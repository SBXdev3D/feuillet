//! Interactive forms: list fields and set their values.
//!
//! Values are set through PDFium's form-fill interface, the way a user would:
//! focus the field and replace its text, click a checkbox or radio button, pick
//! an option. PDFium then updates the value, regenerates the field's
//! appearance and keeps radio groups consistent, so other readers show the
//! same thing.

use std::collections::BTreeMap;

use pdfium_render::raw::{self, *};
use serde::{Deserialize, Serialize};

use crate::annotate::with_raw_page;
use crate::engine::{DocId, Engine, OpenDocument};
use crate::error::{Error, Result};
use crate::ffi::{RawPage, read_utf16, wide};
use crate::geometry::{PageGeometry, Rect};
use crate::history::Edited;

const PAGES_PER_JOB: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FieldKind {
    Text,
    Checkbox,
    Radio,
    ComboBox,
    ListBox,
    Button,
    Signature,
    Unknown,
}

/// One place a field appears on a page.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Widget {
    pub page: u32,
    /// Index in the page's annotation list.
    pub index: u32,
    pub rect: Rect,
    /// For checkboxes and radio buttons: the value this widget stands for.
    pub export_value: Option<String>,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormField {
    /// The fully qualified name, unique in the document.
    pub name: String,
    pub kind: FieldKind,
    /// Text, the chosen option, or the export value of the checked button.
    pub value: Option<String>,
    /// Choice fields: the option labels.
    pub options: Vec<String>,
    pub read_only: bool,
    pub required: bool,
    pub multiline: bool,
    pub password: bool,
    /// Combo boxes that also accept typed text.
    pub editable: bool,
    pub widgets: Vec<Widget>,
}

/// Every field, plus the geometry of the pages they sit on.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FormFields {
    pub fields: Vec<FormField>,
    pub pages: BTreeMap<u32, PageGeometry>,
}

/// A new value for a field.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FieldValue {
    /// Text fields, and typed text in editable combo boxes.
    Text { text: String },
    /// Checkboxes.
    Checked { checked: bool },
    /// Radio buttons (an export value) and combo or list boxes (an option label).
    Choice { value: String },
}

impl Engine {
    pub fn form_fields(&self, doc: DocId) -> Result<FormFields> {
        let count = self.call(move |ws| Ok(ws.doc(doc)?.pdf.pages().len() as u32))?;
        let mut out = FormFields { fields: Vec::new(), pages: BTreeMap::new() };
        let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
        for start in (0..count).step_by(PAGES_PER_JOB as usize) {
            let end = (start + PAGES_PER_JOB).min(count);
            let chunk = self.call(move |ws| {
                let d = ws.doc(doc)?;
                let mut found = Vec::new();
                if raw::form(&d.pdf).is_none() {
                    return Ok(found);
                }
                for page in start..end.min(d.pdf.pages().len() as u32) {
                    found.extend(page_widgets(d, page)?);
                }
                Ok(found)
            })?;
            for (geometry, field, widget) in chunk {
                out.pages.insert(widget.page, geometry);
                match by_name.get(&field.name) {
                    Some(&i) => {
                        let f = &mut out.fields[i];
                        if widget.checked {
                            f.value = widget.export_value.clone().or(f.value.take());
                        }
                        f.widgets.push(widget);
                    }
                    None => {
                        by_name.insert(field.name.clone(), out.fields.len());
                        out.fields.push(FormField { widgets: vec![widget], ..field });
                    }
                }
            }
        }
        Ok(out)
    }

    /// Sets a field's value. Returns the pages that show the field.
    pub fn set_field(&self, doc: DocId, name: String, value: FieldValue) -> Result<Edited<()>> {
        self.call(move |ws| {
            ws.edit(doc, move |d| {
                let pages = set_field(d, &name, &value)?;
                Ok(((), Some(pages)))
            })
        })
    }
}

/// The widgets on one page, each with its field as seen from that widget.
fn page_widgets(d: &OpenDocument<'_>, page: u32) -> Result<Vec<(PageGeometry, FormField, Widget)>> {
    let Some(form) = raw::form(&d.pdf) else { return Ok(Vec::new()) };
    with_raw_page(d, page, |p, rp| {
        let geometry = PageGeometry::of(p);
        unsafe { rp.b.FORM_OnAfterLoadPage(rp.page, form) };
        let mut out = Vec::new();
        for index in 0..rp.annot_count() {
            let Ok(annot) = rp.annot(index) else { continue };
            if annot.subtype() != FPDF_ANNOT_WIDGET {
                continue;
            }
            let Some(info) = WidgetInfo::read(&rp, form, annot.raw()) else { continue };
            let Some(rect) = annot.rect() else { continue };
            let widget =
                Widget { page, index, rect, export_value: info.export_value.clone(), checked: info.checked };
            let value = match info.kind {
                FieldKind::Checkbox | FieldKind::Radio => {
                    info.checked.then(|| info.export_value.clone()).flatten()
                }
                _ => Some(info.value.clone()).filter(|v| !v.is_empty()),
            };
            let flags = info.flags;
            let field = FormField {
                name: info.name,
                kind: info.kind,
                value,
                options: info.options,
                read_only: flags & FPDF_FORMFLAG_READONLY != 0,
                required: flags & FPDF_FORMFLAG_REQUIRED != 0,
                multiline: info.kind == FieldKind::Text && flags & FPDF_FORMFLAG_TEXT_MULTILINE != 0,
                password: info.kind == FieldKind::Text && flags & FPDF_FORMFLAG_TEXT_PASSWORD != 0,
                editable: info.kind == FieldKind::ComboBox && flags & FPDF_FORMFLAG_CHOICE_EDIT != 0,
                widgets: Vec::new(),
            };
            out.push((geometry, field, widget));
        }
        unsafe { rp.b.FORM_OnBeforeClosePage(rp.page, form) };
        Ok(out)
    })
}

struct WidgetInfo {
    name: String,
    kind: FieldKind,
    value: String,
    flags: u32,
    export_value: Option<String>,
    checked: bool,
    options: Vec<String>,
}

impl WidgetInfo {
    fn read(rp: &RawPage<'_>, form: FPDF_FORMHANDLE, a: FPDF_ANNOTATION) -> Option<WidgetInfo> {
        let b = rp.b;
        let name = read_utf16(|buf, len| unsafe { b.FPDFAnnot_GetFormFieldName(form, a, buf, len) });
        if name.is_empty() {
            return None;
        }
        let kind = match unsafe { b.FPDFAnnot_GetFormFieldType(form, a) }.max(0) as u32 {
            FPDF_FORMFIELD_TEXTFIELD | FPDF_FORMFIELD_XFA_TEXTFIELD => FieldKind::Text,
            FPDF_FORMFIELD_CHECKBOX | FPDF_FORMFIELD_XFA_CHECKBOX => FieldKind::Checkbox,
            FPDF_FORMFIELD_RADIOBUTTON => FieldKind::Radio,
            FPDF_FORMFIELD_COMBOBOX | FPDF_FORMFIELD_XFA_COMBOBOX => FieldKind::ComboBox,
            FPDF_FORMFIELD_LISTBOX | FPDF_FORMFIELD_XFA_LISTBOX => FieldKind::ListBox,
            FPDF_FORMFIELD_PUSHBUTTON | FPDF_FORMFIELD_XFA_PUSHBUTTON => FieldKind::Button,
            FPDF_FORMFIELD_SIGNATURE | FPDF_FORMFIELD_XFA_SIGNATURE => FieldKind::Signature,
            _ => FieldKind::Unknown,
        };
        let value = read_utf16(|buf, len| unsafe { b.FPDFAnnot_GetFormFieldValue(form, a, buf, len) });
        let flags = unsafe { b.FPDFAnnot_GetFormFieldFlags(form, a) }.max(0) as u32;
        let toggles = matches!(kind, FieldKind::Checkbox | FieldKind::Radio);
        let export_value = toggles
            .then(|| read_utf16(|buf, len| unsafe { b.FPDFAnnot_GetFormFieldExportValue(form, a, buf, len) }))
            .filter(|v| !v.is_empty());
        let checked = toggles && unsafe { b.FPDFAnnot_IsChecked(form, a) } != 0;
        let options = if matches!(kind, FieldKind::ComboBox | FieldKind::ListBox) {
            let n = unsafe { b.FPDFAnnot_GetOptionCount(form, a) }.max(0);
            (0..n)
                .map(|i| read_utf16(|buf, len| unsafe { b.FPDFAnnot_GetOptionLabel(form, a, i, buf, len) }))
                .collect()
        } else {
            Vec::new()
        };
        Some(WidgetInfo { name, kind, value, flags, export_value, checked, options })
    }
}

/// Finds the field's widgets, applies `value` on the right one, and returns
/// every page that shows the field.
fn set_field(d: &mut OpenDocument<'_>, name: &str, value: &FieldValue) -> Result<Vec<u32>> {
    let form = raw::form(&d.pdf).ok_or_else(|| Error::InvalidRequest("this document has no form".into()))?;
    let count = d.pdf.pages().len() as u32;
    let mut widgets: Vec<(FormField, Widget)> = Vec::new();
    for page in 0..count {
        for (_, field, widget) in page_widgets(d, page)? {
            if field.name == name {
                widgets.push((field, widget));
            }
        }
    }
    let Some((field, first)) = widgets.first() else {
        return Err(Error::InvalidRequest(format!("no form field is named {name:?}")));
    };
    if field.read_only {
        return Err(Error::InvalidRequest(format!("{name:?} is read-only")));
    }
    let bad = |what: &str| Err(Error::InvalidRequest(format!("{name:?} {what}")));

    // Which widget to act on, and how.
    let (target, action) = match (field.kind, value) {
        (FieldKind::Text, FieldValue::Text { text }) => (first, Action::Type(text.clone())),
        (FieldKind::Checkbox, FieldValue::Checked { checked }) => {
            if first.checked == *checked {
                return Ok(pages_of(&widgets));
            }
            (first, Action::Click)
        }
        (FieldKind::Radio, FieldValue::Choice { value }) => {
            let Some((_, w)) = widgets.iter().find(|(_, w)| w.export_value.as_deref() == Some(value)) else {
                return bad(&format!("has no option {value:?}"));
            };
            if w.checked {
                return Ok(pages_of(&widgets));
            }
            (w, Action::Click)
        }
        (FieldKind::ComboBox | FieldKind::ListBox, FieldValue::Choice { value }) => {
            match field.options.iter().position(|o| o == value) {
                Some(i) => (first, Action::Select(i as i32)),
                None if field.editable => (first, Action::Type(value.clone())),
                None => return bad(&format!("has no option {value:?}")),
            }
        }
        (FieldKind::ComboBox, FieldValue::Text { text }) if field.editable => {
            (first, Action::Type(text.clone()))
        }
        (kind, _) => return bad(&format!("is a {kind:?} field and cannot take that value")),
    };

    let (page, index, rect) = (target.page, target.index, target.rect);
    with_raw_page(d, page, |_, rp| {
        let b = rp.b;
        unsafe { b.FORM_OnAfterLoadPage(rp.page, form) };
        let result = (|| {
            let annot = rp.annot(index)?;
            match &action {
                Action::Type(text) => unsafe {
                    b.FORM_SetFocusedAnnot(form, annot.raw());
                    b.FORM_SelectAllText(form, rp.page);
                    let text = wide(text);
                    b.FORM_ReplaceSelection(form, rp.page, text.as_ptr());
                },
                Action::Click => unsafe {
                    let (x, y) =
                        (((rect.left + rect.right) / 2.0) as f64, ((rect.bottom + rect.top) / 2.0) as f64);
                    b.FORM_OnLButtonDown(form, rp.page, 0, x, y);
                    b.FORM_OnLButtonUp(form, rp.page, 0, x, y);
                },
                Action::Select(i) => unsafe {
                    b.FORM_SetFocusedAnnot(form, annot.raw());
                    if b.FORM_SetIndexSelected(form, rp.page, *i, 1) == 0 {
                        return Err(Error::Pdfium("PDFium did not select the option".into()));
                    }
                },
            }
            unsafe { b.FORM_ForceToKillFocus(form) };
            // Check that the change took.
            let after = WidgetInfo::read(&rp, form, annot.raw());
            let ok = match (&action, after) {
                (Action::Click, Some(info)) => info.checked != target.checked,
                (Action::Select(i), Some(info)) => field.options.get(*i as usize) == Some(&info.value),
                (Action::Type(_), Some(_)) => true,
                (_, None) => false,
            };
            if ok { Ok(()) } else { Err(Error::Pdfium(format!("PDFium did not change {name:?}"))) }
        })();
        unsafe { b.FORM_OnBeforeClosePage(rp.page, form) };
        result
    })?;
    Ok(pages_of(&widgets))
}

enum Action {
    Type(String),
    Click,
    Select(i32),
}

fn pages_of(widgets: &[(FormField, Widget)]) -> Vec<u32> {
    let mut pages: Vec<u32> = widgets.iter().map(|(_, w)| w.page).collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}
