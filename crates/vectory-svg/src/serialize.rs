//! Canonical SVG serialization.
//!
//! The output is canonical, so the same document always produces the same
//! bytes:
//!
//! * Every document starts with an XML declaration and a trailing newline.
//! * Elements are indented two spaces per level and occupy one line each; an
//!   element with no children and no text closes itself.
//! * The root element carries the SVG namespace declaration, and the `xlink`
//!   declaration when the document uses any XLink attribute. Foreign attribute
//!   namespace bindings are declared on each element that uses them.
//! * Attributes keep source order. Path data, transform lists, points, lengths,
//!   and viewBox values are written in a fixed form: arguments separated by one
//!   space, no commas, angles in degrees.
//! * Numbers use the shortest round-trip decimal form, described under
//!   [`crate::format_number`].
//! * A node's text is written before its child elements.
//!
//! Because whitespace-only text between elements never reaches the model, the
//! indentation this writer adds does not change the result of reading its own
//! output back: serializing is idempotent.

use std::fmt;

use crate::model::{SvgDocument, SvgNode};

/// The XML declaration every serialized document starts with.
pub const XML_DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";

/// The newline each serialized element ends with.
const NEWLINE: &str = "\n";

/// Serializes a document to canonical SVG text.
pub fn serialize(document: &SvgDocument) -> String {
    let mut output = String::new();
    output.push_str(XML_DECLARATION);
    output.push_str(NEWLINE);
    let mut root_namespaces = vec![("xmlns", crate::model::SVG_NAMESPACE)];
    if uses_xlink(&document.root) {
        root_namespaces.push(("xmlns:xlink", crate::model::XLINK_NAMESPACE));
    }
    write_element(&mut output, &document.root, 0, &root_namespaces);
    output
}

impl fmt::Display for SvgDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&serialize(self))
    }
}

/// Returns `true` when the subtree holds an XLink attribute.
fn uses_xlink(node: &SvgNode) -> bool {
    node.descendants().any(|node| {
        node.attributes
            .iter()
            .any(|(attribute, _)| attribute.as_str().starts_with("xlink:"))
    })
}

/// Writes one element, its attributes, its text, and its children.
fn write_element(output: &mut String, node: &SvgNode, depth: usize, namespaces: &[(&str, &str)]) {
    indent(output, depth);
    output.push('<');
    output.push_str(node.name.as_str());
    for (name, value) in namespaces {
        output.push(' ');
        output.push_str(name);
        output.push_str("=\"");
        push_escaped_attribute(output, value);
        output.push('"');
    }
    for (prefix, uri) in &node.namespaces {
        output.push_str(" xmlns:");
        output.push_str(prefix);
        output.push_str("=\"");
        push_escaped_attribute(output, uri);
        output.push('"');
    }
    for (attribute, value) in &node.attributes {
        output.push(' ');
        output.push_str(attribute.as_str());
        output.push_str("=\"");
        push_escaped_attribute(output, &value.to_string());
        output.push('"');
    }
    let closing = format!("</{}>", node.name.as_str());
    if node.children.is_empty() && node.text.is_none() {
        output.push_str("/>");
        output.push_str(NEWLINE);
        return;
    }
    output.push('>');
    if let Some(text) = &node.text {
        push_escaped_text(output, text);
    }
    if node.children.is_empty() {
        output.push_str(&closing);
    } else {
        output.push_str(NEWLINE);
        for child in &node.children {
            write_element(output, child, depth + 1, &[]);
        }
        indent(output, depth);
        output.push_str(&closing);
    }
    output.push_str(NEWLINE);
}

/// Writes two spaces per level of depth.
fn indent(output: &mut String, depth: usize) {
    for _ in 0..depth {
        output.push_str("  ");
    }
}

/// Escapes text content.
///
/// A carriage return is written as a character reference, because an XML reader
/// normalizes a literal one to a line feed, which would make serialization
/// non-idempotent.
fn push_escaped_text(output: &mut String, text: &str) {
    for character in text.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '\r' => output.push_str("&#13;"),
            other => output.push(other),
        }
    }
}

/// Escapes an attribute value.
///
/// Line feeds, carriage returns, and tabs are written as character references,
/// because an XML reader normalizes those characters to spaces inside attribute
/// values, which would make serialization non-idempotent.
fn push_escaped_attribute(output: &mut String, value: &str) {
    for character in value.chars() {
        match character {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            '"' => output.push_str("&quot;"),
            '\n' => output.push_str("&#10;"),
            '\r' => output.push_str("&#13;"),
            '\t' => output.push_str("&#9;"),
            other => output.push(other),
        }
    }
}
