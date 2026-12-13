//! Table-driven tests of the `d` attribute grammar.

mod common;

use vectory_svg::path::{
    control_point_bounds, format_path_commands, parse_path_data, transform_path_commands,
};
use vectory_svg::{PathCommand as Command, PathErrorKind, Point, Rect, Transform};

fn point(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

/// Every accepted input, with the commands it must produce. Coordinates in the
/// expected values are absolute: relative commands are resolved by the parser.
fn accepted() -> Vec<(&'static str, Vec<Command>)> {
    vec![
        ("", vec![]),
        ("   \t\n ", vec![]),
        ("M0 0", vec![Command::MoveTo(point(0.0, 0.0))]),
        ("m0 0", vec![Command::MoveTo(point(0.0, 0.0))]),
        ("M 10 20", vec![Command::MoveTo(point(10.0, 20.0))]),
        ("M10,20", vec![Command::MoveTo(point(10.0, 20.0))]),
        ("M 10 , 20", vec![Command::MoveTo(point(10.0, 20.0))]),
        (
            "M10 20L30 40",
            vec![
                Command::MoveTo(point(10.0, 20.0)),
                Command::LineTo(point(30.0, 40.0)),
            ],
        ),
        // Implicit repetition of moveto becomes lineto.
        (
            "M0 0 10 10 20 20",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::LineTo(point(10.0, 10.0)),
                Command::LineTo(point(20.0, 20.0)),
            ],
        ),
        (
            "m10 10 5 5",
            vec![
                Command::MoveTo(point(10.0, 10.0)),
                Command::LineTo(point(15.0, 15.0)),
            ],
        ),
        // Implicit repetition of lineto, relative.
        (
            "M0 0l1 1 2 2",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::LineTo(point(1.0, 1.0)),
                Command::LineTo(point(3.0, 3.0)),
            ],
        ),
        (
            "M0 0H10",
            vec![Command::MoveTo(point(0.0, 0.0)), Command::HorizTo(10.0)],
        ),
        (
            "M0 0h10 5",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::HorizTo(10.0),
                Command::HorizTo(15.0),
            ],
        ),
        (
            "M0 0V-4",
            vec![Command::MoveTo(point(0.0, 0.0)), Command::VertTo(-4.0)],
        ),
        (
            "M0 0 C1 2 3 4 5 6",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::CurveTo {
                    c1: point(1.0, 2.0),
                    c2: point(3.0, 4.0),
                    end: point(5.0, 6.0),
                },
            ],
        ),
        // Relative cubic, measured from the current point.
        (
            "M10 10c1 2 3 4 5 6",
            vec![
                Command::MoveTo(point(10.0, 10.0)),
                Command::CurveTo {
                    c1: point(11.0, 12.0),
                    c2: point(13.0, 14.0),
                    end: point(15.0, 16.0),
                },
            ],
        ),
        (
            "M0 0S1 2 3 4",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::SmoothCurveTo {
                    c2: point(1.0, 2.0),
                    end: point(3.0, 4.0),
                },
            ],
        ),
        (
            "M0 0s1 2 3 4",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::SmoothCurveTo {
                    c2: point(1.0, 2.0),
                    end: point(3.0, 4.0),
                },
            ],
        ),
        (
            "M0 0Q1 2 3 4",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::QuadTo {
                    control: point(1.0, 2.0),
                    end: point(3.0, 4.0),
                },
            ],
        ),
        (
            "M10 10q1 2 3 4",
            vec![
                Command::MoveTo(point(10.0, 10.0)),
                Command::QuadTo {
                    control: point(11.0, 12.0),
                    end: point(13.0, 14.0),
                },
            ],
        ),
        (
            "M0 0T3 4",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::SmoothQuadTo(point(3.0, 4.0)),
            ],
        ),
        (
            "M0 0t3 4 5 6",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::SmoothQuadTo(point(3.0, 4.0)),
                Command::SmoothQuadTo(point(8.0, 10.0)),
            ],
        ),
        (
            "M0 0 Z",
            vec![Command::MoveTo(point(0.0, 0.0)), Command::Close],
        ),
        (
            "M0 0z",
            vec![Command::MoveTo(point(0.0, 0.0)), Command::Close],
        ),
        // A close returns the current point to the start of the subpath.
        (
            "M10 10L20 20Zl5 5",
            vec![
                Command::MoveTo(point(10.0, 10.0)),
                Command::LineTo(point(20.0, 20.0)),
                Command::Close,
                Command::LineTo(point(15.0, 15.0)),
            ],
        ),
        // Arc with spaced flags.
        (
            "M0 0A25 30 45 1 0 100 50",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::ArcTo {
                    rx: 25.0,
                    ry: 30.0,
                    x_axis_rotation: 45.0,
                    large_arc: true,
                    sweep: false,
                    end: point(100.0, 50.0),
                },
            ],
        ),
        // The compact arc-flag form from the specification's arc note: `011` is the
        // large-arc flag, the sweep flag, and the start of the end x.
        (
            "M0 0a5 5 45 0110 -10",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::ArcTo {
                    rx: 5.0,
                    ry: 5.0,
                    x_axis_rotation: 45.0,
                    large_arc: false,
                    sweep: true,
                    end: point(10.0, -10.0),
                },
            ],
        ),
        (
            "M0 0a1 1 0 001 1",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::ArcTo {
                    rx: 1.0,
                    ry: 1.0,
                    x_axis_rotation: 0.0,
                    large_arc: false,
                    sweep: false,
                    end: point(1.0, 1.0),
                },
            ],
        ),
        (
            "M0 0a1 1 0 11 1 1",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::ArcTo {
                    rx: 1.0,
                    ry: 1.0,
                    x_axis_rotation: 0.0,
                    large_arc: true,
                    sweep: true,
                    end: point(1.0, 1.0),
                },
            ],
        ),
        // Both flags compact, then a signed end point glued to the sweep flag.
        (
            "M0 0a1 1 0 11-1 -1",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::ArcTo {
                    rx: 1.0,
                    ry: 1.0,
                    x_axis_rotation: 0.0,
                    large_arc: true,
                    sweep: true,
                    end: point(-1.0, -1.0),
                },
            ],
        ),
        // The ambiguity the specification resolves by reading flags as single
        // characters: the `1` after the rotation is the large-arc flag, so the end
        // point is (0, 10) and not (10, 10).
        (
            "M0 0A1 1 0 1 10 10",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::ArcTo {
                    rx: 1.0,
                    ry: 1.0,
                    x_axis_rotation: 0.0,
                    large_arc: true,
                    sweep: true,
                    end: point(0.0, 10.0),
                },
            ],
        ),
        // Exponents, signs, and leading dots.
        ("M1e2 2E2", vec![Command::MoveTo(point(100.0, 200.0))]),
        ("M+10 -10", vec![Command::MoveTo(point(10.0, -10.0))]),
        ("M.5 .5", vec![Command::MoveTo(point(0.5, 0.5))]),
        ("M1.5.5", vec![Command::MoveTo(point(1.5, 0.5))]),
        ("M5. 5.", vec![Command::MoveTo(point(5.0, 5.0))]),
        ("M1e2-2e-2", vec![Command::MoveTo(point(100.0, -0.02))]),
        ("M1.5e+1.5e-1", vec![Command::MoveTo(point(15.0, 0.05))]),
        (
            "M0 0L1e-3 1e3",
            vec![
                Command::MoveTo(point(0.0, 0.0)),
                Command::LineTo(point(0.001, 1000.0)),
            ],
        ),
    ]
}

/// Every rejected input, with the error kind and the byte offset it must report.
fn rejected() -> Vec<(&'static str, PathErrorKind, usize)> {
    vec![
        ("L10 10", PathErrorKind::MissingMoveTo, 0),
        ("l10 10", PathErrorKind::MissingMoveTo, 0),
        ("Z", PathErrorKind::MissingMoveTo, 0),
        ("H10", PathErrorKind::MissingMoveTo, 0),
        ("X10 10", PathErrorKind::UnknownCommand('X'), 0),
        ("b10 10", PathErrorKind::UnknownCommand('b'), 0),
        ("M10", PathErrorKind::UnexpectedEndOfInput, 3),
        ("M10 10 L20", PathErrorKind::UnexpectedEndOfInput, 10),
        ("M10 x", PathErrorKind::UnexpectedCharacter('x'), 4),
        ("M10 10 L20 y", PathErrorKind::UnexpectedCharacter('y'), 11),
        (
            "M10 10 L20 20 ?",
            PathErrorKind::UnexpectedCharacter('?'),
            14,
        ),
        ("M1e 10", PathErrorKind::UnterminatedNumber, 2),
        ("M1e+ 10", PathErrorKind::UnterminatedNumber, 2),
        ("M1e999 10", PathErrorKind::NumberOutOfRange, 1),
        (
            "M0 0a1 1 0 2 1 10 10",
            PathErrorKind::InvalidArcFlag('2'),
            11,
        ),
        (
            "M0 0a1 1 0 1 2 10 10",
            PathErrorKind::InvalidArcFlag('2'),
            13,
        ),
        ("M0 0 A 1 1 0 1", PathErrorKind::UnexpectedEndOfInput, 14),
        ("M0 0C1 2 3 4", PathErrorKind::UnexpectedEndOfInput, 12),
    ]
}

#[test]
fn accepted_path_data_parses_to_the_expected_commands() {
    for (input, expected) in accepted() {
        let parsed = parse_path_data(input)
            .unwrap_or_else(|error| panic!("`{input}` should parse, but failed with {error}"));
        assert_eq!(parsed, *expected, "unexpected commands for `{input}`");
    }
}

#[test]
fn rejected_path_data_reports_the_expected_error_and_offset() {
    for (input, kind, offset) in rejected() {
        match parse_path_data(input) {
            Ok(commands) => panic!(
                "`{input}` should be rejected, but parsed to {:?}",
                format_path_commands(&commands)
            ),
            Err(error) => {
                assert_eq!(error.kind, kind, "unexpected error kind for `{input}`");
                assert_eq!(error.offset, offset, "unexpected offset for `{input}`");
            }
        }
    }
}

#[test]
fn parsing_ignores_a_command_letter_after_a_separator() {
    // A comma-wsp separator may sit between argument groups, and the next
    // command letter must not be consumed as an argument.
    let parsed = parse_path_data("M0 0, L1 1 ,H5").expect("valid path data");
    assert_eq!(
        parsed,
        vec![
            Command::MoveTo(point(0.0, 0.0)),
            Command::LineTo(point(1.0, 1.0)),
            Command::HorizTo(5.0),
        ]
    );
}

#[test]
fn formatting_then_parsing_is_identity() {
    for (input, _) in accepted() {
        let parsed = parse_path_data(input).expect("valid path data");
        let formatted = format_path_commands(&parsed);
        let reparsed = parse_path_data(&formatted).unwrap_or_else(|error| {
            panic!("`{formatted}` should reparse, but failed with {error}")
        });
        assert_eq!(parsed, reparsed, "formatting `{input}` is not stable");
        assert_eq!(
            formatted,
            format_path_commands(&reparsed),
            "formatting `{input}` is not canonical"
        );
    }
}

#[test]
fn formatting_uses_the_canonical_form() {
    let parsed = parse_path_data("M 1e2 , 2E0 L 3 4 Z").expect("valid path data");
    assert_eq!(format_path_commands(&parsed), "M 100 2 L 3 4 Z");
}

#[test]
fn transforming_rewrites_every_coordinate() {
    let parsed = parse_path_data("M1 1 L2 2 H3 V4 Z").expect("valid path data");
    let transformed = transform_path_commands(&parsed, Transform::translate(10.0, 20.0));
    assert_eq!(
        transformed,
        vec![
            Command::MoveTo(point(11.0, 21.0)),
            Command::LineTo(point(12.0, 22.0)),
            // Horizontal and vertical lines become lines, because the
            // coordinate they leave implicit has moved.
            Command::LineTo(point(13.0, 22.0)),
            Command::LineTo(point(13.0, 24.0)),
            Command::Close,
        ]
    );
}

#[test]
fn transforming_an_arc_keeps_it_an_arc() {
    let parsed = parse_path_data("M0 0 A2 1 0 0 1 4 0").expect("valid path data");
    let transformed = transform_path_commands(&parsed, Transform::scale(3.0, 3.0));
    let Command::ArcTo {
        rx,
        ry,
        x_axis_rotation,
        large_arc,
        sweep,
        end,
    } = transformed[1]
    else {
        panic!("the arc should stay an arc");
    };
    assert_eq!(rx, 6.0);
    assert_eq!(ry, 3.0);
    assert_eq!(x_axis_rotation, 0.0);
    assert!(!large_arc);
    assert!(sweep);
    assert_eq!(end, point(12.0, 0.0));
}

#[test]
fn transforming_an_arc_through_a_mirror_flips_its_sweep() {
    let parsed = parse_path_data("M0 0 A2 2 0 0 1 4 0").expect("valid path data");
    let transformed = transform_path_commands(&parsed, Transform::scale(-1.0, 1.0));
    let Command::ArcTo { sweep, end, .. } = transformed[1] else {
        panic!("the arc should stay an arc");
    };
    assert!(!sweep, "a mirror reverses the sweep direction");
    assert_eq!(end, point(-4.0, 0.0));
}

#[test]
fn control_point_bounds_cover_anchor_and_control_points() {
    let parsed = parse_path_data("M1 1 L3 5 H9 V-2").expect("valid path data");
    assert_eq!(
        control_point_bounds(&parsed),
        Some(Rect {
            min_x: 1.0,
            min_y: -2.0,
            max_x: 9.0,
            max_y: 5.0
        })
    );
    assert_eq!(control_point_bounds(&[]), None);
}

#[test]
fn every_fixture_path_data_parses() {
    for name in common::VALID {
        let document =
            vectory_svg::SvgDocument::parse(common::fixture(name)).expect("fixture should parse");
        for node in document.root.descendants() {
            if let Some(vectory_svg::AttributeValue::Path(commands)) =
                node.attribute(vectory_svg::Attribute::D)
            {
                let formatted = format_path_commands(commands.as_slice());
                assert_eq!(
                    parse_path_data(&formatted).expect("formatted path data should reparse"),
                    *commands,
                    "`{name}`: path data is not stable"
                );
            }
        }
    }
}
