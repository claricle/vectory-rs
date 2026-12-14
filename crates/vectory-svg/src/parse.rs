//! Reading SVG text into the model.

use crate::error::SvgError;
use crate::model::{Attribute, AttributeValue, SvgDocument, SvgElementName, SvgNode};

/// Parses SVG text into a typed document.
///
/// The XML must be well formed, its root element must be `svg`, and every
/// geometry-bearing attribute must hold a value the model can type. Nothing else
/// is validated: paint, CSS, and unknown elements pass through as written.
///
/// Attributes in a namespace other than `xlink` and the XML namespace are
/// skipped, because the model has no place to keep a namespace declaration and
/// emitting a prefixed name without one would produce XML that cannot be read
/// back. In practice these are editor metadata attributes, never rendering
/// semantics.
///
/// # Errors
///
/// Returns [`SvgError::Xml`] for malformed XML, [`SvgError::MissingSvgRoot`]
/// when the root element is not `svg`, and [`SvgError::Path`],
/// [`SvgError::Transform`], or [`SvgError::Numeric`] for a geometry attribute
/// that does not parse.
pub fn parse(text: &str) -> Result<SvgDocument, SvgError> {
    let document = roxmltree::Document::parse(text).map_err(SvgError::Xml)?;
    let root = document.root_element();
    let name = root.tag_name().name();
    if name != "svg" {
        return Err(SvgError::MissingSvgRoot {
            found: name.to_string(),
        });
    }
    let root = convert_node(root)?;
    Ok(SvgDocument { root })
}

/// Converts one XML element into a model node.
fn convert_node(node: roxmltree::Node<'_, '_>) -> Result<SvgNode, SvgError> {
    let name = SvgElementName::from_name(node.tag_name().name());
    let mut attributes = Vec::new();
    for attribute in node.attributes() {
        let key = match Attribute::from_name(attribute.name(), attribute.namespace()) {
            Some(key) => key,
            None => continue,
        };
        let value = AttributeValue::parse(&key, attribute.value())?;
        attributes.push((key, value));
    }
    let mut children = Vec::new();
    let mut text = String::new();
    for child in node.children() {
        if child.is_element() {
            children.push(convert_node(child)?);
        } else if child.is_text() {
            if let Some(fragment) = child.text() {
                text.push_str(fragment);
            }
        }
    }
    let text = normalize_text(&text);
    Ok(SvgNode {
        name,
        attributes,
        children,
        text,
    })
}

/// Trims a node's text and drops it when nothing but whitespace remains.
fn normalize_text(text: &str) -> Option<String> {
    let trimmed = text.trim_matches(|character: char| character.is_whitespace());
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
