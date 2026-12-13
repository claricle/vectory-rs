//! Errors reported by the SVG model.

use crate::model::Attribute;
use crate::path::PathError;
use crate::transform::TransformError;

/// Everything that can go wrong while reading SVG text.
///
/// Every variant carries enough information to point at the offending text. No
/// code path in this crate panics: a document either parses or yields one of
/// these.
#[derive(Debug, thiserror::Error)]
pub enum SvgError {
    /// The text is not well-formed XML.
    #[error("malformed XML: {0}")]
    Xml(#[from] roxmltree::Error),
    /// The document's root element is not `svg`.
    #[error("the root element is `{found}`, not `svg`")]
    MissingSvgRoot {
        /// The local name of the root element that was found.
        found: String,
    },
    /// A `d` attribute does not follow the path data grammar.
    #[error("{0}")]
    Path(#[from] PathError),
    /// A `transform` attribute does not follow the transform list grammar.
    #[error("{0}")]
    Transform(#[from] TransformError),
    /// A geometry-bearing attribute holds a value that is not a number, length,
    /// or number list.
    #[error("malformed value for `{attribute}` at byte {offset}: {value:?}")]
    Numeric {
        /// The attribute the value belongs to.
        attribute: Attribute,
        /// The value as written.
        value: String,
        /// Byte offset inside the value where parsing stopped.
        offset: usize,
    },
}
