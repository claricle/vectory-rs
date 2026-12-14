//! Tests the v1 coverage schema against the SVG fixture corpus.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;
use vectory_svg::coverage::{
    counters, directory_counters, PARTIAL_ELEMENTS, SHAPE_ELEMENTS, TYPED_ELEMENTS,
};
use vectory_svg::{SvgDocument, SvgElementName, SvgNode};

#[test]
fn fixture_counters_match_the_golden() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let expected: Value =
        serde_json::from_str(include_str!("fixtures/coverage.json")).expect("valid golden JSON");
    assert_eq!(
        directory_counters(&fixtures).expect("read fixtures"),
        expected
    );
}

#[test]
fn typed_elements_have_exactly_one_status() {
    let mut root = SvgNode::new(SvgElementName::Svg);
    for name in TYPED_ELEMENTS.iter().copied().filter(|name| *name != "svg") {
        let variant = SvgElementName::from_name(name);
        assert!(variant.is_typed(), "{name}");
        root.push_child(SvgNode::new(variant));
    }

    let measured = counters(&SvgDocument::new(root));
    let elements = &measured["elements"];
    let supported = elements["supported"].as_object().expect("supported counts");
    let partial = elements["partly_supported"]
        .as_object()
        .expect("partly supported counts");
    let unknown = elements["unknown"].as_object().expect("unknown counts");
    assert!(unknown.is_empty());
    assert_eq!(
        partial.keys().map(String::as_str).collect::<BTreeSet<_>>(),
        PARTIAL_ELEMENTS.iter().copied().collect()
    );

    let mut classified = BTreeSet::new();
    for name in SHAPE_ELEMENTS {
        assert_eq!(supported[*name], 1);
        assert!(classified.insert(*name));
    }
    for (name, count) in supported
        .iter()
        .filter(|(name, _)| !SHAPE_ELEMENTS.contains(&name.as_str()))
    {
        assert_eq!(*count, 1);
        assert!(classified.insert(name.as_str()));
    }
    for name in PARTIAL_ELEMENTS {
        assert_eq!(partial[*name], 1);
        assert!(classified.insert(*name));
    }
    assert_eq!(classified, TYPED_ELEMENTS.iter().copied().collect());
}

#[test]
fn element_support_depends_only_on_the_name() {
    let document = SvgDocument::parse(
        r#"<svg><svg viewBox="0 0 8 8"><text x="1" data-test="a"/></svg><title id="t">Name</title></svg>"#,
    )
    .expect("valid SVG");
    let measured = counters(&document);
    assert_eq!(
        measured,
        serde_json::json!({
            "attributes": {
                "partly_supported": { "id": 1 },
                "supported": { "viewBox": 1, "x": 1 },
                "unknown": { "data-test": 1 },
            },
            "elements": {
                "partly_supported": { "title": 1 },
                "supported": { "svg": 2 },
                "unknown": { "text": 1 },
            },
        })
    );
}
