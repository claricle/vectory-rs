//! Tests of the SVG to VIM to SVG round trip and of the loss ledger.
//!
//! The geometric comparison uses a reference resolver written against the
//! `vectory-svg` API only, so that the transformer is checked against an
//! independent reading of the same document rather than against itself.

mod common;

use vectory_svg::path::transform_path_commands;
use vectory_svg::{
    compose, Attribute, AttributeValue, PathCommand, Point, SvgDocument, SvgElementName, SvgNode,
    Transform, Unit, ViewBox,
};
use vectory_vim::{Drawing, Geometry, Loss, LossKind, Shape, VimError};

/// The coordinate comparison tolerance, in user units.
const TOLERANCE: f64 = 1e-9;

// ---------------------------------------------------------------------------
// A reference resolver, independent of the transformer.

/// Resolves a document to the path of every shape it draws, in root user space.
///
/// This is the reference the transformer is compared against: it reads the same
/// attributes, composes the same transforms, and resolves the same lengths, but
/// shares no code with `vectory-vim`.
fn reference_paths(document: &SvgDocument) -> Vec<Vec<PathCommand>> {
    let mut paths = Vec::new();
    let viewport = reference_viewport(&document.root);
    walk(
        &document.root,
        Transform::identity(),
        document,
        viewport,
        &mut paths,
        0,
    );
    paths
}

/// Reads the viewport size a document establishes.
fn reference_viewport(root: &SvgNode) -> (f64, f64) {
    let view_box = match root.attribute(Attribute::ViewBox) {
        Some(AttributeValue::ViewBox(view_box)) => Some(*view_box),
        _ => None,
    };
    let width = reference_dimension(root, Attribute::Width, view_box.map(|view| view.width));
    let height = reference_dimension(root, Attribute::Height, view_box.map(|view| view.height));
    (width, height)
}

/// Reads one root dimension, resolving a percentage against the viewBox.
fn reference_dimension(root: &SvgNode, attribute: Attribute, fallback: Option<f64>) -> f64 {
    match root.attribute(attribute) {
        Some(AttributeValue::Length(length)) => match length.unit {
            Unit::Percent => fallback.unwrap_or(0.0) * length.value / 100.0,
            _ => length.value,
        },
        _ => fallback.unwrap_or(0.0),
    }
}

/// Walks an element tree, composing transforms and collecting shape paths.
fn walk(
    node: &SvgNode,
    transform: Transform,
    document: &SvgDocument,
    viewport: (f64, f64),
    paths: &mut Vec<Vec<PathCommand>>,
    depth: usize,
) {
    let transform = transform.multiply(local_transform(node));
    match &node.name {
        SvgElementName::G | SvgElementName::Svg => {
            for child in &node.children {
                walk(child, transform, document, viewport, paths, depth);
            }
        }
        SvgElementName::Use => {
            let Some(id) = reference_of(node) else {
                return;
            };
            let Some(target) = document.root.find_by_id(&id) else {
                return;
            };
            if depth > 8 {
                return;
            }
            let offset = Transform::translate(
                dimension(node, Attribute::X, viewport.0),
                dimension(node, Attribute::Y, viewport.1),
            );
            let inner = transform.multiply(offset).multiply(local_transform(target));
            match &target.name {
                SvgElementName::Symbol | SvgElementName::Svg => {
                    for child in &target.children {
                        walk(child, inner, document, viewport, paths, depth + 1);
                    }
                }
                _ => walk(target, inner, document, viewport, paths, depth + 1),
            }
        }
        name if name.is_shape() => {
            let path = shape_path(node, viewport);
            paths.push(transform_path_commands(&path, transform));
        }
        _ => {}
    }
}

/// Reads an element's own transform list.
fn local_transform(node: &SvgNode) -> Transform {
    match node.attribute(Attribute::Transform) {
        Some(AttributeValue::TransformList(ops)) => compose(ops),
        _ => Transform::identity(),
    }
}

/// Reads the fragment a `use` element references.
fn reference_of(node: &SvgNode) -> Option<String> {
    let text = node
        .attribute(Attribute::Href)
        .or_else(|| node.attribute(Attribute::XlinkHref))
        .map(std::string::ToString::to_string)?;
    text.trim().strip_prefix('#').map(str::to_string)
}

/// Reads a length-valued attribute, resolving percentages against `reference`.
fn dimension(node: &SvgNode, attribute: Attribute, reference: f64) -> f64 {
    match node.attribute(attribute) {
        Some(AttributeValue::Length(length)) => match length.unit {
            Unit::Percent => reference * length.value / 100.0,
            _ => length.value,
        },
        _ => 0.0,
    }
}

/// Builds the path of a shape element in its own coordinate system.
fn shape_path(node: &SvgNode, viewport: (f64, f64)) -> Vec<PathCommand> {
    let width = viewport.0;
    let height = viewport.1;
    let diagonal = ((width * width + height * height) / 2.0).sqrt();
    let read = |attribute: Attribute, base: f64| dimension(node, attribute, base);
    match &node.name {
        SvgElementName::Path => match node.attribute(Attribute::D) {
            Some(AttributeValue::Path(commands)) => commands.clone(),
            _ => Vec::new(),
        },
        SvgElementName::Rect => {
            let left = read(Attribute::X, width);
            let top = read(Attribute::Y, height);
            let width = read(Attribute::Width, width);
            let height = read(Attribute::Height, height);
            let radii = match (node.attribute(Attribute::Rx), node.attribute(Attribute::Ry)) {
                (Some(AttributeValue::Length(rx)), Some(AttributeValue::Length(ry))) => {
                    (rx.value, ry.value)
                }
                (Some(AttributeValue::Length(radius)), _)
                | (_, Some(AttributeValue::Length(radius))) => (radius.value, radius.value),
                _ => (0.0, 0.0),
            };
            let rx = radii.0.min(width / 2.0);
            let ry = radii.1.min(height / 2.0);
            let right = left + width;
            let bottom = top + height;
            let corner = |end: Point| PathCommand::ArcTo {
                rx,
                ry,
                x_axis_rotation: 0.0,
                large_arc: false,
                sweep: true,
                end,
            };
            if rx <= 0.0 || ry <= 0.0 {
                vec![
                    PathCommand::MoveTo(Point::new(left, top)),
                    PathCommand::LineTo(Point::new(right, top)),
                    PathCommand::LineTo(Point::new(right, bottom)),
                    PathCommand::LineTo(Point::new(left, bottom)),
                    PathCommand::Close,
                ]
            } else {
                vec![
                    PathCommand::MoveTo(Point::new(left + rx, top)),
                    PathCommand::LineTo(Point::new(right - rx, top)),
                    corner(Point::new(right, top + ry)),
                    PathCommand::LineTo(Point::new(right, bottom - ry)),
                    corner(Point::new(right - rx, bottom)),
                    PathCommand::LineTo(Point::new(left + rx, bottom)),
                    corner(Point::new(left, bottom - ry)),
                    PathCommand::LineTo(Point::new(left, top + ry)),
                    corner(Point::new(left + rx, top)),
                    PathCommand::Close,
                ]
            }
        }
        SvgElementName::Circle => {
            let cx = read(Attribute::Cx, width);
            let cy = read(Attribute::Cy, height);
            let r = read(Attribute::R, diagonal);
            let half = |sign: f64| PathCommand::ArcTo {
                rx: r,
                ry: r,
                x_axis_rotation: 0.0,
                large_arc: true,
                sweep: true,
                end: Point::new(cx + sign * r, cy),
            };
            vec![
                PathCommand::MoveTo(Point::new(cx + r, cy)),
                half(-1.0),
                half(1.0),
                PathCommand::Close,
            ]
        }
        SvgElementName::Ellipse => {
            let cx = read(Attribute::Cx, width);
            let cy = read(Attribute::Cy, height);
            let rx = read(Attribute::Rx, width);
            let ry = read(Attribute::Ry, height);
            let half = |sign: f64| PathCommand::ArcTo {
                rx,
                ry,
                x_axis_rotation: 0.0,
                large_arc: true,
                sweep: true,
                end: Point::new(cx + sign * rx, cy),
            };
            vec![
                PathCommand::MoveTo(Point::new(cx + rx, cy)),
                half(-1.0),
                half(1.0),
                PathCommand::Close,
            ]
        }
        SvgElementName::Line => vec![
            PathCommand::MoveTo(Point::new(
                read(Attribute::X1, width),
                read(Attribute::Y1, height),
            )),
            PathCommand::LineTo(Point::new(
                read(Attribute::X2, width),
                read(Attribute::Y2, height),
            )),
        ],
        SvgElementName::Polyline | SvgElementName::Polygon => {
            let mut commands = Vec::new();
            if let Some(AttributeValue::Points(points)) = node.attribute(Attribute::Points) {
                if let Some(first) = points.first() {
                    commands.push(PathCommand::MoveTo(*first));
                }
                for point in points.iter().skip(1) {
                    commands.push(PathCommand::LineTo(*point));
                }
                if node.name == SvgElementName::Polygon && !points.is_empty() {
                    // Checked by identity above: only a polygon closes.
                    assert!(matches!(node.name, SvgElementName::Polygon));
                    commands.push(PathCommand::Close);
                }
            }
            commands
        }
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------

/// Rewrites horizontal and vertical lines as lines, so two command streams that
/// draw the same thing compare equal.
fn normalize(commands: &[PathCommand]) -> Vec<PathCommand> {
    let mut current = Point::ZERO;
    let mut start = Point::ZERO;
    let mut normalized = Vec::with_capacity(commands.len());
    for command in commands {
        match *command {
            PathCommand::MoveTo(point) => {
                current = point;
                start = point;
                normalized.push(*command);
            }
            PathCommand::HorizTo(x) => {
                current = Point::new(x, current.y);
                normalized.push(PathCommand::LineTo(current));
            }
            PathCommand::VertTo(y) => {
                current = Point::new(current.x, y);
                normalized.push(PathCommand::LineTo(current));
            }
            PathCommand::Close => {
                current = start;
                normalized.push(PathCommand::Close);
            }
            other => {
                if let Some(point) = other.end_point() {
                    current = point;
                }
                normalized.push(other);
            }
        }
    }
    normalized
}

/// Flattens a drawing's shapes into normalized paths, in document order.
fn drawing_paths(shapes: &[Shape]) -> Vec<Vec<PathCommand>> {
    let mut paths = Vec::new();
    for shape in shapes {
        let geometry = shape.resolved_geometry();
        match &geometry {
            Geometry::Group(children) => paths.extend(drawing_paths(children)),
            other => paths.push(normalize(&other.to_path())),
        }
    }
    paths
}

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() <= TOLERANCE.max(right.abs() * TOLERANCE)
}

fn close_point(left: Point, right: Point) -> bool {
    close(left.x, right.x) && close(left.y, right.y)
}

/// Compares two normalized command streams.
fn assert_paths_equal(name: &str, reference: &[Vec<PathCommand>], actual: &[Vec<PathCommand>]) {
    assert_eq!(
        reference.len(),
        actual.len(),
        "`{name}`: the drawing holds a different number of shapes"
    );
    for (index, (expected, found)) in reference.iter().zip(actual).enumerate() {
        assert_eq!(
            expected.len(),
            found.len(),
            "`{name}`: shape {index} has a different number of commands"
        );
        for (position, (expected, found)) in expected.iter().zip(found).enumerate() {
            let label =
                format!("`{name}`: shape {index} command {position}: {expected:?} vs {found:?}");
            match (expected, found) {
                (PathCommand::MoveTo(a), PathCommand::MoveTo(b))
                | (PathCommand::LineTo(a), PathCommand::LineTo(b))
                | (PathCommand::SmoothQuadTo(a), PathCommand::SmoothQuadTo(b)) => {
                    assert!(close_point(*a, *b), "{label}");
                }
                (
                    PathCommand::CurveTo { c1, c2, end },
                    PathCommand::CurveTo {
                        c1: other_c1,
                        c2: other_c2,
                        end: other_end,
                    },
                ) => {
                    assert!(
                        close_point(*c1, *other_c1)
                            && close_point(*c2, *other_c2)
                            && close_point(*end, *other_end),
                        "{label}"
                    );
                }
                (
                    PathCommand::SmoothCurveTo { c2, end },
                    PathCommand::SmoothCurveTo {
                        c2: other_c2,
                        end: other_end,
                    },
                ) => {
                    assert!(
                        close_point(*c2, *other_c2) && close_point(*end, *other_end),
                        "{label}"
                    );
                }
                (
                    PathCommand::QuadTo { control, end },
                    PathCommand::QuadTo {
                        control: other_control,
                        end: other_end,
                    },
                ) => {
                    assert!(
                        close_point(*control, *other_control) && close_point(*end, *other_end),
                        "{label}"
                    );
                }
                (
                    PathCommand::ArcTo {
                        rx,
                        ry,
                        x_axis_rotation,
                        large_arc,
                        sweep,
                        end,
                    },
                    PathCommand::ArcTo {
                        rx: other_rx,
                        ry: other_ry,
                        x_axis_rotation: other_rotation,
                        large_arc: other_large,
                        sweep: other_sweep,
                        end: other_end,
                    },
                ) => {
                    // The same ellipse has several parameterizations, so both
                    // arcs are canonicalized before their radii are compared.
                    let left = Transform::identity().map_arc(*rx, *ry, *x_axis_rotation);
                    let right =
                        Transform::identity().map_arc(*other_rx, *other_ry, *other_rotation);
                    assert!(
                        close(left.rx, right.rx)
                            && close(left.ry, right.ry)
                            && close(left.rotation, right.rotation)
                            && large_arc == other_large
                            && sweep == other_sweep
                            && close_point(*end, *other_end),
                        "{label}"
                    );
                }
                (PathCommand::Close, PathCommand::Close) => {}
                (a, b) => panic!("{label}: {a:?} does not match {b:?}"),
            }
        }
    }
}

// ---------------------------------------------------------------------------

#[test]
fn a_round_trip_preserves_the_drawing_exactly() {
    for name in common::CONVERTIBLE {
        let (drawing, _) = common::convert(name);
        let document = vectory_vim::to_svg(&drawing);
        let text = document.to_string();
        let reparsed = SvgDocument::parse(&text)
            .unwrap_or_else(|error| panic!("`{name}`: the emitted SVG should parse: {error}"));
        let (second, _) =
            vectory_vim::from_svg(&reparsed).unwrap_or_else(|error| panic!("`{name}`: {error}"));
        assert_eq!(
            second, drawing,
            "`{name}`: the drawing changed across a round trip"
        );
        // And a third generation is stable too.
        let (third, _) = vectory_vim::from_svg(&vectory_vim::to_svg(&second))
            .unwrap_or_else(|error| panic!("`{name}`: {error}"));
        assert_eq!(third, drawing, "`{name}`: the third generation differs");
    }
}

#[test]
fn geometry_is_preserved_within_tolerance() {
    for name in common::CONVERTIBLE {
        let document = SvgDocument::parse(common::fixture(name)).expect("fixture parses");
        let reference = reference_paths(&document);
        let (drawing, _) = vectory_vim::from_svg(&document).expect("fixture converts");
        let actual = drawing_paths(&drawing.shapes);
        assert_paths_equal(name, &reference, &actual);
        // The emitted document resolves to the same paths.
        let emitted = vectory_vim::to_svg(&drawing);
        assert_paths_equal(name, &reference, &reference_paths(&emitted));
    }
}

#[test]
fn a_rotated_rectangle_keeps_its_corners() {
    // The corners of a rotated rectangle are exact under any transform, which
    // checks the transform algebra rather than the transformer's own reading.
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
  <rect x="10" y="20" width="30" height="40" transform="rotate(30 10 20)"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let [shape] = drawing.shapes.as_slice() else {
        panic!("expected one shape, found {}", drawing.shapes.len());
    };
    let Geometry::Path(commands) = &shape.geometry else {
        panic!("a rotated rectangle is not a rectangle any more");
    };
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    let corners = [(10.0, 20.0), (40.0, 20.0), (40.0, 60.0), (10.0, 60.0)].map(|(x, y)| {
        let (dx, dy) = (x - 10.0, y - 20.0);
        Point::new(10.0 + dx * cos - dy * sin, 20.0 + dx * sin + dy * cos)
    });
    let found: Vec<Point> = commands
        .iter()
        .filter_map(|command| command.end_point())
        .collect();
    assert_eq!(found.len(), 4, "{commands:?}");
    for (expected, point) in corners.iter().zip(&found) {
        assert!(close_point(*expected, *point), "{expected:?} vs {point:?}");
    }
}

#[test]
fn a_uniform_scale_keeps_a_circle_a_circle() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
  <g transform="translate(5,5) scale(2)"><circle cx="10" cy="10" r="3"/></g>
  <g transform="scale(2,3)"><circle cx="10" cy="10" r="3"/></g>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let Geometry::Group(first) = &drawing.shapes[0].geometry else {
        panic!("expected a group");
    };
    assert_eq!(
        first[0].geometry,
        Geometry::Circle {
            cx: 25.0,
            cy: 25.0,
            r: 6.0
        }
    );
    // A non-uniform scale turns the circle into an ellipse, still exactly.
    let Geometry::Group(second) = &drawing.shapes[1].geometry else {
        panic!("expected a group");
    };
    assert_eq!(
        second[0].geometry,
        Geometry::Ellipse {
            cx: 20.0,
            cy: 30.0,
            rx: 6.0,
            ry: 9.0
        }
    );
}

#[test]
fn a_mirror_keeps_a_rectangle_a_rectangle() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
  <rect x="10" y="10" width="20" height="30" transform="scale(-1,1)"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(
        drawing.shapes[0].geometry,
        Geometry::Rect {
            x: -30.0,
            y: 10.0,
            width: 20.0,
            height: 30.0,
            rx: 0.0,
            ry: 0.0
        }
    );
}

#[test]
fn an_arc_under_a_general_transform_stays_an_arc() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100" viewBox="0 0 100 100">
  <path d="M0 0 A20 10 30 1 0 60 20" transform="rotate(20) scale(2,3)"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let Geometry::Path(commands) = &drawing.shapes[0].geometry else {
        panic!("expected a path");
    };
    let PathCommand::ArcTo {
        rx,
        ry,
        x_axis_rotation,
        large_arc,
        sweep,
        end,
    } = commands[1]
    else {
        panic!("expected an arc, found {:?}", commands[1]);
    };
    assert!(large_arc);
    // The source arc reads `1 0`, and the transform does not reverse
    // orientation, so both flags are unchanged.
    assert!(!sweep);
    // The product of the radii scales by the determinant, and the end point is
    // the transformed end point: scaled by (2,3), then rotated by 20 degrees.
    assert!((rx * ry - 20.0 * 10.0 * 6.0).abs() < 1e-9, "{rx} * {ry}");
    let (sin, cos) = 20_f64.to_radians().sin_cos();
    let expected = Point::new(120.0 * cos - 60.0 * sin, 120.0 * sin + 60.0 * cos);
    assert!(close_point(end, expected), "{end:?} vs {expected:?}");
    assert!(x_axis_rotation.is_finite());
}

// ---------------------------------------------------------------------------
// The loss ledger

#[test]
fn a_document_with_nothing_to_lose_reports_no_losses() {
    for name in [
        "primitives",
        "path-commands",
        "nested-transforms",
        "viewbox-percent",
        "empty-path",
    ] {
        let (_, losses) = common::convert(name);
        assert!(losses.is_empty(), "`{name}`: {losses:?}");
    }
}

#[test]
fn the_gradient_fixture_reports_its_losses() {
    let (_, losses) = common::convert("gradients-defs-use");
    let summary: Vec<(LossKind, String)> = losses
        .iter()
        .map(|loss| (loss.kind, loss.subject.clone()))
        .collect();
    assert_eq!(
        summary,
        vec![
            (LossKind::UnsupportedElement, "linearGradient".to_string()),
            (
                LossKind::UnsupportedPaintDefinition,
                "rect@fill".to_string()
            ),
            (LossKind::UnsupportedAttribute, "path@id".to_string()),
            (LossKind::UnsupportedAttribute, "symbol@id".to_string()),
            (LossKind::UnsupportedAttribute, "symbol@viewBox".to_string()),
            (LossKind::UnresolvedReference, "use#missing".to_string()),
        ]
    );
    let ledger = vectory_vim::Ledger::from(losses);
    assert!(ledger.has(LossKind::UnsupportedPaintDefinition, "rect@fill"));
    assert!(ledger.has_kind(LossKind::UnresolvedReference));
    assert!(!ledger.has_kind(LossKind::UnrenderableElement));
    assert_eq!(ledger.of_kind(LossKind::UnsupportedAttribute).len(), 3);
    assert_eq!(ledger.len(), 6);
}

#[test]
fn the_unsupported_fixture_reports_its_losses() {
    let (drawing, losses) = common::convert("unsupported");
    let subjects: Vec<String> = losses
        .iter()
        .map(|loss| format!("{}:{} {}", loss.kind, loss.subject, loss.detail))
        .collect();
    assert_eq!(
        subjects,
        vec![
            "unsupported element:style CSS is not modeled, so its declarations are not applied",
            "unsupported element:text `text` is not part of the drawing model",
            "unsupported element:foreignObject `foreignObject` is not part of the drawing model",
            "unsupported element:animate content inside a shape element is not carried",
            "unsupported element:title content inside a shape element is not carried",
            "unsupported attribute:circle@style the drawing model does not carry this attribute",
            "unsupported attribute:circle@stroke-dasharray the drawing model does not carry this attribute",
            "unsupported attribute:g@class the drawing model does not carry this attribute",
            "unsupported attribute:g@id the drawing model does not carry this attribute",
        ]
    );
    // The two shapes the fixture can carry are carried.
    assert_eq!(drawing.shapes.len(), 2);
    assert!(matches!(drawing.shapes[1].geometry, Geometry::Group(_)));
}

#[test]
fn the_presentation_fixture_reports_its_unreadable_paint() {
    let (drawing, losses) = common::convert("presentation");
    assert_eq!(losses.len(), 1);
    assert_eq!(losses[0].kind, LossKind::UnsupportedStyleValue);
    assert_eq!(losses[0].subject, "rect@fill");
    assert!(losses[0].detail.contains("not-a-color"));
    // An unreadable paint leaves the inherited value in place. The rect is a
    // sibling of the group, so what it inherits is the initial black.
    let Shape {
        style: unreadable, ..
    } = &drawing.shapes[1];
    assert_eq!(
        unreadable.fill,
        Some(vectory_vim::Paint::Color(vectory_vim::Color::BLACK))
    );
    // The group's own paint resolved from its keyword.
    let Shape { style: group, .. } = &drawing.shapes[0];
    assert_eq!(
        group.fill,
        Some(vectory_vim::Paint::Color(vectory_vim::Color::rgb(
            0x66, 0x33, 0x99
        )))
    );
}

#[test]
fn a_hidden_element_is_dropped_with_a_loss() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <rect width="5" height="5" display="none"/>
  <rect width="5" height="5"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(drawing.shapes.len(), 1);
    assert_eq!(losses.len(), 1);
    assert_eq!(losses[0].kind, LossKind::UnrenderableElement);
    assert_eq!(losses[0].subject, "rect");
}

#[test]
fn an_unrenderable_shape_is_dropped_with_a_loss() {
    for (body, subject) in [
        ("<rect height=\"5\"/>", "rect"),
        ("<rect width=\"-5\" height=\"5\"/>", "rect"),
        ("<circle cx=\"1\" cy=\"1\"/>", "circle"),
        ("<ellipse cx=\"1\" cy=\"1\" rx=\"-1\" ry=\"1\"/>", "ellipse"),
        ("<polygon/>", "polygon"),
        ("<polyline points=\"\"/>", "polyline"),
        ("<path/>", "path"),
    ] {
        let text = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\" viewBox=\"0 0 10 10\">{body}</svg>"
        );
        let document = SvgDocument::parse(&text).expect("document parses");
        let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
        assert!(drawing.shapes.is_empty(), "{body}");
        assert_eq!(losses.len(), 1, "{body}: {losses:?}");
        assert_eq!(losses[0].kind, LossKind::UnrenderableElement, "{body}");
        assert_eq!(losses[0].subject, subject, "{body}");
    }
}

#[test]
fn an_empty_path_is_carried_and_not_a_loss() {
    let (drawing, losses) = common::convert("empty-path");
    assert!(losses.is_empty());
    assert_eq!(drawing.shapes.len(), 2);
    assert_eq!(drawing.shapes[0].geometry, Geometry::Path(vec![]));
}

// ---------------------------------------------------------------------------
// Style resolution

fn red() -> vectory_vim::Color {
    vectory_vim::Color::rgb(255, 0, 0)
}

fn green() -> vectory_vim::Color {
    vectory_vim::Color::rgb(0, 128, 0)
}

fn blue() -> vectory_vim::Color {
    vectory_vim::Color::rgb(0, 0, 255)
}

#[test]
fn style_inherits_through_groups() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <g fill="red" stroke="blue" stroke-width="2">
    <rect width="1" height="1"/>
    <g fill="green">
      <circle cx="1" cy="1" r="1" stroke="inherit"/>
    </g>
  </g>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let Geometry::Group(outer) = &drawing.shapes[0].geometry else {
        panic!("expected a group");
    };
    let rect = &outer[0];
    assert_eq!(rect.style.fill, Some(vectory_vim::Paint::Color(red())));
    assert_eq!(rect.style.stroke, Some(vectory_vim::Paint::Color(blue())));
    assert_eq!(rect.style.stroke_width, 2.0);
    let Geometry::Group(inner) = &outer[1].geometry else {
        panic!("expected a group");
    };
    let circle = &inner[0];
    assert_eq!(circle.style.fill, Some(vectory_vim::Paint::Color(green())));
    // `inherit` takes the value from the parent, which here said blue.
    assert_eq!(circle.style.stroke, Some(vectory_vim::Paint::Color(blue())));
    assert_eq!(circle.style.stroke_width, 2.0);
}

#[test]
fn a_default_style_paints_like_an_unstyled_element() {
    let style = vectory_vim::Style::default();
    assert_eq!(
        style.fill,
        Some(vectory_vim::Paint::Color(vectory_vim::Color::BLACK))
    );
    assert_eq!(style.stroke, None);
    assert_eq!(style.stroke_width, 1.0);
    assert_eq!(style.opacity, 1.0);
    assert_eq!(style.fill_opacity, 1.0);
    assert_eq!(style.stroke_opacity, 1.0);
    assert_eq!(style.stroke_linecap, vectory_vim::Linecap::Butt);
    assert_eq!(style.stroke_linejoin, vectory_vim::Linejoin::Miter);
    assert_eq!(style.fill_rule, vectory_vim::FillRule::NonZero);
    assert!(style.differences(&vectory_vim::Style::default()).is_empty());
    assert!(vectory_vim::Paint::None.is_none());
    assert!(!vectory_vim::Paint::CurrentColor.is_none());
}

#[test]
fn the_emitted_document_writes_only_the_differences() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <g fill="red"><rect width="1" height="1" fill="red"/></g>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let text = vectory_vim::to_svg(&drawing).to_string();
    // A parsed color is written back as hex, whichever form it came from.
    assert!(text.contains("<g fill=\"#ff0000\">"), "{text}");
    assert!(
        text.contains("<rect x=\"0\" y=\"0\" width=\"1\" height=\"1\"/>"),
        "{text}"
    );
    // A child that differs from its parent does carry the attribute.
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <g fill="red"><rect width="1" height="1" fill="blue"/></g>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let text = vectory_vim::to_svg(&drawing).to_string();
    assert!(
        text.contains("<rect x=\"0\" y=\"0\" width=\"1\" height=\"1\" fill=\"#0000ff\"/>"),
        "{text}"
    );
}

#[test]
fn percentages_resolve_against_the_viewport() {
    let (drawing, _) = common::convert("viewbox-percent");
    assert_eq!(drawing.width, 100.0);
    assert_eq!(drawing.height, 50.0);
    assert_eq!(
        drawing.view_box,
        Some(ViewBox {
            min_x: 0.0,
            min_y: 0.0,
            width: 200.0,
            height: 100.0
        })
    );
    assert_eq!(
        drawing.shapes[0].geometry,
        Geometry::Rect {
            x: 10.0,
            y: 5.0,
            width: 50.0,
            height: 12.5,
            rx: 0.0,
            ry: 0.0
        }
    );
    // A radius resolves against the normalized diagonal of the viewport.
    let Geometry::Circle { cx, cy, r } = drawing.shapes[1].geometry else {
        panic!("expected a circle");
    };
    assert_eq!(cx, 50.0);
    assert_eq!(cy, 25.0);
    assert!((r - 7.905_694_150_420_949_f64).abs() < 1e-12, "{r}");
}

#[test]
fn absolute_units_resolve_to_user_units() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <rect x="1in" y="2.54cm" width="72pt" height="6pc" rx="25.4mm" ry="96px"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(
        drawing.shapes[0].geometry,
        Geometry::Rect {
            x: 96.0,
            y: 96.0,
            width: 96.0,
            height: 96.0,
            rx: 96.0,
            ry: 96.0
        }
    );
}

#[test]
fn an_em_unit_falls_back_to_the_default_with_a_loss() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <rect x="2em" width="1em" height="4" stroke-width="3em"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(losses.len(), 3, "{losses:?}");
    for (kind, subject) in [
        (LossKind::UnresolvableUnit, "rect@x"),
        (LossKind::UnresolvableUnit, "rect@stroke-width"),
        // `width` fell back to nothing, which leaves the shape unrenderable.
        (LossKind::UnrenderableElement, "rect"),
    ] {
        assert!(
            losses
                .iter()
                .any(|loss| loss.kind == kind && loss.subject == subject),
            "{losses:?} should hold {kind:?} for {subject}"
        );
    }
    assert!(drawing.shapes.is_empty());
}

#[test]
fn opacities_are_parsed_and_clamped() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <rect width="1" height="1" opacity="50%" fill-opacity="2" stroke-opacity="-1"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    let style = &drawing.shapes[0].style;
    assert_eq!(style.opacity, 0.5);
    assert_eq!(style.fill_opacity, 1.0);
    assert_eq!(style.stroke_opacity, 0.0);
}

#[test]
fn a_paint_reference_is_carried_and_reported() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <defs><linearGradient id="g"><stop offset="0" stop-color="red"/></linearGradient></defs>
  <rect width="1" height="1" fill="url(#g) blue" stroke="url( #g )"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    let style = &drawing.shapes[0].style;
    assert_eq!(style.fill, Some(vectory_vim::Paint::Uri("#g".to_string())));
    assert_eq!(
        style.stroke,
        Some(vectory_vim::Paint::Uri("#g".to_string()))
    );
    let paint_losses: Vec<&Loss> = losses
        .iter()
        .filter(|loss| loss.kind == LossKind::UnsupportedPaintDefinition)
        .collect();
    assert_eq!(paint_losses.len(), 2, "{losses:?}");
    // The emitted document writes the reference back, so it survives.
    let text = vectory_vim::to_svg(&drawing).to_string();
    assert!(text.contains("fill=\"url(#g)\""), "{text}");
}

// ---------------------------------------------------------------------------
// References and metadata

#[test]
fn use_references_are_inlined_with_their_offset() {
    let document = SvgDocument::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="40" height="40" viewBox="0 0 40 40">
  <defs>
    <rect id="unit" x="0" y="0" width="5" height="5"/>
    <g id="pair"><rect x="0" y="0" width="2" height="2"/><rect x="4" y="0" width="2" height="2"/></g>
  </defs>
  <use xlink:href="#unit" x="10" y="10"/>
  <use href="#pair" x="20" y="20"/>
</svg>"##,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert!(
        losses.iter().all(|loss| matches!(
            loss.kind,
            LossKind::UnsupportedAttribute | LossKind::UnsupportedElement
        )),
        "{losses:?}"
    );
    assert_eq!(drawing.shapes.len(), 2);
    assert_eq!(
        drawing.shapes[0].geometry,
        Geometry::Rect {
            x: 10.0,
            y: 10.0,
            width: 5.0,
            height: 5.0,
            rx: 0.0,
            ry: 0.0
        }
    );
    let Geometry::Group(pair) = &drawing.shapes[1].geometry else {
        panic!("expected a group");
    };
    assert_eq!(pair.len(), 2);
    assert_eq!(
        pair[1].geometry,
        Geometry::Rect {
            x: 24.0,
            y: 20.0,
            width: 2.0,
            height: 2.0,
            rx: 0.0,
            ry: 0.0
        }
    );
}

#[test]
fn a_use_without_an_offset_draws_where_the_target_sits() {
    let document = SvgDocument::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="40" height="40" viewBox="0 0 40 40">
  <defs><rect id="unit" x="3" y="4" width="5" height="5"/></defs>
  <use xlink:href="#unit"/>
</svg>"##,
    )
    .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(
        drawing.shapes[0].geometry,
        Geometry::Rect {
            x: 3.0,
            y: 4.0,
            width: 5.0,
            height: 5.0,
            rx: 0.0,
            ry: 0.0
        }
    );
}

#[test]
fn a_circular_reference_is_reported() {
    let document = SvgDocument::parse(
        r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10" viewBox="0 0 10 10">
  <use xlink:href="#a" id="start"/>
  <g id="a"><use xlink:href="#b"/></g>
  <g id="b"><use xlink:href="#a"/></g>
</svg>"##,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    let unresolved: Vec<&Loss> = losses
        .iter()
        .filter(|loss| loss.kind == LossKind::UnresolvedReference)
        .collect();
    assert!(!unresolved.is_empty(), "{losses:?}");
    assert!(unresolved[0].detail.contains("circular"), "{unresolved:?}");
    // The reference chain terminates rather than looping.
    assert!(drawing.shapes.len() < 8, "{}", drawing.shapes.len());
}

/// Counts every shape in a drawing, groups included.
fn count_shapes(shapes: &[Shape]) -> usize {
    shapes
        .iter()
        .map(|shape| match &shape.geometry {
            Geometry::Group(children) => 1 + count_shapes(children),
            _ => 1,
        })
        .sum()
}

#[test]
fn a_nested_chain_of_references_is_bounded() {
    let mut text = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"10\" height=\"10\" viewBox=\"0 0 10 10\">",
    );
    for index in 0..40 {
        text.push_str(&format!(
            "<g id=\"g{index}\"><use xlink:href=\"#g{}\"/></g>",
            index + 1
        ));
    }
    text.push_str("<rect id=\"g40\" width=\"1\" height=\"1\"/></svg>");
    let document = SvgDocument::parse(&text).expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert!(
        losses.iter().any(|loss| loss.detail.contains("too deeply")),
        "{losses:?}"
    );
    // Forty top-level groups each expand to a bounded chain, so the total is
    // bounded by the depth limit rather than by the length of the chain.
    let total = count_shapes(&drawing.shapes);
    assert!(total > 40, "{total}");
    assert!(total < 1000, "{total}");
}

#[test]
fn metadata_carries_the_title_and_description() {
    let (drawing, _) = common::convert("gradients-defs-use");
    assert_eq!(
        drawing.metadata,
        vec![
            (
                "title".to_string(),
                "Gradients, definitions, and references".to_string()
            ),
            (
                "desc".to_string(),
                "Covers paint servers, defs, symbol, and use.".to_string()
            ),
        ]
    );
    assert_eq!(
        drawing.metadata("title"),
        Some("Gradients, definitions, and references")
    );
    assert_eq!(drawing.metadata("absent"), None);
    let text = vectory_vim::to_svg(&drawing).to_string();
    assert!(
        text.contains("<title>Gradients, definitions, and references</title>"),
        "{text}"
    );
    assert!(
        text.contains("<desc>Covers paint servers, defs, symbol, and use.</desc>"),
        "{text}"
    );
}

#[test]
fn a_nested_title_is_a_loss() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <g><title>a group title</title><rect width="1" height="1"/></g>
</svg>"#,
    )
    .expect("document parses");
    let (_, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(losses.len(), 1, "{losses:?}");
    assert_eq!(losses[0].kind, LossKind::UnsupportedElement);
    assert_eq!(losses[0].subject, "title");
}

// ---------------------------------------------------------------------------
// Errors and the vim to svg direction

#[test]
fn a_document_without_a_viewport_is_an_error() {
    let document = SvgDocument::parse(common::fixture("minimal")).expect("fixture parses");
    match vectory_vim::from_svg(&document) {
        Err(VimError::MissingViewport) => {}
        other => panic!("expected a missing viewport error, got {other:?}"),
    }
}

#[test]
fn a_percentage_without_a_view_box_is_an_error() {
    let document = SvgDocument::parse(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"50%\" height=\"50%\"/>",
    )
    .expect("document parses");
    match vectory_vim::from_svg(&document) {
        Err(VimError::UnresolvablePercentage { attribute }) => assert_eq!(attribute, "width"),
        other => panic!("expected an unresolvable percentage, got {other:?}"),
    }
}

#[test]
fn a_view_box_alone_sizes_the_drawing() {
    let document =
        SvgDocument::parse("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"10 20 30 40\"/>")
            .expect("document parses");
    let (drawing, _) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(drawing.width, 30.0);
    assert_eq!(drawing.height, 40.0);
    assert_eq!(
        drawing.view_box,
        Some(ViewBox {
            min_x: 10.0,
            min_y: 20.0,
            width: 30.0,
            height: 40.0
        })
    );
}

#[test]
fn a_document_whose_root_is_not_svg_is_an_error() {
    let document = SvgDocument::new(SvgNode::new(SvgElementName::G));
    match vectory_vim::from_svg(&document) {
        Err(VimError::UnexpectedRoot { found }) => assert_eq!(found, "g"),
        other => panic!("expected an unexpected root error, got {other:?}"),
    }
}

#[test]
fn malformed_documents_report_the_parse_error() {
    for name in ["malformed-path", "malformed-transform", "malformed-xml"] {
        match vectory_vim::from_svg_str(common::fixture(name)) {
            Err(VimError::Svg(_)) => {}
            other => panic!("`{name}`: expected a parse error, got {other:?}"),
        }
    }
}

#[test]
fn a_drawing_built_by_hand_serializes() {
    let mut drawing = Drawing::new(40.0, 30.0);
    drawing
        .metadata
        .push(("title".to_string(), "Hand built".to_string()));
    drawing
        .metadata
        .push(("source".to_string(), "a test".to_string()));
    drawing.shapes.push(Shape::new(
        Geometry::Path(vec![
            PathCommand::MoveTo(Point::new(1.0, 2.0)),
            PathCommand::LineTo(Point::new(3.0, 4.0)),
            PathCommand::Close,
        ]),
        vectory_vim::Style::default(),
    ));
    let mut placed = Shape::new(
        Geometry::Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 5.0,
            rx: 1.0,
            ry: 2.0,
        },
        vectory_vim::Style::default(),
    );
    placed.transform = Transform::translate(2.0, 3.0);
    drawing.shapes.push(placed);
    let text = vectory_vim::to_svg_string(&drawing);
    assert_eq!(
        text,
        "\
<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"30\">
  <title>Hand built</title>
  <path d=\"M 1 2 L 3 4 Z\"/>
  <rect x=\"2\" y=\"3\" width=\"10\" height=\"5\" rx=\"1\" ry=\"2\"/>
</svg>
"
    );
    // Metadata keys with no SVG element are not emitted.
    let (round, _) = vectory_vim::from_svg_str(&text).expect("output converts");
    assert_eq!(round.shapes.len(), 2);
    assert_eq!(round.metadata.len(), 1);
    assert_eq!(round.metadata[0].0, "title");
}

#[test]
fn every_geometry_kind_serializes_to_its_own_element() {
    let mut drawing = Drawing::new(100.0, 100.0);
    for geometry in [
        Geometry::Path(vec![PathCommand::MoveTo(Point::new(0.0, 0.0))]),
        Geometry::Rect {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            rx: 0.0,
            ry: 0.0,
        },
        Geometry::Circle {
            cx: 0.0,
            cy: 0.0,
            r: 1.0,
        },
        Geometry::Ellipse {
            cx: 0.0,
            cy: 0.0,
            rx: 1.0,
            ry: 2.0,
        },
        Geometry::Line {
            x1: 0.0,
            y1: 0.0,
            x2: 1.0,
            y2: 1.0,
        },
        Geometry::Polyline(vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)]),
        Geometry::Polygon(vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)]),
        Geometry::Group(vec![]),
    ] {
        drawing
            .shapes
            .push(Shape::new(geometry, vectory_vim::Style::default()));
    }
    let text = vectory_vim::to_svg_string(&drawing);
    for fragment in [
        "<path d=\"M 0 0\"/>",
        "<rect x=\"0\" y=\"0\" width=\"1\" height=\"1\"/>",
        "<circle cx=\"0\" cy=\"0\" r=\"1\"/>",
        "<ellipse cx=\"0\" cy=\"0\" rx=\"1\" ry=\"2\"/>",
        "<line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/>",
        "<polyline points=\"0,0 1,1\"/>",
        "<polygon points=\"0,0 1,1\"/>",
        "<g/>",
    ] {
        assert!(text.contains(fragment), "{text} should contain {fragment}");
    }
    let (round, _) = vectory_vim::from_svg_str(&text).expect("output converts");
    assert_eq!(round, drawing);
}

#[test]
fn a_rounded_rectangle_becomes_a_path_with_arc_corners() {
    let geometry = Geometry::Rect {
        x: 0.0,
        y: 0.0,
        width: 20.0,
        height: 10.0,
        rx: 2.0,
        ry: 3.0,
    };
    let path = geometry.to_path();
    assert_eq!(path.len(), 10);
    let arcs = path
        .iter()
        .filter(|command| matches!(command, PathCommand::ArcTo { .. }))
        .count();
    assert_eq!(arcs, 4, "{path:?}");
    assert_eq!(path[0], PathCommand::MoveTo(Point::new(2.0, 0.0)));
    // Oversized radii are clamped to half the size.
    let clamped = Geometry::Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
        rx: 30.0,
        ry: 30.0,
    }
    .to_path();
    let PathCommand::ArcTo { rx, ry, .. } = clamped[2] else {
        panic!("expected an arc, found {:?}", clamped[2]);
    };
    assert_eq!(rx, 5.0);
    assert_eq!(ry, 5.0);
    // A zero radius gives square corners.
    let square = Geometry::Rect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
        rx: 0.0,
        ry: 5.0,
    }
    .to_path();
    assert_eq!(square.len(), 5);
}

#[test]
fn a_circle_becomes_two_arcs() {
    let path = Geometry::Circle {
        cx: 5.0,
        cy: 5.0,
        r: 2.0,
    }
    .to_path();
    assert_eq!(
        path,
        vec![
            PathCommand::MoveTo(Point::new(7.0, 5.0)),
            PathCommand::ArcTo {
                rx: 2.0,
                ry: 2.0,
                x_axis_rotation: 0.0,
                large_arc: true,
                sweep: true,
                end: Point::new(3.0, 5.0)
            },
            PathCommand::ArcTo {
                rx: 2.0,
                ry: 2.0,
                x_axis_rotation: 0.0,
                large_arc: true,
                sweep: true,
                end: Point::new(7.0, 5.0)
            },
            PathCommand::Close,
        ]
    );
}

#[test]
fn a_group_path_is_the_concatenation_of_its_children() {
    let mut group = Geometry::Group(vec![
        Shape::new(
            Geometry::Line {
                x1: 0.0,
                y1: 0.0,
                x2: 1.0,
                y2: 1.0,
            },
            vectory_vim::Style::default(),
        ),
        Shape::new(
            Geometry::Polyline(vec![Point::new(2.0, 2.0)]),
            vectory_vim::Style::default(),
        ),
    ]);
    let Geometry::Group(children) = &mut group else {
        panic!("expected a group");
    };
    children[1].transform = Transform::translate(10.0, 0.0);
    assert_eq!(
        group.to_path(),
        vec![
            PathCommand::MoveTo(Point::new(0.0, 0.0)),
            PathCommand::LineTo(Point::new(1.0, 1.0)),
            PathCommand::MoveTo(Point::new(12.0, 2.0)),
        ]
    );
}

#[test]
fn line_caps_and_joins_parse_from_their_keywords() {
    assert_eq!(
        vectory_vim::Linecap::parse("round"),
        Some(vectory_vim::Linecap::Round)
    );
    assert_eq!(vectory_vim::Linecap::parse(" nope "), None);
    assert_eq!(
        vectory_vim::Linejoin::parse("bevel"),
        Some(vectory_vim::Linejoin::Bevel)
    );
    assert_eq!(vectory_vim::Linejoin::parse("arcs"), None);
    assert_eq!(
        vectory_vim::FillRule::parse("evenodd"),
        Some(vectory_vim::FillRule::EvenOdd)
    );
    assert_eq!(vectory_vim::FillRule::parse("inherit"), None);
    for cap in [
        vectory_vim::Linecap::Butt,
        vectory_vim::Linecap::Round,
        vectory_vim::Linecap::Square,
    ] {
        assert_eq!(vectory_vim::Linecap::parse(cap.as_str()), Some(cap));
    }
    for join in [
        vectory_vim::Linejoin::Miter,
        vectory_vim::Linejoin::Round,
        vectory_vim::Linejoin::Bevel,
    ] {
        assert_eq!(vectory_vim::Linejoin::parse(join.as_str()), Some(join));
    }
    for rule in [
        vectory_vim::FillRule::NonZero,
        vectory_vim::FillRule::EvenOdd,
    ] {
        assert_eq!(vectory_vim::FillRule::parse(rule.as_str()), Some(rule));
    }
}

#[test]
fn an_unreadable_line_cap_is_a_loss() {
    let document = SvgDocument::parse(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10">
  <line x1="0" y1="0" x2="1" y2="1" stroke-linecap="bobbly" stroke-width="blue" fill-rule="nope"/>
</svg>"#,
    )
    .expect("document parses");
    let (drawing, losses) = vectory_vim::from_svg(&document).expect("document converts");
    assert_eq!(losses.len(), 3, "{losses:?}");
    assert!(losses
        .iter()
        .all(|loss| loss.kind == LossKind::UnsupportedStyleValue));
    assert_eq!(losses[0].subject, "line@stroke-linecap");
    assert_eq!(losses[1].subject, "line@stroke-width");
    assert_eq!(losses[2].subject, "line@fill-rule");
    // The unreadable values leave the defaults in place.
    let style = &drawing.shapes[0].style;
    assert_eq!(style.stroke_linecap, vectory_vim::Linecap::Butt);
    assert_eq!(style.stroke_width, 1.0);
    assert_eq!(style.fill_rule, vectory_vim::FillRule::NonZero);
}

#[test]
fn the_capability_tables_cover_the_shapes() {
    use vectory_vim::capability::{
        attribute_support, element_support, known_elements, Support, GEOMETRY_KINDS,
        STYLE_PROPERTIES,
    };
    assert_eq!(GEOMETRY_KINDS.len(), 8);
    assert_eq!(STYLE_PROPERTIES.len(), 9);
    for kind in GEOMETRY_KINDS {
        if *kind != "group" {
            assert_eq!(element_support(kind), Support::Full, "`{kind}`");
        }
    }
    assert_eq!(element_support("text"), Support::None);
    assert_eq!(element_support("foreignObject"), Support::None);
    assert_eq!(element_support("linearGradient"), Support::None);
    assert_eq!(element_support("somethingInvented"), Support::None);
    assert_eq!(element_support("use"), Support::Partial);
    assert!(known_elements().contains("radialGradient"));
    assert_eq!(attribute_support("path", "d"), Support::Full);
    assert_eq!(attribute_support("rect", "d"), Support::None);
    assert_eq!(attribute_support("rect", "fill"), Support::Full);
    assert_eq!(attribute_support("rect", "id"), Support::None);
    assert_eq!(attribute_support("text", "fill"), Support::None);
    assert!(Support::None.is_none());
    assert!(!Support::Full.is_none());
}

#[test]
fn a_ledger_reports_on_its_entries() {
    let mut ledger = vectory_vim::Ledger::new();
    assert!(ledger.is_empty());
    assert_eq!(ledger.len(), 0);
    ledger.push(LossKind::UnsupportedElement, "text", "not carried");
    ledger.push(LossKind::UnsupportedElement, "animate", "not carried");
    ledger.push(LossKind::UnresolvedReference, "use#missing", "no such id");
    assert_eq!(ledger.len(), 3);
    assert_eq!(ledger.of_kind(LossKind::UnsupportedElement).len(), 2);
    assert_eq!(ledger.losses()[2].subject, "use#missing");
    assert!(ledger.has(LossKind::UnresolvedReference, "use#missing"));
    assert!(!ledger.has(LossKind::UnresolvedReference, "use#other"));
    assert_eq!(
        ledger.losses()[0].to_string(),
        "unsupported element `text`: not carried"
    );
    let mut merged = vectory_vim::Ledger::new();
    merged.push(LossKind::UnrenderableElement, "rect", "no size");
    ledger.extend(merged);
    assert_eq!(ledger.len(), 4);
    let entries: Vec<Loss> = ledger.into_losses();
    assert_eq!(entries.len(), 4);
    let ledger = vectory_vim::Ledger::from(entries);
    assert_eq!(ledger.len(), 4);
    let back: Vec<Loss> = ledger.into();
    assert_eq!(back.len(), 4);
}
