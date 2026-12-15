//! Vector format conversion with an explicit ledger of conversion losses.
//!
//! [`svg_to_vim()`] converts a parsed SVG into paths in the Vector Image Model.
//! The source and target models are available through [`svg`] and [`vim`].
//!
//! ```
//! let document = vectory::svg::SvgDocument::parse(
//!     r#"<svg width="20" height="20"><rect width="10" height="10"/></svg>"#,
//! )?;
//! let (drawing, losses) = vectory::svg_to_vim(&document)?;
//! assert_eq!(drawing.shapes.len(), 1);
//! assert!(losses.is_empty());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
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

pub mod svg_to_vim;
pub mod vim_to_svg;

pub use svg_to_vim::convert as svg_to_vim;
pub use vectory_svg as svg;
pub use vectory_vim as vim;
pub use vim_to_svg::{convert as vim_to_svg, to_svg_string};
