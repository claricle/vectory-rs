//! The claricle SVG crate: the published face of the vectory-rs SVG
//! engine.
//!
//! The SVG model itself — parsing, paths, transforms, geometry, and
//! serialization — is re-exported from `vectory-svg` at the crate root;
//! the eikogram Vector Image Model (VIM) and the transformers between it
//! and the SVG model live under [`vim`].

pub use vectory_svg::*;

/// The eikogram Vector Image Model and its SVG transformers.
pub mod vim {
    pub use vectory_vim::*;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_document_parses_converts_and_serializes() {
        let source = r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect x="5" y="5" width="90" height="90" fill="#336699"/></svg>"##;
        let document = parse::parse(source).expect("the SVG parses");
        let (drawing, _losses) = vim::from_svg(&document).expect("the drawing converts to the VIM");
        assert!(!drawing.shapes.is_empty());
        let round = vim::to_svg_string(&drawing);
        assert!(round.contains("<svg"));
    }

    #[test]
    fn the_whole_svg_namespace_is_reachable() {
        // The facade re-exports the vectory-svg surface without wrapping:
        // a document, a node name, and an attribute are the same types.
        let document = parse::parse("<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        assert_eq!(document.root.name, SvgElementName::Svg);
        let _node: &SvgNode = &document.root;
    }
}
