//! Errors reported by the transformers.

/// Everything that can stop a conversion.
///
/// A conversion that succeeds may still have dropped content; that is reported
/// in the loss ledger rather than as an error. These variants are for documents
/// from which no drawing can be built at all.
#[derive(Debug, thiserror::Error)]
pub enum VimError {
    /// The text could not be read into an SVG document at all.
    #[error(transparent)]
    Svg(#[from] vectory_svg::SvgError),
    /// The document's root element is not `svg`, so there is no drawing.
    #[error("the document root is `{found}`, not `svg`")]
    UnexpectedRoot {
        /// The name of the element that was found.
        found: String,
    },
    /// The document declares no viewport: neither `width` nor `height` is usable
    /// and there is no `viewBox` to size the drawing from.
    #[error("the document declares no usable viewport size")]
    MissingViewport,
    /// A root `width` or `height` is a percentage, which resolves against the
    /// viewport of an outer document, and there is no `viewBox` to fall back on.
    #[error("`{attribute}` is a percentage with no viewBox to resolve it against")]
    UnresolvablePercentage {
        /// The attribute that could not be resolved.
        attribute: String,
    },
}
