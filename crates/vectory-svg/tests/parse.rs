use vectory_svg::{Attribute, AttributeValue, SvgDocument};

#[test]
fn unknown_namespaced_attributes_are_ignored() {
    let document = SvgDocument::parse(
        r#"<svg xmlns:editor="urn:example:editor" editor:label="draft" data-note="keep"/>"#,
    )
    .expect("an unknown namespace does not prevent parsing");

    assert_eq!(
        document.root.attributes,
        [(
            Attribute::Other("data-note".into()),
            AttributeValue::text("keep"),
        )]
    );
}
