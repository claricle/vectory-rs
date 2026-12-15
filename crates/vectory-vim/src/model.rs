//! The Vector Image Model: a normalized, format-independent drawing.
//!
//! A [`Drawing`] is fully resolved geometry. Transforms are baked into
//! coordinates, styles are resolved through inheritance, lengths are resolved
//! into user units, and paint is parsed into [`Paint`] values. Nothing in the
//! model recalls which serialization it came from: an SVG document, a PDF page,
//! or a drawing authored by hand all produce the same shape of data.
//!
//! The model covers the seven SVG shape primitives plus groups, which is every
//! shape [`vectory_svg`] types. A primitive keeps its own geometry type when a
//! transform allows it and becomes a [`Geometry::Path`] when it does not, so no
//! shape needs an approximation to be represented.

use vectory_svg::{PathCommand, Point, Transform, ViewBox};

use crate::color::Color;

/// A drawing: resolved geometry in user units, plus document metadata.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Drawing {
    /// Width of the viewport in user units.
    pub width: f64,
    /// Height of the viewport in user units.
    pub height: f64,
    /// The rectangle of user space the viewport maps, when the source declared
    /// one.
    pub view_box: Option<ViewBox>,
    /// The top-level shapes, in document order.
    pub shapes: Vec<Shape>,
    /// Document-level metadata as `title` and `desc` entries.
    pub metadata: Vec<(String, String)>,
}

impl Drawing {
    /// An empty drawing of the given size.
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            view_box: None,
            shapes: Vec::new(),
            metadata: Vec::new(),
        }
    }

    /// The metadata value stored under `key`, if any.
    pub fn metadata(&self, key: &str) -> Option<&str> {
        self.metadata
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

/// One drawable thing: geometry, resolved style, and a placement transform.
///
/// For a shape converted from SVG the transform is the identity, because the
/// conversion bakes every transform it walks into the geometry. The field exists
/// so that a caller can place the same shape in several positions and resolve it
/// with [`Shape::resolved_geometry`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Shape {
    /// What to draw, in the shape's own coordinate system.
    pub geometry: Geometry,
    /// How to draw it, with inheritance already resolved.
    pub style: Style,
    /// Where to draw it. Identity for a shape converted from SVG.
    pub transform: Transform,
}

impl Shape {
    /// A shape at the origin.
    pub const fn new(geometry: Geometry, style: Style) -> Self {
        Self {
            geometry,
            style,
            transform: Transform::identity(),
        }
    }

    /// The shape's geometry with its placement transform applied.
    ///
    /// An identity transform returns the geometry unchanged, so this is free for
    /// shapes converted from SVG.
    pub fn resolved_geometry(&self) -> Geometry {
        match &self.geometry {
            Geometry::Group(children) if !self.transform.is_identity() => Geometry::Group(
                children
                    .iter()
                    .map(|child| {
                        let mut placed = child.clone();
                        placed.transform = self.transform.multiply(child.transform);
                        placed
                    })
                    .collect(),
            ),
            _ => self.geometry.transformed(self.transform),
        }
    }
}

/// What to draw.
///
/// Every variant maps to exactly one SVG element, and [`Geometry::Path`] covers
/// anything the other variants cannot express, so the model is closed over the
/// shapes SVG has.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Geometry {
    /// An arbitrary shape.
    Path(Vec<PathCommand>),
    /// An axis-aligned rectangle with optional corner radii.
    Rect {
        /// Left edge.
        x: f64,
        /// Top edge.
        y: f64,
        /// Horizontal size.
        width: f64,
        /// Vertical size.
        height: f64,
        /// Horizontal corner radius, `0.0` for square corners.
        rx: f64,
        /// Vertical corner radius, `0.0` for square corners.
        ry: f64,
    },
    /// A circle.
    Circle {
        /// Horizontal center.
        cx: f64,
        /// Vertical center.
        cy: f64,
        /// Radius.
        r: f64,
    },
    /// An axis-aligned ellipse.
    Ellipse {
        /// Horizontal center.
        cx: f64,
        /// Vertical center.
        cy: f64,
        /// Horizontal radius.
        rx: f64,
        /// Vertical radius.
        ry: f64,
    },
    /// A straight line between two points.
    Line {
        /// First end's horizontal coordinate.
        x1: f64,
        /// First end's vertical coordinate.
        y1: f64,
        /// Second end's horizontal coordinate.
        x2: f64,
        /// Second end's vertical coordinate.
        y2: f64,
    },
    /// An open sequence of connected lines.
    Polyline(Vec<Point>),
    /// A closed sequence of connected lines.
    Polygon(Vec<Point>),
    /// A container of shapes, preserving the source's grouping.
    Group(Vec<Shape>),
}

impl Geometry {
    /// The geometry as path data, in its own coordinate system.
    ///
    /// Rounded corners and circles become arcs, so the conversion is exact: the
    /// path traces the same curve as the primitive it came from. For a group it
    /// is the concatenation of its children's paths.
    pub fn to_path(&self) -> Vec<PathCommand> {
        match self {
            Self::Path(commands) => commands.clone(),
            Self::Rect {
                x,
                y,
                width,
                height,
                rx,
                ry,
            } => rect_to_path(*x, *y, *width, *height, *rx, *ry),
            Self::Circle { cx, cy, r } => ellipse_to_path(*cx, *cy, *r, *r),
            Self::Ellipse { cx, cy, rx, ry } => ellipse_to_path(*cx, *cy, *rx, *ry),
            Self::Line { x1, y1, x2, y2 } => vec![
                PathCommand::MoveTo(Point::new(*x1, *y1)),
                PathCommand::LineTo(Point::new(*x2, *y2)),
            ],
            Self::Polyline(points) => polyline_to_path(points, false),
            Self::Polygon(points) => polyline_to_path(points, true),
            Self::Group(children) => children
                .iter()
                .flat_map(|child| child.resolved_geometry().to_path())
                .collect(),
        }
    }

    /// The geometry with a transform applied.
    ///
    /// An identity transform returns the geometry unchanged. An axis-aligned
    /// transform — any scale and translation, a mirror included — is folded into
    /// a primitive's own coordinates, turning a circle into an ellipse only when
    /// the two scales differ. Any other transform produces a path, because a
    /// rotated rectangle is not a rectangle; the path is exact, since an arc maps
    /// to an arc. A group is left alone, because its children carry their own
    /// transforms.
    pub fn transformed(&self, transform: Transform) -> Geometry {
        if transform.is_identity() {
            return self.clone();
        }
        if transform.is_axis_aligned() {
            if let Some(scaled) = self.scaled_axis_aligned(transform) {
                return scaled;
            }
        }
        Geometry::Path(transform_path(&self.to_path(), &transform))
    }

    /// Applies an axis-aligned transform to a primitive, keeping its type.
    ///
    /// Returns `None` for a group, which has no coordinates of its own.
    fn scaled_axis_aligned(&self, transform: Transform) -> Option<Geometry> {
        let sx = transform.a.abs();
        let sy = transform.d.abs();
        match self {
            Self::Path(commands) => Some(Self::Path(transform_path(commands, &transform))),
            Self::Rect {
                x,
                y,
                width,
                height,
                rx,
                ry,
            } => {
                let first = transform.apply(Point::new(*x, *y));
                let second = transform.apply(Point::new(*x + *width, *y + *height));
                Some(Self::Rect {
                    x: first.x.min(second.x),
                    y: first.y.min(second.y),
                    width: (second.x - first.x).abs(),
                    height: (second.y - first.y).abs(),
                    rx: rx * sx,
                    ry: ry * sy,
                })
            }
            Self::Circle { cx, cy, r } => {
                let center = transform.apply(Point::new(*cx, *cy));
                if sx == sy {
                    Some(Self::Circle {
                        cx: center.x,
                        cy: center.y,
                        r: r * sx,
                    })
                } else {
                    Some(Self::Ellipse {
                        cx: center.x,
                        cy: center.y,
                        rx: r * sx,
                        ry: r * sy,
                    })
                }
            }
            Self::Ellipse { cx, cy, rx, ry } => {
                let center = transform.apply(Point::new(*cx, *cy));
                Some(Self::Ellipse {
                    cx: center.x,
                    cy: center.y,
                    rx: rx * sx,
                    ry: ry * sy,
                })
            }
            Self::Line { x1, y1, x2, y2 } => {
                let first = transform.apply(Point::new(*x1, *y1));
                let second = transform.apply(Point::new(*x2, *y2));
                Some(Self::Line {
                    x1: first.x,
                    y1: first.y,
                    x2: second.x,
                    y2: second.y,
                })
            }
            Self::Polyline(points) => Some(Self::Polyline(
                points.iter().map(|point| transform.apply(*point)).collect(),
            )),
            Self::Polygon(points) => Some(Self::Polygon(
                points.iter().map(|point| transform.apply(*point)).collect(),
            )),
            Self::Group(_) => None,
        }
    }

    /// The name of the SVG element the geometry serializes as.
    pub fn element_name(&self) -> &'static str {
        match self {
            Self::Path(_) => "path",
            Self::Rect { .. } => "rect",
            Self::Circle { .. } => "circle",
            Self::Ellipse { .. } => "ellipse",
            Self::Line { .. } => "line",
            Self::Polyline(_) => "polyline",
            Self::Polygon(_) => "polygon",
            Self::Group(_) => "g",
        }
    }
}

/// How a shape's inside is painted.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Paint {
    /// Nothing is painted.
    None,
    /// The inherited `color` value.
    CurrentColor,
    /// A solid color.
    Color(Color),
    /// A reference to a paint server, written as it was in the source, `#name`
    /// for a fragment.
    ///
    /// The paint server itself is not part of the model; a conversion that
    /// meets one records it in the loss ledger.
    Uri(String),
}

impl Paint {
    /// Returns `true` for [`Paint::None`].
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }
}

/// The shape of an open subpath's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Linecap {
    /// Stop at the end point.
    #[default]
    Butt,
    /// A half disc centered on the end point.
    Round,
    /// A half square centered on the end point.
    Square,
}

impl Linecap {
    /// The attribute value this serializes as.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Butt => "butt",
            Self::Round => "round",
            Self::Square => "square",
        }
    }

    /// Reads a `stroke-linecap` value.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "butt" => Some(Self::Butt),
            "round" => Some(Self::Round),
            "square" => Some(Self::Square),
            _ => None,
        }
    }
}

/// The shape of a corner between two segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Linejoin {
    /// Extend the outer edges until they meet.
    #[default]
    Miter,
    /// A half disc centered on the corner.
    Round,
    /// Cut the corner off.
    Bevel,
}

impl Linejoin {
    /// The attribute value this serializes as.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Miter => "miter",
            Self::Round => "round",
            Self::Bevel => "bevel",
        }
    }

    /// Reads a `stroke-linejoin` value.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "miter" => Some(Self::Miter),
            "round" => Some(Self::Round),
            "bevel" => Some(Self::Bevel),
            _ => None,
        }
    }
}

/// How a self-intersecting shape is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FillRule {
    /// Fill where a ray crosses a nonzero number of edges.
    #[default]
    NonZero,
    /// Fill where a ray crosses an odd number of edges.
    EvenOdd,
}

impl FillRule {
    /// The attribute value this serializes as.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NonZero => "nonzero",
            Self::EvenOdd => "evenodd",
        }
    }

    /// Reads a `fill-rule` value.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim() {
            "nonzero" => Some(Self::NonZero),
            "evenodd" => Some(Self::EvenOdd),
            _ => None,
        }
    }
}

/// Resolved presentation properties.
///
/// The defaults are the SVG initial values, so a `Style` built with
/// [`Style::default`] paints as an element with no presentation attributes at
/// all does.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Style {
    /// The fill paint. `None` leaves the value to inherit.
    pub fill: Option<Paint>,
    /// The stroke paint. `None` leaves the value to inherit, which is the
    /// initial value of `stroke`.
    pub stroke: Option<Paint>,
    /// Stroke width in user units.
    pub stroke_width: f64,
    /// The shape of open subpath ends.
    pub stroke_linecap: Linecap,
    /// The shape of corners.
    pub stroke_linejoin: Linejoin,
    /// Group opacity, from `0` to `1`.
    pub opacity: f64,
    /// Fill opacity, from `0` to `1`.
    pub fill_opacity: f64,
    /// Stroke opacity, from `0` to `1`.
    pub stroke_opacity: f64,
    /// How a self-intersecting shape is filled.
    pub fill_rule: FillRule,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            fill: Some(Paint::Color(Color::BLACK)),
            stroke: None,
            stroke_width: 1.0,
            stroke_linecap: Linecap::Butt,
            stroke_linejoin: Linejoin::Miter,
            opacity: 1.0,
            fill_opacity: 1.0,
            stroke_opacity: 1.0,
            fill_rule: FillRule::NonZero,
        }
    }
}

impl Style {
    /// Writes the properties that differ from `parent` into `attributes`.
    ///
    /// Serialization emits only differences, because an inherited property that
    /// is written out again would override the inherited value on the way back
    /// and change the drawing.
    pub fn differences(&self, parent: &Style) -> Vec<(&'static str, String)> {
        let mut differences = Vec::new();
        if self.fill != parent.fill {
            if let Some(paint) = &self.fill {
                differences.push(("fill", paint.to_string()));
            }
        }
        if self.stroke != parent.stroke {
            if let Some(paint) = &self.stroke {
                differences.push(("stroke", paint.to_string()));
            }
        }
        if self.stroke_width != parent.stroke_width {
            differences.push((
                "stroke-width",
                vectory_svg::format_number(self.stroke_width),
            ));
        }
        if self.stroke_linecap != parent.stroke_linecap {
            differences.push(("stroke-linecap", self.stroke_linecap.as_str().to_string()));
        }
        if self.stroke_linejoin != parent.stroke_linejoin {
            differences.push(("stroke-linejoin", self.stroke_linejoin.as_str().to_string()));
        }
        if self.opacity != parent.opacity {
            differences.push(("opacity", vectory_svg::format_number(self.opacity)));
        }
        if self.fill_opacity != parent.fill_opacity {
            differences.push((
                "fill-opacity",
                vectory_svg::format_number(self.fill_opacity),
            ));
        }
        if self.stroke_opacity != parent.stroke_opacity {
            differences.push((
                "stroke-opacity",
                vectory_svg::format_number(self.stroke_opacity),
            ));
        }
        if self.fill_rule != parent.fill_rule {
            differences.push(("fill-rule", self.fill_rule.as_str().to_string()));
        }
        differences
    }
}

impl std::fmt::Display for Paint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("none"),
            Self::CurrentColor => f.write_str("currentColor"),
            Self::Color(color) => write!(f, "{color}"),
            Self::Uri(reference) => write!(f, "url({reference})"),
        }
    }
}

/// Clamps a corner radius to `0..=limit`.
///
/// A limit below zero, which a shape with a negative size produces, clamps to
/// zero rather than panicking, and a non-finite radius or limit clamps to zero
/// as well.
fn clamp_radius(value: f64, limit: f64) -> f64 {
    if !value.is_finite() || !limit.is_finite() {
        return 0.0;
    }
    value.clamp(0.0, limit.max(0.0))
}

/// Builds the path of a rectangle, with rounded corners when the radii say so.
///
/// Radii larger than half the corresponding size are clamped, as SVG requires,
/// and a zero radius in either direction gives square corners.
fn rect_to_path(x: f64, y: f64, width: f64, height: f64, rx: f64, ry: f64) -> Vec<PathCommand> {
    // SVG does not render a rectangle with either dimension zero. A collapsed
    // outline could still paint a stroke; an empty path keeps it non-rendering.
    if width == 0.0 || height == 0.0 {
        return Vec::new();
    }
    let rx = clamp_radius(rx, width / 2.0);
    let ry = clamp_radius(ry, height / 2.0);
    let right = x + width;
    let bottom = y + height;
    if rx <= 0.0 || ry <= 0.0 {
        return vec![
            PathCommand::MoveTo(Point::new(x, y)),
            PathCommand::LineTo(Point::new(right, y)),
            PathCommand::LineTo(Point::new(right, bottom)),
            PathCommand::LineTo(Point::new(x, bottom)),
            PathCommand::Close,
        ];
    }
    vec![
        PathCommand::MoveTo(Point::new(x + rx, y)),
        PathCommand::LineTo(Point::new(right - rx, y)),
        corner(rx, ry, Point::new(right, y + ry)),
        PathCommand::LineTo(Point::new(right, bottom - ry)),
        corner(rx, ry, Point::new(right - rx, bottom)),
        PathCommand::LineTo(Point::new(x + rx, bottom)),
        corner(rx, ry, Point::new(x, bottom - ry)),
        PathCommand::LineTo(Point::new(x, y + ry)),
        corner(rx, ry, Point::new(x + rx, y)),
        PathCommand::Close,
    ]
}

/// One quarter of an ellipse, the corner of a rounded rectangle.
fn corner(rx: f64, ry: f64, end: Point) -> PathCommand {
    PathCommand::ArcTo {
        rx,
        ry,
        x_axis_rotation: 0.0,
        large_arc: false,
        sweep: true,
        end,
    }
}

/// Builds the path of a circle or an axis-aligned ellipse: two half arcs.
fn ellipse_to_path(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<PathCommand> {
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

/// Builds the path of a polyline or a polygon.
fn polyline_to_path(points: &[Point], close: bool) -> Vec<PathCommand> {
    let mut commands = Vec::with_capacity(points.len() + 1);
    if let Some(first) = points.first() {
        commands.push(PathCommand::MoveTo(*first));
    }
    for point in points.iter().skip(1) {
        commands.push(PathCommand::LineTo(*point));
    }
    if close && !points.is_empty() {
        commands.push(PathCommand::Close);
    }
    commands
}

/// Applies a transform to path data.
fn transform_path(commands: &[PathCommand], transform: &Transform) -> Vec<PathCommand> {
    vectory_svg::path::transform_path_commands(commands, *transform)
}
