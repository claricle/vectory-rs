//! Tests of parsing, canonical serialization, error reporting, and coverage.

mod common;

use vectory_svg::coverage;
use vectory_svg::{
    Attribute, AttributeValue, Length, SvgDocument, SvgElementName, SvgError, SvgNode, TransformOp,
    Unit, ViewBox,
};

#[test]
fn the_root_element_is_typed() {
    let document = SvgDocument::parse(common::fixture("primitives")).expect("fixture parses");
    assert_eq!(document.root.name, SvgElementName::Svg);
    assert_eq!(document.root.children.len(), 7);
    assert_eq!(
        document
            .root
            .children
            .iter()
            .map(|child| child.name.clone())
            .collect::<Vec<_>>(),
        vec![
            SvgElementName::Rect,
            SvgElementName::Circle,
            SvgElementName::Ellipse,
            SvgElementName::Line,
            SvgElementName::Polyline,
            SvgElementName::Polygon,
            SvgElementName::Path,
        ]
    );
}

#[test]
fn geometry_attributes_are_typed() {
    let document = SvgDocument::parse(common::fixture("primitives")).expect("fixture parses");
    let view_box = document
        .root
        .attribute(Attribute::ViewBox)
        .expect("the fixture declares a viewBox");
    assert_eq!(
        view_box,
        &AttributeValue::ViewBox(ViewBox {
            min_x: 0.0,
            min_y: 0.0,
            width: 120.0,
            height: 90.0
        })
    );
    assert_eq!(
        document.root.attribute(Attribute::Width),
        Some(&AttributeValue::Length(Length::user_units(120.0)))
    );
    let rect = &document.root.children[0];
    assert_eq!(
        rect.attribute(Attribute::Rx),
        Some(&AttributeValue::Length(Length::user_units(4.0)))
    );
    let polyline = &document.root.children[4];
    assert_eq!(
        polyline.attribute(Attribute::Points),
        Some(&AttributeValue::Points(vec![
            vectory_svg::Point::new(5.0, 80.0),
            vectory_svg::Point::new(20.0, 70.0),
            vectory_svg::Point::new(35.0, 85.0),
            vectory_svg::Point::new(50.0, 75.0),
        ]))
    );
    let path = &document.root.children[6];
    assert!(matches!(
        path.attribute(Attribute::D),
        Some(AttributeValue::Path(commands)) if commands.len() == 2
    ));
}

#[test]
fn presentation_attributes_stay_text() {
    let document = SvgDocument::parse(common::fixture("presentation")).expect("fixture parses");
    let group = &document.root.children[0];
    assert_eq!(
        group.attribute(Attribute::Fill),
        Some(&AttributeValue::Text("rebeccapurple".to_string()))
    );
    assert_eq!(
        group.attribute(Attribute::StrokeWidth),
        Some(&AttributeValue::Text("2".to_string()))
    );
}

#[test]
fn unknown_elements_keep_their_name() {
    let document = SvgDocument::parse(common::fixture("unsupported")).expect("fixture parses");
    let names = document
        .root
        .descendants()
        .map(|node| node.name.clone())
        .collect::<Vec<_>>();
    assert!(names.contains(&SvgElementName::Style));
    assert!(!names.contains(&SvgElementName::Other("style".to_string())));
    assert!(
        names.contains(&SvgElementName::Other("text".to_string())),
        "{names:?}"
    );
    assert!(names.contains(&SvgElementName::Other("foreignObject".to_string())));
    assert!(names.contains(&SvgElementName::Other("animate".to_string())));
}

#[test]
fn text_content_is_trimmed_and_indentation_is_dropped() {
    let document =
        SvgDocument::parse(common::fixture("gradients-defs-use")).expect("fixture parses");
    let title = document
        .root
        .children_named(&SvgElementName::Title)
        .next()
        .expect("the fixture has a title");
    assert_eq!(
        title.text.as_deref(),
        Some("Gradients, definitions, and references")
    );
    // No element keeps the whitespace that surrounds its children.
    for node in document.root.descendants() {
        if let Some(text) = &node.text {
            assert_eq!(text, text.trim(), "`{text}` should have been trimmed");
        }
    }
}

#[test]
fn serializing_is_canonical() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="1e2" height="50" viewBox="0 0 100 50">
   <g transform="translate( 1e1 , 20 ) scale(2)" fill="red">
      <path d="M 1e1 0 L 20 20 Z"/>
   </g>
</svg>"#,
    )
    .expect("document parses");
    let expected = "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"100\" height=\"50\" viewBox=\"0 0 100 50\">
  <g transform=\"translate(10,20) scale(2)\" fill=\"red\">
    <path d=\"M 10 0 L 20 20 Z\"/>
  </g>
</svg>
";
    assert_eq!(document.to_string(), expected);
}

#[test]
fn attribute_order_follows_the_source() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" height="2" width="1" viewBox="0 0 1 2"/>"#,
    )
    .expect("document parses");
    let attributes = document
        .root
        .attributes
        .iter()
        .map(|(attribute, _)| attribute.to_string())
        .collect::<Vec<_>>();
    assert_eq!(attributes, vec!["height", "width", "viewBox"]);
    assert!(document
        .to_string()
        .contains("height=\"2\" width=\"1\" viewBox=\"0 0 1 2\""));
}

#[test]
fn serialization_is_idempotent_for_every_valid_fixture() {
    for name in common::VALID {
        let document = SvgDocument::parse(common::fixture(name)).expect("fixture parses");
        let once = document.to_string();
        let reparsed = SvgDocument::parse(&once)
            .unwrap_or_else(|error| panic!("`{name}`: serialized output should reparse: {error}"));
        assert_eq!(
            &reparsed.to_string(),
            &once,
            "`{name}`: serializing twice is not byte-identical"
        );
        let third = SvgDocument::parse(&reparsed.to_string())
            .unwrap_or_else(|error| panic!("`{name}`: third generation should parse: {error}"));
        assert_eq!(
            &third.to_string(),
            &once,
            "`{name}`: third generation differs"
        );
        assert_eq!(
            reparsed, document,
            "`{name}`: the model changed across a round trip"
        );
    }
}

#[test]
fn a_document_built_by_hand_serializes_and_parses_back() {
    let mut root = SvgNode::new(SvgElementName::Svg);
    root.set_attribute(
        Attribute::Width,
        AttributeValue::Length(Length::user_units(10.0)),
    );
    root.set_attribute(
        Attribute::Height,
        AttributeValue::Length(Length::user_units(20.0)),
    );
    let mut path = SvgNode::new(SvgElementName::Path);
    path.set_attribute(
        Attribute::D,
        AttributeValue::Path(vec![
            vectory_svg::PathCommand::MoveTo(vectory_svg::Point::new(0.0, 0.0)),
            vectory_svg::PathCommand::LineTo(vectory_svg::Point::new(10.0, 20.0)),
            vectory_svg::PathCommand::Close,
        ]),
    );
    path.set_attribute(
        Attribute::Transform,
        AttributeValue::TransformList(vec![TransformOp::Scale { sx: 2.0, sy: 2.0 }]),
    );
    root.push_child(path);
    let document = SvgDocument::new(root);
    let text = document.to_string();
    assert_eq!(
        text,
        "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"20\">
  <path d=\"M 0 0 L 10 20 Z\" transform=\"scale(2)\"/>
</svg>
"
    );
    assert_eq!(SvgDocument::parse(&text).expect("output parses"), document);
}

#[test]
fn escaping_round_trips_exactly() {
    let text = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\" \
                data-note=\"a&amp;b&lt;c&gt;d&quot;e&#10;f&#9;g&#13;h\">\
                <title>1 &lt; 2 &amp; 3 &gt; 2&#13;
second line</title>\
                <rect x=\"0\" y=\"0\" width=\"1\" height=\"1\"/>\
                </svg>";
    let document = SvgDocument::parse(text).expect("document parses");
    let once = document.to_string();
    let reparsed = SvgDocument::parse(&once).expect("output parses");
    assert_eq!(reparsed, document);
    assert_eq!(&reparsed.to_string(), &once);
    // The escaped forms are preserved rather than collapsed.
    assert!(once.contains("data-note=\"a&amp;b&lt;c&gt;d&quot;e&#10;f&#9;g&#13;h\""));
    assert!(once.contains("3 &gt; 2&#13;"));
}

#[test]
fn the_xlink_declaration_is_emitted_only_when_it_is_used() {
    let with_xlink =
        SvgDocument::parse(common::fixture("gradients-defs-use")).expect("fixture parses");
    assert!(with_xlink.to_string().contains("xmlns:xlink="));
    let without = SvgDocument::parse(common::fixture("primitives")).expect("fixture parses");
    assert!(!without.to_string().contains("xmlns:xlink="));
    assert!(without
        .to_string()
        .contains("xmlns=\"http://www.w3.org/2000/svg\""));
}

#[test]
fn an_empty_element_closes_itself() {
    let document = SvgDocument::parse(common::fixture("minimal")).expect("fixture parses");
    assert_eq!(
        document.to_string(),
        "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<svg xmlns=\"http://www.w3.org/2000/svg\"/>
"
    );
}

#[test]
fn an_empty_path_data_is_valid_and_stays_empty() {
    let document = SvgDocument::parse(common::fixture("empty-path")).expect("fixture parses");
    for node in &document.root.children {
        assert_eq!(
            node.attribute(Attribute::D),
            Some(&AttributeValue::Path(vec![]))
        );
    }
    let text = document.to_string();
    assert_eq!(text.matches("d=\"\"").count(), 2);
    assert_eq!(SvgDocument::parse(&text).expect("output parses"), document);
}

#[test]
fn malformed_xml_is_reported_as_an_xml_error() {
    match SvgDocument::parse(common::fixture("malformed-xml")) {
        Err(SvgError::Xml(error)) => assert!(!error.to_string().is_empty()),
        other => panic!("expected an XML error, got {other:?}"),
    }
}

#[test]
fn a_malformed_path_is_reported_with_its_offset() {
    match SvgDocument::parse(common::fixture("malformed-path")) {
        Err(SvgError::Path(error)) => {
            assert_eq!(
                error.kind,
                vectory_svg::PathErrorKind::UnexpectedCharacter('x')
            );
            assert_eq!(error.offset, 13);
            assert_eq!(
                error.to_string(),
                "malformed path data at byte 13: unexpected character `x`"
            );
        }
        other => panic!("expected a path error, got {other:?}"),
    }
}

#[test]
fn a_malformed_transform_is_reported() {
    match SvgDocument::parse(common::fixture("malformed-transform")) {
        Err(SvgError::Transform(error)) => {
            assert_eq!(
                error.kind,
                vectory_svg::TransformErrorKind::InvalidArgumentCount {
                    function: "rotate".to_string(),
                    count: 2
                }
            );
        }
        other => panic!("expected a transform error, got {other:?}"),
    }
}

#[test]
fn a_malformed_number_is_reported_against_its_attribute() {
    for (text, attribute, value, offset) in [
        (
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><rect width=\"wide\" height=\"1\"/></svg>",
            Attribute::Width,
            "wide",
            0,
        ),
        (
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><circle r=\"1 \u{e9}\"/></svg>",
            Attribute::R,
            "1 \u{e9}",
            2,
        ),
        (
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\" viewBox=\"0 0 -1 1\"/>",
            Attribute::ViewBox,
            "0 0 -1 1",
            0,
        ),
        (
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\" viewBox=\"0 0 1\"/>",
            Attribute::ViewBox,
            "0 0 1",
            5,
        ),
        (
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><polyline points=\"1 2 3\"/></svg>",
            Attribute::Points,
            "1 2 3",
            5,
        ),
    ] {
        match SvgDocument::parse(text) {
            Err(SvgError::Numeric {
                attribute: found,
                value: found_value,
                offset: found_offset,
            }) => {
                assert_eq!(found, attribute, "{text}");
                assert_eq!(found_value, value, "{text}");
                assert_eq!(found_offset, offset, "{text}");
            }
            other => panic!("expected a numeric error for `{text}`, got {other:?}"),
        }
    }
}

#[test]
fn lengths_keep_their_unit_and_empty_values_stay_empty() {
    let document = SvgDocument::parse(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\" viewBox=\"0 0 10 10\">\
         <rect width=\"50%\" height=\"  \"/><rect width=\"1cm\" height=\"2.5pt\" x=\".5e1\"/>\
         </svg>",
    )
    .expect("document parses");
    let first = &document.root.children[0];
    assert_eq!(
        first.attribute(Attribute::Width),
        Some(&AttributeValue::Length(Length::new(50.0, Unit::Percent)))
    );
    assert_eq!(
        first.attribute(Attribute::Height),
        Some(&AttributeValue::Empty)
    );
    let second = &document.root.children[1];
    assert_eq!(
        second.attribute(Attribute::Width),
        Some(&AttributeValue::Length(Length::new(1.0, Unit::Cm)))
    );
    assert_eq!(
        second.attribute(Attribute::Height),
        Some(&AttributeValue::Length(Length::new(2.5, Unit::Pt)))
    );
    assert_eq!(
        second.attribute(Attribute::X),
        Some(&AttributeValue::Length(Length::user_units(5.0)))
    );
    // An unknown unit is a malformed value.
    match SvgDocument::parse(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\">\
         <rect width=\"1km\" height=\"1\"/></svg>",
    ) {
        Err(SvgError::Numeric {
            attribute, offset, ..
        }) => {
            assert_eq!(attribute, Attribute::Width);
            assert_eq!(offset, 1);
        }
        other => panic!("expected a numeric error, got {other:?}"),
    }
}

#[test]
fn a_document_whose_root_is_not_svg_is_rejected() {
    match SvgDocument::parse("<g xmlns=\"http://www.w3.org/2000/svg\"/>") {
        Err(SvgError::MissingSvgRoot { found }) => assert_eq!(found, "g"),
        other => panic!("expected a missing root error, got {other:?}"),
    }
}

#[test]
fn an_empty_transform_list_is_valid() {
    let document = SvgDocument::parse(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\">\
         <rect width=\"1\" height=\"1\" transform=\"  \"/></svg>",
    )
    .expect("document parses");
    assert_eq!(
        document.root.children[0].attribute(Attribute::Transform),
        Some(&AttributeValue::TransformList(vec![]))
    );
}

#[test]
fn find_by_id_searches_the_whole_document() {
    let document =
        SvgDocument::parse(common::fixture("gradients-defs-use")).expect("fixture parses");
    let dot = document
        .root
        .find_by_id("dot")
        .expect("the fixture has a dot");
    assert_eq!(dot.name, SvgElementName::Path);
    assert!(document.root.find_by_id("absent").is_none());
}

#[test]
fn descendants_visit_the_document_in_order() {
    let document =
        SvgDocument::parse(common::fixture("nested-transforms")).expect("fixture parses");
    let names = document
        .root
        .descendants()
        .map(|node| node.name.to_string())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        vec!["svg", "g", "g", "rect", "path", "circle", "line"]
    );
}

#[test]
fn coverage_counts_typed_and_untyped_content() {
    let report = coverage::report(
        &SvgDocument::parse(common::fixture("primitives")).expect("fixture parses"),
    );
    assert!(report.is_fully_typed());
    assert_eq!(report.element_count, 8);
    assert_eq!(report.typed_element_count, 8);
    assert_eq!(report.shape_count, 7);

    let report = coverage::report(
        &SvgDocument::parse(common::fixture("unsupported")).expect("fixture parses"),
    );
    assert!(!report.is_fully_typed());
    assert_eq!(report.shape_count, 2);
    assert_eq!(report.untyped_elements.get("text"), Some(&1));
    assert_eq!(report.untyped_elements.get("foreignObject"), Some(&1));
    assert_eq!(report.untyped_elements.get("animate"), Some(&1));
    // Attributes the model has a name for are typed, whichever element they
    // sit on; the ones it has never heard of are counted here.
    assert_eq!(report.untyped_attributes.get("class"), None);
    assert_eq!(report.untyped_attributes.get("style"), None);
    assert_eq!(report.untyped_attributes.get("stroke-dasharray"), None);
    assert_eq!(report.untyped_attributes.get("attributeName"), Some(&1));
    assert_eq!(report.untyped_attributes.get("xmlns"), None);
}

#[test]
fn the_coverage_tables_agree_with_the_parsers() {
    assert_eq!(coverage::TYPED_ELEMENTS.len(), 15);
    assert_eq!(coverage::SHAPE_ELEMENTS.len(), 7);
    assert_eq!(coverage::PATH_COMMAND_LETTERS.len(), 20);
    assert_eq!(coverage::TRANSFORM_FUNCTIONS.len(), 6);
    for name in coverage::TYPED_ELEMENTS {
        assert!(
            SvgElementName::from_name(name).is_typed(),
            "`{name}` should be typed"
        );
    }
    for name in coverage::SHAPE_ELEMENTS {
        assert!(SvgElementName::from_name(name).is_shape());
    }
    for letter in coverage::PATH_COMMAND_LETTERS {
        let input = format!("M0 0{letter}");
        match vectory_svg::path::parse_path_data(&input) {
            // A close takes no arguments, so it parses on its own.
            Ok(commands) => assert!(
                matches!(letter, 'Z' | 'z'),
                "`{letter}` should need arguments, but parsed to {commands:?}"
            ),
            Err(error) => assert_ne!(
                error.kind,
                vectory_svg::PathErrorKind::UnknownCommand(*letter),
                "`{letter}` should be a known command"
            ),
        }
    }
    for name in coverage::TRANSFORM_FUNCTIONS {
        assert!(vectory_svg::transform::parse_transform_list(&format!("{name}(")).is_err());
    }
}

#[test]
fn the_error_messages_name_the_attribute_and_offset() {
    let error = SvgDocument::parse(common::fixture("malformed-path")).unwrap_err();
    assert!(error.to_string().contains("byte 13"));
    let error = SvgDocument::parse(common::fixture("malformed-transform")).unwrap_err();
    assert!(error.to_string().contains("does not accept 2 arguments"));
    let error = SvgDocument::parse("<g/>").unwrap_err();
    assert!(error.to_string().contains("not `svg`"));
}
