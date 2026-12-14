//! What the model types, and how much of a given document it types.
//!
//! The tables here are the single description of the crate's coverage: the
//! fifteen typed element names, the seven shape names, the twenty path command
//! letters, the six transform functions, and the attributes the parser
//! interprets. [`report`] applies them to a document.

use std::collections::BTreeMap;

use crate::model::{Attribute, SvgDocument, SvgElementName};

/// The element names the model types explicitly.
pub const TYPED_ELEMENTS: &[&str] = &SvgElementName::TYPED;

/// The element names that draw a shape.
pub const SHAPE_ELEMENTS: &[&str] = &SvgElementName::SHAPES;

/// The path command letters the `d` parser accepts.
pub const PATH_COMMAND_LETTERS: &[char] = &[
    'M', 'm', 'L', 'l', 'H', 'h', 'V', 'v', 'C', 'c', 'S', 's', 'Q', 'q', 'T', 't', 'A', 'a', 'Z',
    'z',
];

/// The transform functions the transform list parser accepts.
pub const TRANSFORM_FUNCTIONS: &[&str] =
    &["matrix", "translate", "scale", "rotate", "skewX", "skewY"];

/// The attributes the parser interprets as geometry.
pub const GEOMETRY_ATTRIBUTES: &[Attribute] = &[
    Attribute::D,
    Attribute::Points,
    Attribute::ViewBox,
    Attribute::Transform,
    Attribute::X,
    Attribute::Y,
    Attribute::Dx,
    Attribute::Dy,
    Attribute::Width,
    Attribute::Height,
    Attribute::Cx,
    Attribute::Cy,
    Attribute::R,
    Attribute::Rx,
    Attribute::Ry,
    Attribute::X1,
    Attribute::Y1,
    Attribute::X2,
    Attribute::Y2,
];

/// How much of a document the model types explicitly.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CoverageReport {
    /// Every element in the document, root included.
    pub element_count: usize,
    /// Elements whose name is one of the fifteen typed names.
    pub typed_element_count: usize,
    /// Elements whose name is one of the seven shape names.
    pub shape_count: usize,
    /// How often each untyped element name occurs.
    pub untyped_elements: BTreeMap<String, usize>,
    /// How often each untyped attribute name occurs.
    pub untyped_attributes: BTreeMap<String, usize>,
}

impl CoverageReport {
    /// Returns `true` when the document holds nothing the model carries as
    /// unknown content.
    pub fn is_fully_typed(&self) -> bool {
        self.untyped_elements.is_empty() && self.untyped_attributes.is_empty()
    }
}

/// Counts the typed and untyped parts of a document.
pub fn report(document: &SvgDocument) -> CoverageReport {
    let mut report = CoverageReport::default();
    for node in document.root.descendants() {
        report.element_count += 1;
        if node.name.is_typed() {
            report.typed_element_count += 1;
        }
        if node.name.is_shape() {
            report.shape_count += 1;
        }
        if let SvgElementName::Other(name) = &node.name {
            *report.untyped_elements.entry(name.clone()).or_insert(0) += 1;
        }
        for (attribute, _) in &node.attributes {
            if attribute.as_str() == "xmlns" {
                continue;
            }
            if let Attribute::Other(name) = attribute {
                *report.untyped_attributes.entry(name.clone()).or_insert(0) += 1;
            }
        }
    }
    report
}

/// Typed elements whose content is only partly interpreted.
pub const PARTIAL_ELEMENTS: &[&str] = &["style", "title", "desc"];

#[derive(Default)]
struct StatusCounts<'a> {
    supported: BTreeMap<&'a str, usize>,
    partial: BTreeMap<&'a str, usize>,
    unknown: BTreeMap<&'a str, usize>,
}

impl StatusCounts<'_> {
    fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "partly_supported": self.partial,
            "supported": self.supported,
            "unknown": self.unknown,
        })
    }
}

/// Counts each element and attribute occurrence by name and support status.
///
/// See the v1 coverage schema for the distinction between supported,
/// partly supported, and unknown content.
pub fn counters(document: &SvgDocument) -> serde_json::Value {
    let mut elements = StatusCounts::default();
    let mut attributes = StatusCounts::default();
    for node in document.root.descendants() {
        let name = node.name.as_str();
        let bucket = match &node.name {
            SvgElementName::Other(_) => &mut elements.unknown,
            _ if PARTIAL_ELEMENTS.contains(&name) => &mut elements.partial,
            _ => &mut elements.supported,
        };
        *bucket.entry(name).or_default() += 1;

        for (attribute, _) in &node.attributes {
            if attribute.as_str() == "xmlns" {
                continue;
            }
            let bucket = match attribute {
                Attribute::Other(_) => &mut attributes.unknown,
                _ if GEOMETRY_ATTRIBUTES.contains(attribute) => &mut attributes.supported,
                _ => &mut attributes.partial,
            };
            *bucket.entry(attribute.as_str()).or_default() += 1;
        }
    }
    serde_json::json!({
        "attributes": attributes.json(),
        "elements": elements.json(),
    })
}

/// Measures the regular `.svg` files directly in a directory in path order.
///
/// Parse failures are represented by stable error codes alongside the valid
/// entries. Returns an I/O error if the directory or any input cannot be read.
pub fn directory_counters(directory: &std::path::Path) -> std::io::Result<serde_json::Value> {
    use crate::SvgError;
    use std::fs;

    let mut paths = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "svg")
            && entry.file_type()?.is_file()
        {
            paths.push((
                entry.file_name().into_string().map_err(|name| {
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        format!("SVG filename is not Unicode: {name:?}"),
                    )
                })?,
                path,
            ));
        }
    }
    paths.sort_unstable();

    let mut files = Vec::new();
    for (name, path) in paths {
        let bytes = fs::read(&path).map_err(|error| {
            std::io::Error::new(error.kind(), format!("{}: {error}", path.display()))
        })?;
        let result = std::str::from_utf8(&bytes)
            .map_err(|_| "invalid_utf8")
            .and_then(|text| {
                SvgDocument::parse(text).map_err(|error| match error {
                    SvgError::Xml(_) => "malformed_xml",
                    SvgError::MissingSvgRoot { .. } => "missing_svg_root",
                    SvgError::Path(_) => "malformed_path",
                    SvgError::Transform(_) => "malformed_transform",
                    SvgError::Numeric { .. } => "malformed_numeric",
                })
            });
        files.push(match result {
            Ok(document) => serde_json::json!({ "counts": counters(&document), "path": name }),
            Err(code) => serde_json::json!({ "parse_error": code, "path": name }),
        });
    }
    Ok(serde_json::json!({ "files": files, "schema_version": 1 }))
}
