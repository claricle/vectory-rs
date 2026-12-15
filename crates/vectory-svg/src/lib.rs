//! SVG document model, path-data grammar, transform algebra, and canonical
//! serialization.
//!
//! The crate reads XML text into a typed [`SvgDocument`], validates every
//! geometry-bearing attribute while doing so, and writes a document back out as
//! canonical SVG text. It models structure and geometry only: paint, CSS, and
//! drawing semantics belong to the vector image model in `vectory-vim`.
//!
//! # Element coverage
//!
//! [`SvgElementName`] types the fifteen elements the model reasons about
//! explicitly; every other element is preserved as [`SvgElementName::Other`]
//! with its name, so unknown content survives a parse/serialize cycle.
//!
//! # Path grammar
//!
//! [`path::parse_path_data`] implements the complete SVG 1.1/2 `d` grammar:
//! `M/m L/l H/h V/v C/c S/s Q/q T/t A/a Z/z`, implicit command repetition, and
//! the compact single-character arc flags described by the specification's
//! arc-argument note. Relative commands are resolved to absolute coordinates.
//!
//! # Transform grammar
//!
//! [`transform::parse_transform_list`] implements `matrix`, `translate`,
//! `scale`, `rotate` (one- and three-argument), `skewX`, and `skewY`, composed
//! left to right into a single affine [`Transform`].
//!
//! # Round-trip guarantees
//!
//! Serializing a parsed document is idempotent: for any document `d`,
//! `serialize(parse(serialize(d)))` is byte-identical to `serialize(d)`.
//! Serialization is canonical — attribute order follows source order, numbers
//! use the shortest round-trip decimal form, and indentation is fixed — so the
//! same document always produces the same bytes.
//!
//! # Error handling
//!
//! Every failure is reported as an [`SvgError`] carrying the offending value
//! and, for path and transform data, the byte offset inside the attribute. The
//! library contains no `unsafe` code, no `unwrap`, no `expect`, and no `panic`.
#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo
    )
)]

pub mod coverage;
pub mod error;
pub mod geom;
pub mod model;
pub mod parse;
pub mod path;
pub mod serialize;
pub mod transform;

mod number;

pub use error::SvgError;
pub use geom::{Point, Rect};
pub use model::{Attribute, AttributeValue, SvgDocument, SvgElementName, SvgNode, ViewBox};
pub use number::{format_number, parse_length, Length, Unit};
pub use path::{PathCommand, PathError, PathErrorKind};
pub use transform::{
    compose, format_transform_ops, Transform, TransformError, TransformErrorKind, TransformOp,
};
