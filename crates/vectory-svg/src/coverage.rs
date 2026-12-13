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
            if let Attribute::Other(name) = attribute {
                *report.untyped_attributes.entry(name.clone()).or_insert(0) += 1;
            }
        }
    }
    report
}
