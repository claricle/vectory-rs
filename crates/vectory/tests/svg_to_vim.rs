//! Conversion of the SVG document fixtures through the main crate.

use vectory::svg::{Attribute, AttributeValue, SvgDocument};
use vectory::vim::{
    Color, Drawing, FillRule, Geometry, Linecap, Linejoin, Loss, LossKind, Paint, PathCommand,
    Point, Shape, Transform, VimError,
};

const FIXTURES: &[(&str, &str, usize, usize)] = &[
    (
        "primitives",
        include_str!("../../vectory-svg/tests/fixtures/primitives.svg"),
        7,
        0,
    ),
    (
        "path-commands",
        include_str!("../../vectory-svg/tests/fixtures/path-commands.svg"),
        3,
        0,
    ),
    (
        "nested-transforms",
        include_str!("../../vectory-svg/tests/fixtures/nested-transforms.svg"),
        4,
        0,
    ),
    (
        "gradients-defs-use",
        include_str!("../../vectory-svg/tests/fixtures/gradients-defs-use.svg"),
        3,
        6,
    ),
    (
        "presentation",
        include_str!("../../vectory-svg/tests/fixtures/presentation.svg"),
        5,
        1,
    ),
    (
        "viewbox-percent",
        include_str!("../../vectory-svg/tests/fixtures/viewbox-percent.svg"),
        2,
        0,
    ),
    (
        "unsupported",
        include_str!("../../vectory-svg/tests/fixtures/unsupported.svg"),
        2,
        9,
    ),
    (
        "empty-path",
        include_str!("../../vectory-svg/tests/fixtures/empty-path.svg"),
        2,
        0,
    ),
];

fn document(name: &str) -> SvgDocument {
    let (_, text, _, _) = FIXTURES
        .iter()
        .find(|fixture| fixture.0 == name)
        .expect("fixture exists");
    SvgDocument::parse(text).expect("fixture parses")
}

fn convert(name: &str) -> (Drawing, Vec<Loss>) {
    vectory::svg_to_vim(&document(name)).expect("fixture converts")
}

fn leaves(shapes: &[Shape]) -> Vec<&Shape> {
    let mut result = Vec::new();
    for shape in shapes {
        assert_eq!(shape.transform, Transform::identity());
        match &shape.geometry {
            Geometry::Group(children) => result.extend(leaves(children)),
            Geometry::Path(_) => result.push(shape),
            other => panic!("expected a path, found {other:?}"),
        }
    }
    result
}

fn path(shape: &Shape) -> &[PathCommand] {
    let Geometry::Path(commands) = &shape.geometry else {
        panic!("expected path geometry");
    };
    commands
}

fn summary(losses: &[Loss]) -> Vec<(LossKind, &str)> {
    assert!(losses.iter().all(|loss| !loss.detail.is_empty()));
    losses
        .iter()
        .map(|loss| (loss.kind, loss.subject.as_str()))
        .collect()
}

#[test]
fn document_fixtures_produce_paths_and_account_for_losses() {
    for &(name, text, shape_count, loss_count) in FIXTURES {
        let document = SvgDocument::parse(text).expect("fixture parses");
        let original = document.clone();
        let (drawing, losses) = vectory::svg_to_vim::convert(&document).expect("fixture converts");
        assert_eq!(document, original, "{name}: source changed");
        assert_eq!(leaves(&drawing.shapes).len(), shape_count, "{name}");
        assert_eq!(losses.len(), loss_count, "{name}: {losses:?}");
        // Path normalization must preserve every ledger detail, including order.
        let (_, existing_losses) = vectory::vim::from_svg(&document).expect("fixture converts");
        assert_eq!(losses, existing_losses, "{name}");
    }
}

#[test]
fn all_seven_primitives_become_paths_without_approximating_arcs() {
    let (drawing, _) = convert("primitives");
    assert_eq!((drawing.width, drawing.height), (120.0, 90.0));
    let shapes = leaves(&drawing.shapes);
    let rounded = path(shapes[0]);
    assert_eq!(rounded[0], PathCommand::MoveTo(Point::new(9.0, 5.0)));
    assert_eq!(
        rounded
            .iter()
            .filter(|command| matches!(
                command,
                PathCommand::ArcTo {
                    rx: 4.0,
                    ry: 4.0,
                    ..
                }
            ))
            .count(),
        4
    );
    assert_eq!(rounded.last(), Some(&PathCommand::Close));
    for (index, cx, cy, rx, ry) in [(1, 75.0, 20.0, 12.0, 12.0), (2, 30.0, 60.0, 18.0, 10.0)] {
        let commands = path(shapes[index]);
        assert_eq!(commands.len(), 4);
        assert_eq!(commands[0], PathCommand::MoveTo(Point::new(cx + rx, cy)));
        for (command, x) in commands[1..3].iter().zip([cx - rx, cx + rx]) {
            assert!(
                matches!(command, PathCommand::ArcTo { rx: a, ry: b, end, .. }
                if *a == rx && *b == ry && *end == Point::new(x, cy))
            );
        }
        assert_eq!(commands[3], PathCommand::Close);
    }
    assert_eq!(
        path(shapes[3]),
        [
            PathCommand::MoveTo(Point::new(55.0, 50.0)),
            PathCommand::LineTo(Point::new(110.0, 80.0))
        ]
    );
    assert_eq!(
        path(shapes[4]),
        [
            PathCommand::MoveTo(Point::new(5.0, 80.0)),
            PathCommand::LineTo(Point::new(20.0, 70.0)),
            PathCommand::LineTo(Point::new(35.0, 85.0)),
            PathCommand::LineTo(Point::new(50.0, 75.0))
        ]
    );
    assert_eq!(
        path(shapes[5]),
        [
            PathCommand::MoveTo(Point::new(60.0, 55.0)),
            PathCommand::LineTo(Point::new(90.0, 55.0)),
            PathCommand::LineTo(Point::new(75.0, 85.0)),
            PathCommand::Close
        ]
    );
    assert_eq!(
        path(shapes[6]),
        [
            PathCommand::MoveTo(Point::new(10.0, 10.0)),
            PathCommand::LineTo(Point::new(20.0, 20.0))
        ]
    );
}

#[test]
fn zero_width_rectangles_remain_non_rendering_paths() {
    assert_non_rendering_rectangle(0, 50);
}

#[test]
fn zero_height_rectangles_remain_non_rendering_paths() {
    assert_non_rendering_rectangle(50, 0);
}

fn assert_non_rendering_rectangle(width: u32, height: u32) {
    for radius in [0, 8] {
        for transform in ["", "translate(5 7) scale(2 3)", "rotate(30)"] {
            let source = format!(
                r#"<svg width="100" height="100">
                    <g transform="{transform}" fill="none" stroke="black" stroke-width="4">
                        <rect x="10" y="10" width="{width}" height="{height}" rx="{radius}" ry="{radius}"/>
                    </g>
                </svg>"#
            );
            let document = SvgDocument::parse(&source).expect("rectangle parses");
            let (drawing, losses) = vectory::svg_to_vim(&document).expect("rectangle converts");
            assert!(losses.is_empty(), "{source}: {losses:?}");
            let shapes = leaves(&drawing.shapes);
            assert_eq!(shapes.len(), 1);
            assert_eq!(shapes[0].style.stroke, Some(Paint::Color(Color::BLACK)));
            assert_eq!(shapes[0].style.stroke_width, 4.0);
            assert!(
                path(shapes[0]).is_empty(),
                "zero-sized rectangle must not draw a stroke: {source}: {:?}",
                path(shapes[0])
            );

            let output = vectory::vim::to_svg_string(&drawing);
            let reparsed = SvgDocument::parse(&output).expect("output parses");
            let (round_trip, losses) = vectory::vim::from_svg(&reparsed).expect("output converts");
            assert!(losses.is_empty());
            assert!(path(leaves(&round_trip.shapes)[0]).is_empty(), "{output}");
        }
    }
}

#[test]
fn existing_path_commands_and_empty_paths_are_preserved() {
    for name in ["path-commands", "empty-path"] {
        let document = document(name);
        let (drawing, losses) = vectory::svg_to_vim(&document).expect("fixture converts");
        assert!(losses.is_empty());
        for (node, shape) in document.root.children.iter().zip(&drawing.shapes) {
            match node.attribute(Attribute::D) {
                Some(AttributeValue::Path(commands)) => assert_eq!(path(shape), commands),
                Some(AttributeValue::Empty) => assert!(path(shape).is_empty()),
                other => panic!("unexpected path data: {other:?}"),
            }
        }
    }
}

#[test]
fn nested_transforms_are_baked_into_path_coordinates() {
    let (drawing, _) = convert("nested-transforms");
    assert!(matches!(drawing.shapes[0].geometry, Geometry::Group(_)));
    let shapes = leaves(&drawing.shapes);
    let expected = [
        Point::new(210.0, 220.0 - 200.0 * 2.0_f64.sqrt()),
        Point::new(210.0, 220.0 - 180.0 * 2.0_f64.sqrt()),
    ];
    for (command, expected) in path(shapes[1]).iter().zip(expected) {
        let actual = command.end_point().expect("line endpoint");
        assert!((actual.x - expected.x).abs() < 1e-9);
        assert!((actual.y - expected.y).abs() < 1e-9);
    }
    assert_eq!(
        path(shapes[2])[0],
        PathCommand::MoveTo(Point::new(28.0, 34.0))
    );
    assert_eq!(
        path(shapes[3]),
        [
            PathCommand::MoveTo(Point::new(5.0, 5.0)),
            PathCommand::LineTo(Point::new(25.0, 5.0))
        ]
    );
}

#[test]
fn presentation_styles_inherit_and_invalid_paint_is_reported() {
    let (drawing, losses) = convert("presentation");
    let shapes = leaves(&drawing.shapes);
    for shape in &shapes[..4] {
        assert_eq!(shape.style.opacity, 0.5);
        assert_eq!(shape.style.stroke_linecap, Linecap::Round);
        assert_eq!(shape.style.stroke_linejoin, Linejoin::Bevel);
        assert_eq!(shape.style.fill_rule, FillRule::EvenOdd);
    }
    assert_eq!(shapes[0].style.fill, Some(Paint::CurrentColor));
    assert_eq!(
        shapes[0].style.stroke,
        Some(Paint::Color(Color::rgb(26, 51, 77)))
    );
    assert_eq!(shapes[0].style.stroke_width, 2.0);
    assert_eq!(
        shapes[1].style.fill,
        Some(Paint::Color(Color::rgb(0, 255, 0)))
    );
    assert_eq!(
        shapes[1].style.stroke,
        Some(Paint::Color(Color::rgba(255, 0, 0, 128)))
    );
    assert_eq!(
        shapes[2].style.fill,
        Some(Paint::Color(Color::rgba(17, 34, 51, 68)))
    );
    assert_eq!(shapes[2].style.fill_opacity, 0.25);
    assert_eq!(shapes[2].style.stroke_opacity, 0.5);
    assert_eq!(
        shapes[3].style.stroke,
        Some(Paint::Color(Color::TRANSPARENT))
    );
    assert_eq!(shapes[3].style.stroke_width, 150.0);
    assert_eq!(shapes[4].style.fill, Some(Paint::Color(Color::BLACK)));
    assert_eq!(
        summary(&losses),
        [(LossKind::UnsupportedStyleValue, "rect@fill")]
    );
    assert!(losses[0].detail.contains("not-a-color"));
}

#[test]
fn definitions_expand_only_at_use_sites_and_missing_features_have_losses() {
    let (drawing, losses) = convert("gradients-defs-use");
    assert_eq!(
        drawing.metadata("title"),
        Some("Gradients, definitions, and references")
    );
    assert_eq!(
        drawing.metadata("desc"),
        Some("Covers paint servers, defs, symbol, and use.")
    );
    let shapes = leaves(&drawing.shapes);
    assert_eq!(shapes.len(), 3);
    assert_eq!(shapes[0].style.fill, Some(Paint::Uri("#fade".into())));
    assert_eq!(
        path(shapes[1])[0],
        PathCommand::MoveTo(Point::new(20.0, 30.0))
    );
    assert_eq!(
        path(shapes[2]),
        [
            PathCommand::MoveTo(Point::new(40.0, 40.0)),
            PathCommand::LineTo(Point::new(50.0, 40.0)),
            PathCommand::LineTo(Point::new(50.0, 50.0)),
            PathCommand::LineTo(Point::new(40.0, 50.0)),
            PathCommand::Close
        ]
    );
    assert_eq!(
        summary(&losses),
        [
            (LossKind::UnsupportedElement, "linearGradient"),
            (LossKind::UnsupportedPaintDefinition, "rect@fill"),
            (LossKind::UnsupportedAttribute, "path@id"),
            (LossKind::UnsupportedAttribute, "symbol@id"),
            (LossKind::UnsupportedAttribute, "symbol@viewBox"),
            (LossKind::UnresolvedReference, "use#missing"),
        ]
    );
}

#[test]
fn percentages_resolve_against_the_viewport() {
    let (drawing, _) = convert("viewbox-percent");
    assert_eq!((drawing.width, drawing.height), (100.0, 50.0));
    assert_eq!(drawing.view_box.expect("viewBox retained").width, 200.0);
    assert_eq!(
        path(&drawing.shapes[0]),
        [
            PathCommand::MoveTo(Point::new(10.0, 5.0)),
            PathCommand::LineTo(Point::new(60.0, 5.0)),
            PathCommand::LineTo(Point::new(60.0, 17.5)),
            PathCommand::LineTo(Point::new(10.0, 17.5)),
            PathCommand::Close
        ]
    );
}

#[test]
fn unsupported_content_is_accounted_for() {
    let (drawing, losses) = convert("unsupported");
    assert_eq!(leaves(&drawing.shapes).len(), 2);
    assert_eq!(
        summary(&losses),
        [
            (LossKind::UnsupportedElement, "style"),
            (LossKind::UnsupportedElement, "text"),
            (LossKind::UnsupportedElement, "foreignObject"),
            (LossKind::UnsupportedElement, "animate"),
            (LossKind::UnsupportedElement, "title"),
            (LossKind::UnsupportedAttribute, "circle@style"),
            (LossKind::UnsupportedAttribute, "circle@stroke-dasharray"),
            (LossKind::UnsupportedAttribute, "g@class"),
            (LossKind::UnsupportedAttribute, "g@id"),
        ]
    );
}

#[test]
fn conversion_errors_are_returned_to_the_caller() {
    let minimal = SvgDocument::parse(include_str!("../../vectory-svg/tests/fixtures/minimal.svg"))
        .expect("fixture parses");
    assert!(matches!(
        vectory::svg_to_vim(&minimal),
        Err(VimError::MissingViewport)
    ));
    let percentage = SvgDocument::parse(r#"<svg width="50%" height="50%"/>"#).expect("parses");
    assert!(matches!(
        vectory::svg_to_vim(&percentage),
        Err(VimError::UnresolvablePercentage { .. })
    ));
    let mut wrong_root = document("primitives");
    wrong_root.root.name = vectory::svg::SvgElementName::G;
    assert!(matches!(
        vectory::svg_to_vim(&wrong_root),
        Err(VimError::UnexpectedRoot { .. })
    ));
}
