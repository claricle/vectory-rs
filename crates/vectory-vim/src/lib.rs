//! The eikogram Vector Image Model and its transformers.
//!
//! The Vector Image Model is a normalized, format-independent drawing: geometry
//! with every transform already applied, style with inheritance already
//! resolved, lengths in user units, paint parsed into values. SVG is one
//! serialization of it, not its shape.
//!
//! # What the model covers
//!
//! Every shape `vectory-svg` types: `path`, `rect`, `circle`, `ellipse`, `line`,
//! `polyline`, and `polygon`, plus groups, so the structure of a document
//! survives. Rounded corners and arcs are kept as arcs, which is why a shape
//! stays exact under any affine transform instead of being approximated.
//!
//! # Presentation attributes
//!
//! `fill`, `stroke`, `stroke-width`, `stroke-linecap`, `stroke-linejoin`,
//! `fill-rule`, `opacity`, `fill-opacity`, and `stroke-opacity` resolve into
//! [`Style`]. Paint parses as `none`, `currentColor`, a `url()` reference, or a
//! color in any form SVG uses, including all 148 CSS named colors.
//!
//! # The loss ledger
//!
//! A conversion reports everything it dropped, and the report is exhaustive for
//! the elements and attributes it walks: an unsupported element is one entry,
//! and every attribute the model does not read is one entry each. A drawing is
//! therefore never silently less than its source.
//!
//! # Round-trip
//!
//! `from_svg(to_svg(from_svg(d)))` equals `from_svg(d)`, and the geometry of
//! `to_svg(from_svg(d))` equals the geometry of `d` with its transforms applied,
//! within floating point rounding.
//!
//! # Receipts
//!
//! [`receipts`] measures what that is worth: the grammar and element counts are
//! read back from the tables the parsers are built from, and the corpus
//! statistics from running the committed fixtures through them. Nothing it
//! reports is written down by hand.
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

pub mod capability;
pub mod color;
pub mod error;
pub mod ledger;
pub mod model;
pub mod receipts;
pub mod transformer;

pub use color::Color;
pub use error::VimError;
pub use ledger::{Ledger, Loss, LossKind};
pub use model::{Drawing, FillRule, Geometry, Linecap, Linejoin, Paint, Shape, Style};
pub use transformer::{from_svg, from_svg_str, to_svg, to_svg_string};

// The model is defined in terms of these types, so they are re-exported: a
// caller never has to depend on `vectory-svg` directly to read a drawing.
pub use vectory_svg::{PathCommand, Point, Transform, ViewBox};
