//! Tests of the transform list grammar and the affine algebra.

mod common;

use std::f64::consts::FRAC_PI_8;

use vectory_svg::transform::{compose, format_transform_ops, parse_transform_list};
use vectory_svg::{Point, Rect, Transform, TransformErrorKind, TransformOp};

fn point(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Close enough for trigonometry: the transform algebra is exact only up to
/// rounding, so every comparison of a rotated coordinate goes through this.
fn close(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-12_f64.max(right.abs() * 1e-12)
}

fn close_point(left: Point, right: Point) -> bool {
    close(left.x, right.x) && close(left.y, right.y)
}

#[test]
fn every_transform_function_parses() {
    let ops = parse_transform_list(
        "matrix(1,2,3,4,5,6) translate(10) translate(10,20) scale(2) scale(2,3) rotate(45) \
         rotate(45,10,20) skewX(30) skewY(-30)",
    )
    .expect("valid transform list");
    assert_eq!(
        ops,
        vec![
            TransformOp::Matrix {
                a: 1.0,
                b: 2.0,
                c: 3.0,
                d: 4.0,
                e: 5.0,
                f: 6.0
            },
            TransformOp::Translate { tx: 10.0, ty: 0.0 },
            TransformOp::Translate { tx: 10.0, ty: 20.0 },
            TransformOp::Scale { sx: 2.0, sy: 2.0 },
            TransformOp::Scale { sx: 2.0, sy: 3.0 },
            TransformOp::Rotate {
                angle: 45.0,
                cx: None,
                cy: None,
            },
            TransformOp::Rotate {
                angle: 45.0,
                cx: Some(10.0),
                cy: Some(20.0),
            },
            TransformOp::SkewX { angle: 30.0 },
            TransformOp::SkewY { angle: -30.0 },
        ]
    );
}

#[test]
fn separators_are_flexible() {
    let spaced = parse_transform_list("  translate ( 10 , 20 )  ,  scale ( 2 )  ")
        .expect("valid transform list");
    let juxtaposed =
        parse_transform_list("translate(10,20)scale(2)").expect("valid transform list");
    assert_eq!(spaced, juxtaposed);
}

#[test]
fn an_empty_list_is_valid() {
    assert_eq!(parse_transform_list("").expect("empty list"), vec![]);
    assert_eq!(
        parse_transform_list(" \t\n ").expect("whitespace only"),
        vec![]
    );
}

#[test]
fn angle_units_are_accepted_and_normalized_to_degrees() {
    let ops = parse_transform_list("rotate(1.5707963267948966rad) skewX(100grad) skewY(45deg)")
        .expect("valid transform list");
    match &ops[0] {
        TransformOp::Rotate { angle, .. } => assert!(close(*angle, 90.0)),
        other => panic!("expected a rotate, found {other:?}"),
    }
    assert_eq!(ops[1], TransformOp::SkewX { angle: 90.0 });
    assert_eq!(ops[2], TransformOp::SkewY { angle: 45.0 });
}

#[test]
fn rejected_lists_report_the_expected_error() {
    let cases = vec![
        (
            "rotate(10,20)",
            TransformErrorKind::InvalidArgumentCount {
                function: "rotate".to_string(),
                count: 2,
            },
            0,
        ),
        (
            "translate(1,2,3)",
            TransformErrorKind::InvalidArgumentCount {
                function: "translate".to_string(),
                count: 3,
            },
            14,
        ),
        (
            "scale(1,2,3,4)",
            TransformErrorKind::InvalidArgumentCount {
                function: "scale".to_string(),
                count: 3,
            },
            10,
        ),
        (
            "matrix(1,2,3)",
            TransformErrorKind::InvalidArgumentCount {
                function: "matrix".to_string(),
                count: 3,
            },
            0,
        ),
        (
            "skewX(1,2)",
            TransformErrorKind::InvalidArgumentCount {
                function: "skewX".to_string(),
                count: 2,
            },
            8,
        ),
        (
            "rotate()",
            TransformErrorKind::InvalidArgumentCount {
                function: "rotate".to_string(),
                count: 0,
            },
            0,
        ),
        (
            "skewZ(10)",
            TransformErrorKind::UnknownFunction("skewZ".to_string()),
            0,
        ),
        ("(10)", TransformErrorKind::UnexpectedCharacter('('), 0),
        ("translate", TransformErrorKind::UnexpectedEndOfInput, 9),
        ("translate(1", TransformErrorKind::UnexpectedEndOfInput, 11),
        ("translate(", TransformErrorKind::UnexpectedEndOfInput, 10),
        ("scale(1e)", TransformErrorKind::UnterminatedNumber, 7),
        ("translate(1e999)", TransformErrorKind::NumberOutOfRange, 10),
        (
            "translate(a)",
            TransformErrorKind::UnexpectedCharacter('a'),
            10,
        ),
        (
            "rotate(1.5turn)",
            TransformErrorKind::UnexpectedCharacter('t'),
            10,
        ),
    ];
    for (input, kind, offset) in cases {
        match parse_transform_list(input) {
            Ok(ops) => panic!("`{input}` should be rejected, but parsed to {ops:?}"),
            Err(error) => {
                assert_eq!(error.kind, kind, "unexpected error kind for `{input}`");
                assert_eq!(error.offset, offset, "unexpected offset for `{input}`");
            }
        }
    }
}

#[test]
fn formatting_then_parsing_is_identity() {
    let input = "  translate ( 10 , 20 )  ,  scale ( 2 ) rotate(45,10,20) skewX(-3.5) ";
    let ops = parse_transform_list(input).expect("valid transform list");
    let formatted = format_transform_ops(&ops);
    assert_eq!(
        formatted,
        "translate(10,20) scale(2) rotate(45,10,20) skewX(-3.5)"
    );
    assert_eq!(
        parse_transform_list(&formatted).expect("formatted list should reparse"),
        ops
    );
}

#[test]
fn a_translation_moves_points() {
    let transform = Transform::translate(10.0, 20.0);
    assert_eq!(transform.apply(point(1.0, 2.0)), point(11.0, 22.0));
    assert_eq!(transform, Transform::new(1.0, 0.0, 0.0, 1.0, 10.0, 20.0));
}

#[test]
fn a_scale_multiplies_points() {
    assert_eq!(
        Transform::scale(2.0, 3.0).apply(point(4.0, 5.0)),
        point(8.0, 15.0)
    );
}

#[test]
fn a_rotation_quarter_turns_points() {
    let rotated = Transform::rotate(90.0).apply(point(10.0, 0.0));
    assert!(close_point(rotated, point(0.0, 10.0)), "{rotated:?}");
}

#[test]
fn a_rotation_about_a_center_keeps_the_center() {
    let transform = Transform::rotate_about(90.0, 10.0, 10.0);
    assert!(close_point(
        transform.apply(point(10.0, 10.0)),
        point(10.0, 10.0)
    ));
    assert!(
        close_point(transform.apply(point(20.0, 10.0)), point(10.0, 20.0)),
        "{:?}",
        transform.apply(point(20.0, 10.0))
    );
}

#[test]
fn a_skew_shears_points() {
    let skew = Transform::skew_x(45.0);
    assert!(close_point(skew.apply(point(10.0, 0.0)), point(10.0, 0.0)));
    assert!(close_point(skew.apply(point(0.0, 10.0)), point(10.0, 10.0)));
    let skew = Transform::skew_y(45.0);
    assert!(close_point(skew.apply(point(10.0, 0.0)), point(10.0, 10.0)));
}

#[test]
fn multiplication_applies_the_right_operand_first() {
    let translate = Transform::translate(1.0, 2.0);
    let scale = Transform::scale(2.0, 2.0);
    let product = translate.multiply(scale);
    assert_eq!(product.apply(point(3.0, 3.0)), point(7.0, 8.0));
    // The other order is a different transform.
    assert_eq!(
        scale.multiply(translate).apply(point(3.0, 3.0)),
        point(8.0, 10.0)
    );
    // Multiplying by the identity changes nothing.
    assert_eq!(product.multiply(Transform::identity()), product);
    assert_eq!(Transform::identity().multiply(product), product);
}

#[test]
fn multiplication_agrees_with_application() {
    let left = Transform::new(1.5, 0.2, -0.4, 2.0, 12.0, -3.0);
    let right = Transform::rotate(FRAC_PI_8.to_degrees()).multiply(Transform::translate(3.0, 4.0));
    let sample = point(-2.0, 7.0);
    let composed = left.multiply(right).apply(sample);
    let applied = left.apply(right.apply(sample));
    assert!(
        close_point(composed, applied),
        "{composed:?} vs {applied:?}"
    );
}

#[test]
fn composing_a_list_applies_it_in_written_order() {
    let ops = parse_transform_list("translate(1,2) scale(2)").expect("valid transform list");
    let composed = compose(&ops);
    assert_eq!(composed.apply(point(3.0, 3.0)), point(7.0, 8.0));
    // An empty list composes to the identity.
    assert_eq!(compose(&[]), Transform::identity());
}

#[test]
fn a_three_argument_rotation_equals_a_rotation_about_a_center() {
    let ops = parse_transform_list("rotate(30,10,20)").expect("valid transform list");
    let from_list = compose(&ops);
    let direct = Transform::rotate_about(30.0, 10.0, 20.0);
    let sample = point(-5.0, 11.0);
    assert!(
        close_point(from_list.apply(sample), direct.apply(sample)),
        "{:?} vs {:?}",
        from_list.apply(sample),
        direct.apply(sample)
    );
}

#[test]
fn an_invertible_transform_inverts() {
    let cases = vec![
        Transform::translate(3.0, -4.0),
        Transform::scale(2.0, 5.0),
        Transform::rotate(37.0),
        Transform::skew_x(12.0),
        Transform::new(1.5, 0.2, -0.4, 2.0, 12.0, -3.0),
    ];
    for transform in cases {
        let inverse = transform.invert().expect("the transform is invertible");
        let sample = point(-2.0, 7.0);
        let round = inverse.apply(transform.apply(sample));
        assert!(
            close_point(round, sample),
            "{transform:?} does not invert: {round:?}"
        );
        assert!(!inverse.is_identity());
    }
    assert_eq!(Transform::identity().invert(), Some(Transform::identity()));
}

#[test]
fn a_singular_transform_has_no_inverse() {
    assert_eq!(Transform::scale(0.0, 1.0).invert(), None);
    assert_eq!(Transform::scale(0.0, 0.0).invert(), None);
    assert_eq!(Transform::new(1.0, 1.0, 1.0, 1.0, 0.0, 0.0).invert(), None);
    assert_eq!(
        Transform::new(f64::NAN, 0.0, 0.0, 1.0, 0.0, 0.0).invert(),
        None
    );
}

#[test]
fn the_determinant_is_the_scale_of_an_area() {
    assert_eq!(Transform::identity().determinant(), 1.0);
    assert_eq!(Transform::scale(2.0, 3.0).determinant(), 6.0);
    assert!(close(Transform::rotate(45.0).determinant(), 1.0));
    assert!(close(Transform::rotate(123.0).determinant(), 1.0));
    assert!(close(Transform::skew_x(20.0).determinant(), 1.0));
}

#[test]
fn axis_alignment_is_detected() {
    assert!(Transform::identity().is_axis_aligned());
    assert!(Transform::translate(1.0, 2.0).is_axis_aligned());
    assert!(Transform::scale(-3.0, 2.0).is_axis_aligned());
    assert!(!Transform::rotate(45.0).is_axis_aligned());
    assert!(!Transform::skew_x(10.0).is_axis_aligned());
}

#[test]
fn transforming_a_rectangle_takes_the_bounds_of_its_corners() {
    let rect = Rect::from_origin_size(0.0, 0.0, 10.0, 20.0);
    assert_eq!(
        Transform::translate(5.0, 5.0).transform_rect(rect),
        Rect::from_origin_size(5.0, 5.0, 10.0, 20.0)
    );
    // A mirror moves the rectangle across the axis.
    assert_eq!(
        Transform::scale(-1.0, 1.0).transform_rect(rect),
        Rect::from_origin_size(-10.0, 0.0, 10.0, 20.0)
    );
    // A quarter turn swaps the extents.
    let rotated = Transform::rotate(90.0).transform_rect(rect);
    assert!(close(rotated.width(), 20.0));
    assert!(close(rotated.height(), 10.0));
}

#[test]
fn mapping_an_arc_through_a_scale_keeps_the_major_axis_first() {
    let mapped = Transform::scale(2.0, 1.0).map_arc(1.0, 1.0, 0.0);
    assert!((mapped.rx - 2.0).abs() < 1e-12);
    assert!((mapped.ry - 1.0).abs() < 1e-12);
    assert!((mapped.rotation - 0.0).abs() < 1e-12);
    assert!(!mapped.flip_sweep);
}

#[test]
fn mapping_an_arc_through_a_rotation_keeps_a_circle_a_circle() {
    let mapped = Transform::rotate(37.0).map_arc(4.0, 4.0, 0.0);
    assert!((mapped.rx - 4.0).abs() < 1e-12);
    assert!((mapped.ry - 4.0).abs() < 1e-12);
    assert!(!mapped.flip_sweep);
}

#[test]
fn mapping_an_arc_through_a_mirror_flips_the_sweep() {
    assert!(
        Transform::scale(-1.0, 1.0)
            .map_arc(1.0, 1.0, 0.0)
            .flip_sweep
    );
    assert!(
        Transform::scale(1.0, -1.0)
            .map_arc(1.0, 1.0, 0.0)
            .flip_sweep
    );
    assert!(
        !Transform::scale(-1.0, -1.0)
            .map_arc(1.0, 1.0, 0.0)
            .flip_sweep
    );
}

#[test]
fn mapping_an_arc_preserves_the_area_of_its_ellipse() {
    // The product of the radii is the ellipse's area over pi, and an affine
    // transform scales every area by its determinant.
    let transform = Transform::rotate(30.0)
        .multiply(Transform::scale(3.0, 2.0))
        .multiply(Transform::skew_x(15.0));
    let mapped = transform.map_arc(5.0, 2.0, 40.0);
    let expected = 5.0 * 2.0 * transform.determinant().abs();
    assert!(
        (mapped.rx * mapped.ry - expected).abs() < 1e-9,
        "{} vs {expected}",
        mapped.rx * mapped.ry
    );
}

#[test]
fn mapping_a_degenerate_arc_stays_degenerate() {
    let mapped = Transform::rotate(45.0).map_arc(0.0, 0.0, 0.0);
    assert_eq!(mapped.rx, 0.0);
    assert_eq!(mapped.ry, 0.0);
    assert!(!mapped.flip_sweep);
}

#[test]
fn an_identity_transform_changes_nothing() {
    assert!(Transform::identity().is_identity());
    assert!(!Transform::translate(0.0, 1.0).is_identity());
    assert_eq!(
        Transform::identity().apply(point(3.0, 4.0)),
        point(3.0, 4.0)
    );
}

#[test]
fn every_fixture_transform_list_parses_and_composes() {
    for name in common::VALID {
        let document =
            vectory_svg::SvgDocument::parse(common::fixture(name)).expect("fixture should parse");
        for node in document.root.descendants() {
            if let Some(vectory_svg::AttributeValue::TransformList(ops)) =
                node.attribute(vectory_svg::Attribute::Transform)
            {
                let formatted = format_transform_ops(ops);
                assert_eq!(
                    parse_transform_list(&formatted).expect("formatted list should reparse"),
                    *ops,
                    "`{name}`: transform list is not stable"
                );
                // Composing never panics, whatever the values.
                let _ = compose(ops);
            }
        }
    }
}
