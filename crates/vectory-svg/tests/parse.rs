use vectory_svg::{Attribute, AttributeValue, SvgDocument};

#[test]
fn readme_documents_foreign_attribute_round_trips() {
    let readme = include_str!("../../../README.md");
    let paragraph = readme
        .split("\n\n")
        .map(|paragraph| paragraph.split_whitespace().collect::<Vec<_>>().join(" "))
        .find(|paragraph| paragraph.contains("Attributes in a foreign namespace"))
        .expect("README describes foreign attributes");

    assert!(
        !paragraph.contains("dropped during parsing"),
        "README still says foreign attributes are dropped: {paragraph}"
    );
    for term in ["qualified names", "namespace bindings", "parse/serialize"] {
        assert!(paragraph.contains(term), "README omits {term}: {paragraph}");
    }
}

#[test]
fn unknown_namespaced_attributes_keep_their_names_and_bindings() {
    let document = SvgDocument::parse(
        r#"<svg xmlns:editor="urn:example:editor" editor:label="draft" data-note="keep"/>"#,
    )
    .expect("an unknown namespace does not prevent parsing");

    assert_eq!(
        document.root.attributes,
        [
            (
                Attribute::Other("editor:label".into()),
                AttributeValue::text("draft")
            ),
            (
                Attribute::Other("data-note".into()),
                AttributeValue::text("keep")
            ),
        ]
    );
    assert_eq!(
        document.root.namespaces,
        [("editor".into(), "urn:example:editor".into())]
    );
    assert_round_trip(&document.to_string());
}

/// Check namespace semantics as well as model equality and canonical output.
fn assert_round_trip(source: &str) {
    let document = SvgDocument::parse(source).expect("source parses");
    let output = document.to_string();
    let reparsed = SvgDocument::parse(&output).expect("output reparses");
    assert_eq!(reparsed, document);
    assert_eq!(reparsed.to_string(), output);

    let original = roxmltree::Document::parse(source).unwrap();
    let serialized = roxmltree::Document::parse(&output).unwrap();
    let attributes = |xml: &roxmltree::Document<'_>| {
        xml.descendants()
            .filter(|node| node.is_element())
            .map(|node| {
                node.attributes()
                    .map(|attribute| {
                        (
                            attribute.namespace().map(str::to_owned),
                            attribute.name().to_owned(),
                            attribute.value().to_owned(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(attributes(&serialized), attributes(&original));
}

#[test]
fn inkscape_metadata_round_trips_with_escaped_values_and_namespace_uri() {
    assert_round_trip(
        r#"<svg xmlns:inkscape="http://www.inkscape.org/namespaces/inkscape"
        xmlns:editor="urn:editor?a=1&amp;b=&quot;two&quot;"
        inkscape:label="Layer &amp; &quot;draft&quot;&#10;&#9;&#13;" editor:note=""/>"#,
    );
}

#[test]
fn inherited_and_rebound_prefixes_keep_their_namespace_on_each_node() {
    assert_round_trip(
        r#"<svg xmlns:editor="urn:outer" editor:label="root">
        <g editor:label="inherited">
            <g xmlns:editor="urn:inner" editor:label="inner"><path editor:label="child"/></g>
            <path editor:label="outer again"/>
        </g>
    </svg>"#,
    );
}

#[test]
fn namespace_aliases_keep_their_qualified_names() {
    let source = r#"<svg xmlns="urn:editor" xmlns:a="urn:editor" xmlns:b="urn:editor"
        a:label="one" b:note="two"><g b:label="three" a:note="four"/></svg>"#;
    let document = SvgDocument::parse(source).unwrap();
    assert_eq!(
        document.root.attributes[0].0,
        Attribute::Other("a:label".into())
    );
    assert_eq!(
        document.root.attributes[1].0,
        Attribute::Other("b:note".into())
    );
    assert_round_trip(source);
}

#[test]
fn foreign_geometry_names_remain_raw_text() {
    let source = r#"<svg xmlns:editor="urn:editor" editor:width="wide" editor:d="notes"/>"#;
    let document = SvgDocument::parse(source).unwrap();
    assert_eq!(document.root.attributes[0].1, AttributeValue::text("wide"));
    assert_round_trip(source);
}

#[test]
fn xlink_metadata_without_href_still_declares_its_namespace() {
    assert_round_trip(
        r#"<svg xmlns:link="http://www.w3.org/1999/xlink" link:title="reference" xml:lang="en"/>"#,
    );
}

#[test]
fn foreign_xlink_prefix_does_not_shadow_typed_xlink_attributes() {
    assert_round_trip(
        r##"<svg xmlns:xlink="urn:editor" xmlns:xlink_1="urn:occupied"
        xmlns:link="http://www.w3.org/1999/xlink"
        xlink:label="draft" xlink_1:note="keep" link:href="#shape">
        <use link:href="#shape" xlink:label="child"/>
    </svg>"##,
    );
}
