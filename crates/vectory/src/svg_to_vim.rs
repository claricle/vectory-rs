//! SVG conversion to VIM paths with resolved geometry and presentation styles.

use vectory_svg::SvgDocument;
use vectory_vim::{Drawing, Geometry, Loss, Shape, VimError};

/// Converts an SVG document into a drawing and its loss ledger.
///
/// Transforms are baked into coordinates, presentation attributes inherit
/// through groups, and local `use` references are expanded from definitions.
/// Every drawable shape becomes a [`Geometry::Path`]; groups retain their
/// structure and style. Arcs remain arcs, without polygonal approximation.
/// Unsupported content is reported by the existing VIM converter, and its
/// ledger entries are returned unchanged. An unsupported subtree is covered
/// by the entry for its containing element.
///
/// # Errors
///
/// Returns [`VimError`] if the root is not SVG or its viewport cannot be resolved.
pub fn convert(document: &SvgDocument) -> Result<(Drawing, Vec<Loss>), VimError> {
    let (mut drawing, losses) = vectory_vim::from_svg(document)?;
    paths(&mut drawing.shapes);
    Ok((drawing, losses))
}

fn paths(shapes: &mut [Shape]) {
    for shape in shapes {
        match &mut shape.geometry {
            Geometry::Group(children) => paths(children),
            Geometry::Path(_) => {}
            geometry => *geometry = Geometry::Path(geometry.to_path()),
        }
    }
}
