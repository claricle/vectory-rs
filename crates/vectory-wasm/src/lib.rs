//! WASM bindings for SVG parsing, conversion and model capabilities.
//!
//! JavaScript calls `parse(svgText)`, then `svg_to_vim(document)` and
//! `JSON.parse` on the returned string. The document can be reused; call its
//! `free()` method when finished. Failures throw JavaScript errors.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

use vectory::svg::SvgDocument;
use vectory_vim::capability::Capabilities;
use wasm_bindgen::prelude::*;

/// An owned parsed SVG document. JavaScript callers must free it when finished.
#[wasm_bindgen]
pub struct Document {
    inner: SvgDocument,
}

/// Parses SVG text into a reusable document handle.
///
/// # Errors
/// Throws an error if the XML or a geometry attribute is malformed.
#[wasm_bindgen]
pub fn parse(svg: &str) -> Result<Document, JsError> {
    Ok(Document {
        inner: SvgDocument::parse(svg).map_err(|error| JsError::new(&error.to_string()))?,
    })
}

/// Converts a parsed document to JSON with `drawing` and `losses` fields.
///
/// `drawing` uses VIM's serde representation. Each loss has `kind` (the
/// human-readable Rust loss kind), `subject`, and `detail` strings.
/// Non-group geometry is normalized to paths by the existing converter.
///
/// # Errors
/// Throws an error if conversion or JSON serialization fails.
#[wasm_bindgen]
pub fn svg_to_vim(document: &Document) -> Result<String, JsError> {
    let (drawing, losses) =
        vectory::svg_to_vim(&document.inner).map_err(|error| JsError::new(&error.to_string()))?;
    let losses: Vec<_> = losses
        .iter()
        .map(|loss| {
            serde_json::json!({
                "kind": loss.kind.to_string(),
                "subject": loss.subject,
                "detail": loss.detail,
            })
        })
        .collect();
    serde_json::to_string(&serde_json::json!({ "drawing": drawing, "losses": losses }))
        .map_err(|error| JsError::new(&error.to_string()))
}

/// Returns JSON with `svg` and `vim` capability declarations.
///
/// Each declaration maps feature IDs to `full`, `partial`, or `none`.
#[wasm_bindgen]
pub fn capabilities() -> String {
    format!(
        "{{\"svg\":{},\"vim\":{}}}",
        Capabilities::svg().to_json(),
        Capabilities::vim().to_json()
    )
}
