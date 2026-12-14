use vectory_vim::{
    Color, Drawing, Geometry, Linecap, Linejoin, Paint, PathCommand, Point, Shape, Style,
    Transform, ViewBox,
};

#[test]
fn document_keeps_grouped_paths_and_presentation() {
    let commands = vec![
        PathCommand::MoveTo(Point::new(1.0, 2.0)),
        PathCommand::LineTo(Point::new(3.0, 4.0)),
        PathCommand::CurveTo {
            c1: Point::new(5.0, 6.0),
            c2: Point::new(7.0, 8.0),
            end: Point::new(9.0, 10.0),
        },
        PathCommand::QuadTo {
            control: Point::new(11.0, 12.0),
            end: Point::new(13.0, 14.0),
        },
        PathCommand::ArcTo {
            rx: 15.0,
            ry: 16.0,
            x_axis_rotation: 30.0,
            large_arc: true,
            sweep: false,
            end: Point::new(17.0, 18.0),
        },
        PathCommand::Close,
    ];
    let style = Style {
        fill: Some(Paint::Color(Color::rgba(10, 20, 30, 128))),
        stroke: Some(Paint::Color(Color::WHITE)),
        stroke_width: 2.5,
        stroke_linecap: Linecap::Round,
        stroke_linejoin: Linejoin::Bevel,
        opacity: 0.75,
        fill_opacity: 0.5,
        stroke_opacity: 0.25,
        ..Style::default()
    };
    let path = Shape::new(Geometry::Path(commands.clone()), style.clone());
    let mut drawing = Drawing::new(640.0, 480.0);
    drawing.view_box = Some(ViewBox {
        min_x: -10.0,
        min_y: -20.0,
        width: 320.0,
        height: 240.0,
    });
    drawing.shapes.push(Shape::new(
        Geometry::Group(vec![path.clone()]),
        Style::default(),
    ));

    assert_eq!((drawing.width, drawing.height), (640.0, 480.0));
    assert_eq!(drawing.shapes[0].geometry.to_path(), commands);
    assert_eq!(path.style, style);
    assert_eq!(path.transform, Transform::identity());
    assert_eq!(drawing.clone(), drawing);
}

#[test]
fn group_transform_composes_outside_child_transform() {
    let mut child = Shape::new(
        Geometry::Path(vec![
            PathCommand::MoveTo(Point::new(1.0, 2.0)),
            PathCommand::LineTo(Point::new(3.0, 4.0)),
            PathCommand::Close,
        ]),
        Style::default(),
    );
    child.transform = Transform::scale(2.0, 3.0);
    let mut group = Shape::new(Geometry::Group(vec![child.clone()]), Style::default());
    group.transform = Transform::translate(10.0, 20.0);

    assert_eq!(
        group.resolved_geometry().to_path(),
        vec![
            PathCommand::MoveTo(Point::new(12.0, 26.0)),
            PathCommand::LineTo(Point::new(16.0, 32.0)),
            PathCommand::Close,
        ]
    );
    assert_eq!(group.geometry, Geometry::Group(vec![child]));
}

#[cfg(feature = "serde")]
#[test]
fn drawing_round_trips_through_serde_json() -> Result<(), serde_json::Error> {
    let mut drawing = Drawing::new(640.0, 480.0);
    drawing.view_box = Some(ViewBox {
        min_x: -10.0,
        min_y: -20.0,
        width: 320.0,
        height: 240.0,
    });
    drawing
        .metadata
        .push(("title".into(), "Sample drawing".into()));
    let mut path = Shape::new(
        Geometry::Path(vec![
            PathCommand::MoveTo(Point::new(2.0, 4.0)),
            PathCommand::ArcTo {
                rx: 10.0,
                ry: 6.0,
                x_axis_rotation: 30.0,
                large_arc: true,
                sweep: false,
                end: Point::new(12.0, 8.0),
            },
            PathCommand::Close,
        ]),
        Style {
            fill: Some(Paint::Color(Color::rgba(10, 20, 30, 128))),
            stroke: Some(Paint::Color(Color::WHITE)),
            stroke_width: 2.5,
            stroke_linecap: Linecap::Round,
            stroke_linejoin: Linejoin::Bevel,
            opacity: 0.75,
            ..Style::default()
        },
    );
    path.transform = Transform::new(2.0, 0.5, -0.25, 3.0, 10.0, 20.0);
    drawing
        .shapes
        .push(Shape::new(Geometry::Group(vec![path]), Style::default()));

    let json = serde_json::to_string(&drawing)?;
    assert_eq!(serde_json::from_str::<Drawing>(&json)?, drawing);
    Ok(())
}
