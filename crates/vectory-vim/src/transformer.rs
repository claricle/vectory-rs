//! Transformers between the SVG model and the Vector Image Model.
//!
//! [`from_svg`] resolves an [`SvgDocument`] into a [`Drawing`]: it walks the
//! element tree, composes the transform list of every ancestor into the geometry,
//! resolves presentation attributes through inheritance, resolves lengths into
//! user units, and inlines `use` references. Everything it could not carry is
//! reported in the loss ledger.
//!
//! [`to_svg`] is the other direction: it emits canonical SVG for a drawing,
//! writing only the style properties that differ from the parent so that
//! inheritance survives the trip back.
//!
//! # Round-trip
//!
//! For any document SVG can model, `from_svg(to_svg(from_svg(d)))` equals
//! `from_svg(d)`, and the geometry of `to_svg(from_svg(d))` matches the geometry
//! of `d` with its transforms applied, exactly. Nothing is approximated: an arc
//! stays an arc under any affine transform, and a primitive keeps its own
//! geometry type whenever the transform allows it.

use vectory_svg::{
    compose, parse_length, Attribute, AttributeValue, Length, Point, SvgDocument, SvgElementName,
    SvgNode, Transform, Unit, ViewBox,
};

use crate::capability::{attribute_support, element_support};
use crate::color::parse_color;
use crate::error::VimError;
use crate::ledger::{Ledger, LossKind};
use crate::model::{Drawing, FillRule, Geometry, Linecap, Linejoin, Paint, Shape, Style};

/// How deep a chain of `use` references may go before it is reported as
/// unresolved.
const MAX_REFERENCE_DEPTH: usize = 16;

/// The reference a percentage resolves against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reference {
    /// The viewport's width.
    Width,
    /// The viewport's height.
    Height,
    /// The viewport's normalized diagonal, `sqrt((width² + height²) / 2)`, which
    /// SVG defines for lengths that have no axis.
    Diagonal,
}

/// What became of a length-valued attribute.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Resolved {
    /// The attribute is absent or empty.
    Absent,
    /// The attribute resolved to a value in user units.
    Value(f64),
    /// The attribute is in a unit that has no fixed size in user units; a loss
    /// has been recorded.
    Unresolved,
}

/// The resolved size of the viewport a document establishes.
#[derive(Debug, Clone, Copy)]
struct Viewport {
    width: f64,
    height: f64,
}

impl Viewport {
    /// The length a percentage of the given reference resolves against.
    fn reference(self, reference: Reference) -> f64 {
        match reference {
            Reference::Width => self.width,
            Reference::Height => self.height,
            Reference::Diagonal => {
                ((self.width * self.width + self.height * self.height) / 2.0).sqrt()
            }
        }
    }
}

/// The coordinate system and resolved style a node is interpreted in.
#[derive(Debug, Clone)]
struct Frame {
    transform: Transform,
    style: Style,
}

/// Reads an SVG document into a drawing, reporting what it dropped.
///
/// # Errors
///
/// Returns [`VimError::UnexpectedRoot`] when the document's root is not `svg`,
/// [`VimError::MissingViewport`] when the document declares no usable size, and
/// [`VimError::UnresolvablePercentage`] when a root dimension is a percentage
/// and no `viewBox` sizes it.
pub fn from_svg(document: &SvgDocument) -> Result<(Drawing, Vec<crate::ledger::Loss>), VimError> {
    let root = &document.root;
    if root.name != SvgElementName::Svg {
        return Err(VimError::UnexpectedRoot {
            found: root.name.to_string(),
        });
    }
    let view_box = read_view_box(root);
    let viewport = viewport_of(root, view_box)?;
    let mut converter = Converter {
        document,
        viewport,
        ledger: Ledger::new(),
        references: Vec::new(),
    };
    let metadata = read_metadata(root);
    let style = converter.style_of(root, &Style::default());
    let frame = Frame {
        transform: converter.local_transform(root),
        style,
    };
    let mut shapes = Vec::new();
    for child in &root.children {
        if matches!(child.name, SvgElementName::Title | SvgElementName::Desc) {
            continue;
        }
        shapes.extend(converter.element_shapes(child, &frame, 0));
    }
    converter.attribute_losses(root);
    Ok((
        Drawing {
            width: viewport.width,
            height: viewport.height,
            view_box,
            shapes,
            metadata,
        },
        converter.ledger.into_losses(),
    ))
}

/// Reads SVG text into a drawing.
///
/// This is [`vectory_svg::parse`] followed by [`from_svg`], for callers that
/// have text rather than a document.
pub fn from_svg_str(text: &str) -> Result<(Drawing, Vec<crate::ledger::Loss>), VimError> {
    let document = SvgDocument::parse(text)?;
    from_svg(&document)
}

/// Writes a drawing as a canonical SVG document.
///
/// Metadata is emitted first, as `title` and `desc` elements, and then the
/// shapes in order. Only the style properties that differ from the parent are
/// written, so an inherited value stays inherited.
pub fn to_svg(drawing: &Drawing) -> SvgDocument {
    let mut root = SvgNode::new(SvgElementName::Svg);
    root.set_attribute(
        Attribute::Width,
        AttributeValue::Length(Length::user_units(drawing.width)),
    );
    root.set_attribute(
        Attribute::Height,
        AttributeValue::Length(Length::user_units(drawing.height)),
    );
    if let Some(view_box) = drawing.view_box {
        root.set_attribute(Attribute::ViewBox, AttributeValue::ViewBox(view_box));
    }
    for (key, value) in &drawing.metadata {
        let name = match key.as_str() {
            "title" => SvgElementName::Title,
            "desc" => SvgElementName::Desc,
            // No SVG element corresponds to any other key.
            _ => continue,
        };
        let mut node = SvgNode::new(name);
        node.text = Some(value.clone());
        root.push_child(node);
    }
    let parent = Style::default();
    for shape in &drawing.shapes {
        if let Some(node) = shape_node(shape, &parent) {
            root.push_child(node);
        }
    }
    SvgDocument::new(root)
}

/// Writes a drawing as canonical SVG text.
pub fn to_svg_string(drawing: &Drawing) -> String {
    to_svg(drawing).to_string()
}

/// Builds one element for a shape.
fn shape_node(shape: &Shape, parent_style: &Style) -> Option<SvgNode> {
    let geometry = shape.resolved_geometry();
    let mut node = SvgNode::new(SvgElementName::from_name(geometry.element_name()));
    match &geometry {
        Geometry::Path(commands) => {
            node.set_attribute(Attribute::D, AttributeValue::Path(commands.clone()));
        }
        Geometry::Rect {
            x,
            y,
            width,
            height,
            rx,
            ry,
        } => {
            set_length(&mut node, Attribute::X, *x);
            set_length(&mut node, Attribute::Y, *y);
            set_length(&mut node, Attribute::Width, *width);
            set_length(&mut node, Attribute::Height, *height);
            if *rx > 0.0 && *ry > 0.0 {
                set_length(&mut node, Attribute::Rx, *rx);
                set_length(&mut node, Attribute::Ry, *ry);
            }
        }
        Geometry::Circle { cx, cy, r } => {
            set_length(&mut node, Attribute::Cx, *cx);
            set_length(&mut node, Attribute::Cy, *cy);
            set_length(&mut node, Attribute::R, *r);
        }
        Geometry::Ellipse { cx, cy, rx, ry } => {
            set_length(&mut node, Attribute::Cx, *cx);
            set_length(&mut node, Attribute::Cy, *cy);
            set_length(&mut node, Attribute::Rx, *rx);
            set_length(&mut node, Attribute::Ry, *ry);
        }
        Geometry::Line { x1, y1, x2, y2 } => {
            set_length(&mut node, Attribute::X1, *x1);
            set_length(&mut node, Attribute::Y1, *y1);
            set_length(&mut node, Attribute::X2, *x2);
            set_length(&mut node, Attribute::Y2, *y2);
        }
        Geometry::Polyline(points) => {
            node.set_attribute(Attribute::Points, AttributeValue::Points(points.clone()));
        }
        Geometry::Polygon(points) => {
            node.set_attribute(Attribute::Points, AttributeValue::Points(points.clone()));
        }
        Geometry::Group(children) => {
            for child in children {
                if let Some(child_node) = shape_node(child, &shape.style) {
                    node.push_child(child_node);
                }
            }
        }
    }
    for (name, value) in shape.style.differences(parent_style) {
        if let Some(attribute) = Attribute::from_name(name, None) {
            node.set_attribute(attribute, AttributeValue::text(&value));
        }
    }
    Some(node)
}

/// Writes one user-unit length attribute.
fn set_length(node: &mut SvgNode, attribute: Attribute, value: f64) {
    node.set_attribute(attribute, AttributeValue::Length(Length::user_units(value)));
}

/// The conversion state: the source document, the resolved viewport, the ledger,
/// and the chain of references being resolved.
struct Converter<'d> {
    document: &'d SvgDocument,
    viewport: Viewport,
    ledger: Ledger,
    references: Vec<String>,
}

impl<'d> Converter<'d> {
    /// Converts one element into the shapes it draws.
    fn element_shapes(&mut self, node: &'d SvgNode, frame: &Frame, depth: usize) -> Vec<Shape> {
        match &node.name {
            SvgElementName::Title | SvgElementName::Desc => {
                self.ledger.push(
                    LossKind::UnsupportedElement,
                    node.name.to_string(),
                    "non-rendering metadata outside the document root is not carried",
                );
                Vec::new()
            }
            SvgElementName::Style => {
                self.ledger.push(
                    LossKind::UnsupportedElement,
                    "style",
                    "CSS is not modeled, so its declarations are not applied",
                );
                Vec::new()
            }
            SvgElementName::Defs | SvgElementName::Symbol => {
                self.report_definitions(node);
                Vec::new()
            }
            SvgElementName::Use => self.use_shapes(node, frame, depth),
            SvgElementName::G => vec![self.group_shape(node, frame, depth)],
            SvgElementName::Svg => {
                if node.attribute(Attribute::ViewBox).is_some() {
                    self.ledger.push(
                        LossKind::UnsupportedElement,
                        "svg",
                        "a nested viewport is treated as a group and its viewBox is not applied",
                    );
                }
                vec![self.group_shape(node, frame, depth)]
            }
            SvgElementName::Other(name) => {
                self.ledger.push(
                    LossKind::UnsupportedElement,
                    name.clone(),
                    format!("`{name}` is not part of the drawing model"),
                );
                Vec::new()
            }
            shape => match self.primitive_shape(node, frame, &shape.to_string()) {
                Some(primitive) => vec![primitive],
                None => Vec::new(),
            },
        }
    }

    /// Converts a container element into a group shape.
    fn group_shape(&mut self, node: &'d SvgNode, frame: &Frame, depth: usize) -> Shape {
        let style = self.style_of(node, &frame.style);
        let transform = frame.transform.multiply(self.local_transform(node));
        let inner = Frame {
            transform,
            style: style.clone(),
        };
        let mut children = Vec::new();
        for child in &node.children {
            children.extend(self.element_shapes(child, &inner, depth));
        }
        self.attribute_losses(node);
        Shape::new(Geometry::Group(children), style)
    }

    /// Reports an element tree the model keeps none of, one entry per element.
    ///
    /// A shape element has no children in the model, so anything nested inside
    /// one — a descriptive element, an animation, a foreign fragment — is
    /// dropped whole.
    fn report_element_tree(&mut self, node: &'d SvgNode) {
        self.ledger.push(
            LossKind::UnsupportedElement,
            node.name.to_string(),
            "content inside a shape element is not carried",
        );
        for child in &node.children {
            self.report_element_tree(child);
        }
    }

    /// Reports every unsupported definition inside a `defs` or `symbol`
    /// element, which is where paint servers and filters live.
    fn report_definitions(&mut self, node: &'d SvgNode) {
        let name = node.name.to_string();
        if element_support(&name).is_none() {
            self.ledger.push(
                LossKind::UnsupportedElement,
                name,
                "a definition the drawing model does not carry",
            );
            return;
        }
        for child in &node.children {
            self.report_definitions(child);
        }
    }

    /// Converts one shape element.
    fn primitive_shape(&mut self, node: &'d SvgNode, frame: &Frame, name: &str) -> Option<Shape> {
        if is_hidden(node) {
            self.ledger.push(
                LossKind::UnrenderableElement,
                name.to_string(),
                "`display` is `none`, so the element draws nothing",
            );
            return None;
        }
        let style = self.style_of(node, &frame.style);
        let local = self.geometry_of(node)?;
        let transform = frame.transform.multiply(self.local_transform(node));
        let geometry = local.transformed(transform);
        for child in &node.children {
            self.report_element_tree(child);
        }
        self.attribute_losses(node);
        Some(Shape {
            geometry,
            style,
            transform: Transform::identity(),
        })
    }

    /// Reads an element's geometry in its own coordinate system.
    fn geometry_of(&mut self, node: &'d SvgNode) -> Option<Geometry> {
        let element = node.name.to_string();
        let unrenderable = |converter: &mut Self, detail: &str| {
            converter.ledger.push(
                LossKind::UnrenderableElement,
                element.clone(),
                detail.to_string(),
            );
        };
        match node.name {
            SvgElementName::Path => {
                let commands = match node.attribute(Attribute::D) {
                    Some(AttributeValue::Path(commands)) => commands.clone(),
                    Some(AttributeValue::Empty) => Vec::new(),
                    _ => {
                        unrenderable(self, "`d` is missing, so there is nothing to draw");
                        return None;
                    }
                };
                Some(Geometry::Path(commands))
            }
            SvgElementName::Rect => {
                let x = self.dimension(node, Attribute::X, Reference::Width, 0.0, &element);
                let y = self.dimension(node, Attribute::Y, Reference::Height, 0.0, &element);
                let width = match self.optional_dimension(node, Attribute::Width, Reference::Width)
                {
                    Resolved::Value(value) if value >= 0.0 => value,
                    Resolved::Value(_) => {
                        unrenderable(self, "`width` is negative");
                        return None;
                    }
                    _ => {
                        unrenderable(self, "`width` is missing, so there is nothing to draw");
                        return None;
                    }
                };
                let height =
                    match self.optional_dimension(node, Attribute::Height, Reference::Height) {
                        Resolved::Value(value) if value >= 0.0 => value,
                        Resolved::Value(_) => {
                            unrenderable(self, "`height` is negative");
                            return None;
                        }
                        _ => {
                            unrenderable(self, "`height` is missing, so there is nothing to draw");
                            return None;
                        }
                    };
                let (rx, ry) = match (
                    self.optional_dimension(node, Attribute::Rx, Reference::Width),
                    self.optional_dimension(node, Attribute::Ry, Reference::Height),
                ) {
                    (Resolved::Value(rx), Resolved::Value(ry)) => (rx, ry),
                    (Resolved::Value(radius), _) | (_, Resolved::Value(radius)) => (radius, radius),
                    _ => (0.0, 0.0),
                };
                if rx < 0.0 || ry < 0.0 {
                    unrenderable(self, "a corner radius is negative");
                    return None;
                }
                Some(Geometry::Rect {
                    x,
                    y,
                    width,
                    height,
                    rx,
                    ry,
                })
            }
            SvgElementName::Circle => {
                let cx = self.dimension(node, Attribute::Cx, Reference::Width, 0.0, &element);
                let cy = self.dimension(node, Attribute::Cy, Reference::Height, 0.0, &element);
                let r = match self.optional_dimension(node, Attribute::R, Reference::Diagonal) {
                    Resolved::Value(value) if value >= 0.0 => value,
                    Resolved::Value(_) => {
                        unrenderable(self, "`r` is negative");
                        return None;
                    }
                    _ => {
                        unrenderable(self, "`r` is missing, so there is nothing to draw");
                        return None;
                    }
                };
                Some(Geometry::Circle { cx, cy, r })
            }
            SvgElementName::Ellipse => {
                let cx = self.dimension(node, Attribute::Cx, Reference::Width, 0.0, &element);
                let cy = self.dimension(node, Attribute::Cy, Reference::Height, 0.0, &element);
                let (rx, ry) = match (
                    self.optional_dimension(node, Attribute::Rx, Reference::Width),
                    self.optional_dimension(node, Attribute::Ry, Reference::Height),
                ) {
                    (Resolved::Value(rx), Resolved::Value(ry)) if rx >= 0.0 && ry >= 0.0 => {
                        (rx, ry)
                    }
                    _ => {
                        unrenderable(self, "`rx` and `ry` must both be present and not negative");
                        return None;
                    }
                };
                Some(Geometry::Ellipse { cx, cy, rx, ry })
            }
            SvgElementName::Line => {
                let x1 = self.dimension(node, Attribute::X1, Reference::Width, 0.0, &element);
                let y1 = self.dimension(node, Attribute::Y1, Reference::Height, 0.0, &element);
                let x2 = self.dimension(node, Attribute::X2, Reference::Width, 0.0, &element);
                let y2 = self.dimension(node, Attribute::Y2, Reference::Height, 0.0, &element);
                Some(Geometry::Line { x1, y1, x2, y2 })
            }
            SvgElementName::Polyline => {
                let points = self.points_of(node, &element)?;
                Some(Geometry::Polyline(points))
            }
            SvgElementName::Polygon => {
                let points = self.points_of(node, &element)?;
                Some(Geometry::Polygon(points))
            }
            _ => None,
        }
    }

    /// Reads a `points` attribute, which must be present and non-empty for the
    /// element to draw anything.
    fn points_of(&mut self, node: &'d SvgNode, element: &str) -> Option<Vec<Point>> {
        match node.attribute(Attribute::Points) {
            Some(AttributeValue::Points(points)) if !points.is_empty() => Some(points.clone()),
            _ => {
                self.ledger.push(
                    LossKind::UnrenderableElement,
                    element.to_string(),
                    "`points` is missing or empty, so there is nothing to draw",
                );
                None
            }
        }
    }

    /// Inlines a `use` element: the referenced element is drawn as if it were a
    /// child, at the offset the `use` gives, inheriting the `use` element's
    /// style.
    fn use_shapes(&mut self, node: &'d SvgNode, frame: &Frame, depth: usize) -> Vec<Shape> {
        let reference = node
            .attribute(Attribute::Href)
            .or_else(|| node.attribute(Attribute::XlinkHref))
            .map(std::string::ToString::to_string);
        let target_id = match reference
            .as_deref()
            .and_then(|text| text.trim().strip_prefix('#'))
        {
            Some(id) if !id.is_empty() => id.to_string(),
            _ => {
                self.ledger.push(
                    LossKind::UnresolvedReference,
                    "use".to_string(),
                    "the element carries no fragment reference",
                );
                return Vec::new();
            }
        };
        let missing = |converter: &mut Self, detail: &str| {
            converter.ledger.push(
                LossKind::UnresolvedReference,
                format!("use#{target_id}"),
                detail.to_string(),
            );
        };
        let target = match self.document.root.find_by_id(&target_id) {
            Some(target) => target,
            None => {
                missing(self, "no element in the document carries that id");
                return Vec::new();
            }
        };
        if self.references.contains(&target_id) {
            missing(self, "the reference chain is circular");
            return Vec::new();
        }
        if depth >= MAX_REFERENCE_DEPTH {
            missing(self, "the reference chain is nested too deeply");
            return Vec::new();
        }
        if matches!(target.name, SvgElementName::Defs | SvgElementName::Use) {
            missing(self, "the referenced element cannot be instantiated");
            return Vec::new();
        }
        let style = self.style_of(node, &frame.style);
        let x = self.dimension(node, Attribute::X, Reference::Width, 0.0, "use");
        let y = self.dimension(node, Attribute::Y, Reference::Height, 0.0, "use");
        let transform = frame
            .transform
            .multiply(self.local_transform(node))
            .multiply(Transform::translate(x, y));
        let inner = Frame { transform, style };
        self.references.push(target_id.clone());
        let shapes = match target.name {
            SvgElementName::Svg | SvgElementName::Symbol => {
                let group = self.group_shape(target, &inner, depth + 1);
                match group.geometry {
                    Geometry::Group(children) => children,
                    other => vec![Shape::new(other, group.style)],
                }
            }
            _ => self.element_shapes(target, &inner, depth + 1),
        };
        self.references.pop();
        self.attribute_losses(node);
        shapes
    }

    /// Resolves an element's presentation attributes on top of a parent style.
    fn style_of(&mut self, node: &SvgNode, parent: &Style) -> Style {
        let mut style = parent.clone();
        let element = node.name.to_string();
        for (attribute, value) in &node.attributes {
            let text = match value {
                AttributeValue::Text(text) => text.trim().to_string(),
                _ => continue,
            };
            if text.is_empty() || text.eq_ignore_ascii_case("inherit") {
                continue;
            }
            let rejected = |converter: &mut Self, detail: String| {
                converter.ledger.push(
                    LossKind::UnsupportedStyleValue,
                    format!("{element}@{attribute}"),
                    detail,
                );
            };
            match attribute {
                Attribute::Fill => match parse_paint(&text) {
                    Some(paint @ Paint::Uri(_)) => {
                        self.paint_definition_loss(&element, attribute.clone(), &paint);
                        style.fill = Some(paint);
                    }
                    Some(paint) => style.fill = Some(paint),
                    None => rejected(
                        self,
                        format!("`{text}` is not a paint the model understands"),
                    ),
                },
                Attribute::Stroke => match parse_paint(&text) {
                    Some(paint @ Paint::Uri(_)) => {
                        self.paint_definition_loss(&element, attribute.clone(), &paint);
                        style.stroke = Some(paint);
                    }
                    Some(paint) => style.stroke = Some(paint),
                    None => rejected(
                        self,
                        format!("`{text}` is not a paint the model understands"),
                    ),
                },
                Attribute::StrokeWidth => match self.unit_length(&text) {
                    Resolved::Value(value) => style.stroke_width = value,
                    Resolved::Unresolved => self.ledger.push(
                        LossKind::UnresolvableUnit,
                        format!("{element}@{attribute}"),
                        format!("`{text}` has no fixed size in user units, so 1 was used"),
                    ),
                    Resolved::Absent => rejected(
                        self,
                        format!("`{text}` is not a length the model understands"),
                    ),
                },
                Attribute::StrokeLinecap => match Linecap::parse(&text) {
                    Some(linecap) => style.stroke_linecap = linecap,
                    None => rejected(self, format!("`{text}` is not a line cap")),
                },
                Attribute::StrokeLinejoin => match Linejoin::parse(&text) {
                    Some(linejoin) => style.stroke_linejoin = linejoin,
                    None => rejected(self, format!("`{text}` is not a line join")),
                },
                Attribute::FillRule => match FillRule::parse(&text) {
                    Some(rule) => style.fill_rule = rule,
                    None => rejected(self, format!("`{text}` is not a fill rule")),
                },
                Attribute::Opacity => match parse_alpha(&text) {
                    Some(alpha) => style.opacity = alpha,
                    None => rejected(self, format!("`{text}` is not an opacity")),
                },
                Attribute::FillOpacity => match parse_alpha(&text) {
                    Some(alpha) => style.fill_opacity = alpha,
                    None => rejected(self, format!("`{text}` is not an opacity")),
                },
                Attribute::StrokeOpacity => match parse_alpha(&text) {
                    Some(alpha) => style.stroke_opacity = alpha,
                    None => rejected(self, format!("`{text}` is not an opacity")),
                },
                _ => {}
            }
        }
        style
    }

    /// Records that a paint names a paint server the model keeps only as a
    /// reference: the reference survives in [`Paint::Uri`], the definition does
    /// not, so the drawing cannot show what the source showed.
    fn paint_definition_loss(&mut self, element: &str, attribute: Attribute, paint: &Paint) {
        self.ledger.push(
            LossKind::UnsupportedPaintDefinition,
            format!("{element}@{attribute}"),
            match paint {
                Paint::Uri(reference) => {
                    format!("`url({reference})` names a paint server that is not modeled")
                }
                _ => "the paint names a paint server that is not modeled".to_string(),
            },
        );
    }

    /// Records the attributes the model does not read.
    fn attribute_losses(&mut self, node: &SvgNode) {
        let element = node.name.to_string();
        for (attribute, _) in &node.attributes {
            let name = attribute.to_string();
            if attribute_support(&element, &name).is_none() {
                self.ledger.push(
                    LossKind::UnsupportedAttribute,
                    format!("{element}@{name}"),
                    "the drawing model does not carry this attribute",
                );
            }
        }
    }

    /// Reads one length-valued attribute, falling back to `default`.
    fn dimension(
        &mut self,
        node: &SvgNode,
        attribute: Attribute,
        reference: Reference,
        default: f64,
        element: &str,
    ) -> f64 {
        match self.optional_dimension(node, attribute.clone(), reference) {
            Resolved::Value(value) => value,
            Resolved::Absent => default,
            Resolved::Unresolved => {
                self.ledger.push(
                    LossKind::UnresolvableUnit,
                    format!("{element}@{attribute}"),
                    format!(
                        "`{}` has no fixed size in user units, so {default} was used",
                        attribute
                    ),
                );
                default
            }
        }
    }

    /// Reads one length-valued attribute without a default.
    fn optional_dimension(
        &mut self,
        node: &SvgNode,
        attribute: Attribute,
        reference: Reference,
    ) -> Resolved {
        let length = match node.attribute(attribute) {
            Some(AttributeValue::Length(length)) => *length,
            _ => return Resolved::Absent,
        };
        if let Some(scale) = length.unit.user_units() {
            return Resolved::Value(length.value * scale);
        }
        if length.unit == Unit::Percent {
            return Resolved::Value(self.viewport.reference(reference) * length.value / 100.0);
        }
        Resolved::Unresolved
    }

    /// Reads a length written in a style property, which has no attribute to
    /// read from and resolves percentages against the viewport.
    fn unit_length(&self, text: &str) -> Resolved {
        let length = match parse_length(text) {
            Some(length) => length,
            None => return Resolved::Absent,
        };
        if let Some(scale) = length.unit.user_units() {
            return Resolved::Value(length.value * scale);
        }
        if length.unit == Unit::Percent {
            return Resolved::Value(
                self.viewport.reference(Reference::Diagonal) * length.value / 100.0,
            );
        }
        Resolved::Unresolved
    }

    /// The transform list an element declares, on its own.
    fn local_transform(&self, node: &SvgNode) -> Transform {
        match node.attribute(Attribute::Transform) {
            Some(AttributeValue::TransformList(ops)) => compose(ops),
            _ => Transform::identity(),
        }
    }
}

/// Returns `true` when the element carries `display="none"`.
fn is_hidden(node: &SvgNode) -> bool {
    match node.attribute(Attribute::Display) {
        Some(AttributeValue::Text(text)) => text.trim().eq_ignore_ascii_case("none"),
        _ => false,
    }
}

/// Reads a document's `viewBox`.
fn read_view_box(root: &SvgNode) -> Option<ViewBox> {
    match root.attribute(Attribute::ViewBox) {
        Some(AttributeValue::ViewBox(view_box)) => Some(*view_box),
        _ => None,
    }
}

/// Reads the `title` and `desc` children of the document root.
fn read_metadata(root: &SvgNode) -> Vec<(String, String)> {
    let mut metadata = Vec::new();
    for child in &root.children {
        let key = match child.name {
            SvgElementName::Title => "title",
            SvgElementName::Desc => "desc",
            _ => continue,
        };
        metadata.push((key.to_string(), child.text.clone().unwrap_or_default()));
    }
    metadata
}

/// Resolves the size of the viewport a document establishes.
///
/// A `width` or `height` that is absent falls back to the corresponding
/// `viewBox` dimension, and a percentage resolves against the `viewBox` too,
/// which is the practical stand-in for the outer viewport a standalone document
/// does not have.
fn viewport_of(root: &SvgNode, view_box: Option<ViewBox>) -> Result<Viewport, VimError> {
    let width = dimension_of(root, Attribute::Width, view_box.map(|view| view.width))?;
    let height = dimension_of(root, Attribute::Height, view_box.map(|view| view.height))?;
    match (width, height) {
        (Some(width), Some(height)) => Ok(Viewport { width, height }),
        _ => Err(VimError::MissingViewport),
    }
}

/// Resolves one root dimension.
fn dimension_of(
    root: &SvgNode,
    attribute: Attribute,
    fallback: Option<f64>,
) -> Result<Option<f64>, VimError> {
    let length = match root.attribute(attribute.clone()) {
        Some(AttributeValue::Length(length)) => *length,
        _ => return Ok(fallback),
    };
    if let Some(scale) = length.unit.user_units() {
        return Ok(Some(length.value * scale));
    }
    if length.unit == Unit::Percent {
        return match fallback {
            Some(base) => Ok(Some(base * length.value / 100.0)),
            None => Err(VimError::UnresolvablePercentage {
                attribute: attribute.to_string(),
            }),
        };
    }
    Ok(fallback)
}

/// Parses a paint value: a color, `none`, `currentColor`, or a `url()`
/// reference with an optional fallback.
///
/// A fallback after a reference is consumed and ignored, because the model keeps
/// the reference rather than a substitute for it.
fn parse_paint(text: &str) -> Option<Paint> {
    let trimmed = text.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Some(Paint::None);
    }
    if trimmed.eq_ignore_ascii_case("currentColor") {
        return Some(Paint::CurrentColor);
    }
    let lower = trimmed.to_ascii_lowercase();
    if let Some(body) = lower.strip_prefix("url(") {
        let end = body.find(')')?;
        let reference = body[..end]
            .trim()
            .trim_matches(|character| character == '"' || character == '\'');
        if reference.is_empty() {
            return None;
        }
        return Some(Paint::Uri(reference.to_string()));
    }
    parse_color(trimmed).map(Paint::Color)
}

/// Parses an opacity: a number in `0..=1` or a percentage, clamped.
fn parse_alpha(text: &str) -> Option<f64> {
    let value = match text.strip_suffix('%') {
        Some(percent) => percent.trim().parse::<f64>().ok()? / 100.0,
        None => text.parse::<f64>().ok()?,
    };
    if !value.is_finite() {
        return None;
    }
    Some(value.clamp(0.0, 1.0))
}
