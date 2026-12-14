//! The typed SVG document model.
//!
//! [`SvgDocument`] holds one [`SvgNode`] tree. Every node carries a typed
//! [`SvgElementName`], an ordered attribute list of
//! [`Attribute`] and [`AttributeValue`] pairs, child nodes, and its own text.
//! It is a model of SVG structure and geometry, not a generic XML DOM: element
//! names and the geometry-bearing attributes are typed, and unknown elements
//! are preserved as [`SvgElementName::Other`].

use std::fmt;

use crate::error::SvgError;
use crate::number::{self, Length};
use crate::path::{parse_path_data, PathCommand};
use crate::transform::{parse_transform_list, TransformOp};

/// The namespace URI of the `xlink` prefix.
pub const XLINK_NAMESPACE: &str = "http://www.w3.org/1999/xlink";

/// The namespace URI SVG shares with XML itself.
pub const XML_NAMESPACE: &str = "http://www.w3.org/XML/1998/namespace";

/// The SVG namespace URI.
pub const SVG_NAMESPACE: &str = "http://www.w3.org/2000/svg";

/// An element name.
///
/// The fifteen elements the model reasons about are named variants; anything
/// else, including gradients, filters, animation elements, and foreign
/// vocabulary, is [`SvgElementName::Other`] carrying its local name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SvgElementName {
    /// `svg`, the outermost element of a document or a nested viewport.
    Svg,
    /// `g`, a grouping container.
    G,
    /// `path`, an arbitrary shape described by path data.
    Path,
    /// `rect`, an axis-aligned rectangle.
    Rect,
    /// `circle`, a circle.
    Circle,
    /// `ellipse`, an axis-aligned ellipse.
    Ellipse,
    /// `line`, a straight line between two points.
    Line,
    /// `polyline`, an open sequence of connected lines.
    Polyline,
    /// `polygon`, a closed sequence of connected lines.
    Polygon,
    /// `defs`, a container of definitions that render nothing by themselves.
    Defs,
    /// `use`, a reference to another element.
    Use,
    /// `symbol`, a reusable template with its own viewport.
    Symbol,
    /// `style`, a block of CSS.
    Style,
    /// `title`, the accessible title of its parent.
    Title,
    /// `desc`, the accessible description of its parent.
    Desc,
    /// Any element outside the typed set, with its local name.
    Other(String),
}

impl SvgElementName {
    /// Every typed element name, in the order the enum declares them.
    pub const TYPED: [&'static str; 15] = [
        "svg", "g", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "defs",
        "use", "symbol", "style", "title", "desc",
    ];

    /// The names of the seven elements that draw a shape.
    pub const SHAPES: [&'static str; 7] = [
        "path", "rect", "circle", "ellipse", "line", "polyline", "polygon",
    ];

    /// Maps a local name to an element name.
    pub fn from_name(name: &str) -> Self {
        match name {
            "svg" => Self::Svg,
            "g" => Self::G,
            "path" => Self::Path,
            "rect" => Self::Rect,
            "circle" => Self::Circle,
            "ellipse" => Self::Ellipse,
            "line" => Self::Line,
            "polyline" => Self::Polyline,
            "polygon" => Self::Polygon,
            "defs" => Self::Defs,
            "use" => Self::Use,
            "symbol" => Self::Symbol,
            "style" => Self::Style,
            "title" => Self::Title,
            "desc" => Self::Desc,
            other => Self::Other(other.to_string()),
        }
    }

    /// The element's name as it is written in XML.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Svg => "svg",
            Self::G => "g",
            Self::Path => "path",
            Self::Rect => "rect",
            Self::Circle => "circle",
            Self::Ellipse => "ellipse",
            Self::Line => "line",
            Self::Polyline => "polyline",
            Self::Polygon => "polygon",
            Self::Defs => "defs",
            Self::Use => "use",
            Self::Symbol => "symbol",
            Self::Style => "style",
            Self::Title => "title",
            Self::Desc => "desc",
            Self::Other(name) => name,
        }
    }

    /// Returns `true` when the element is one of the typed names, that is, when
    /// it is not [`SvgElementName::Other`].
    pub fn is_typed(&self) -> bool {
        !matches!(self, Self::Other(_))
    }

    /// Returns `true` for the seven elements that draw a shape.
    pub fn is_shape(&self) -> bool {
        matches!(
            self,
            Self::Path
                | Self::Rect
                | Self::Circle
                | Self::Ellipse
                | Self::Line
                | Self::Polyline
                | Self::Polygon
        )
    }
}

impl fmt::Display for SvgElementName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An attribute name.
///
/// Geometry, paint, and structural attributes are named variants; anything else
/// is [`Attribute::Other`] carrying its name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Attribute {
    /// `id`, an element's identifier.
    Id,
    /// `class`, a space-separated list of class names.
    Class,
    /// `style`, inline CSS declarations.
    Style,
    /// `transform`, a transform list.
    Transform,
    /// `xml:space`, whitespace handling.
    XmlSpace,
    /// `xml:lang`, the language of the element and its descendants.
    XmlLang,
    /// `x`, a horizontal coordinate or offset.
    X,
    /// `y`, a vertical coordinate or offset.
    Y,
    /// `dx`, a horizontal shift, used by `text` and `tspan`.
    Dx,
    /// `dy`, a vertical shift, used by `text` and `tspan`.
    Dy,
    /// `width`, a horizontal size.
    Width,
    /// `height`, a vertical size.
    Height,
    /// `rx`, a horizontal corner or ellipse radius.
    Rx,
    /// `ry`, a vertical corner or ellipse radius.
    Ry,
    /// `cx`, a horizontal center.
    Cx,
    /// `cy`, a vertical center.
    Cy,
    /// `r`, a circle radius.
    R,
    /// `x1`, the first end's horizontal coordinate of a line.
    X1,
    /// `y1`, the first end's vertical coordinate of a line.
    Y1,
    /// `x2`, the second end's horizontal coordinate of a line.
    X2,
    /// `y2`, the second end's vertical coordinate of a line.
    Y2,
    /// `d`, path data.
    D,
    /// `points`, the coordinate list of a polyline or polygon.
    Points,
    /// `viewBox`, the user space a viewport maps.
    ViewBox,
    /// `preserveAspectRatio`, how a viewBox is fitted to a viewport.
    PreserveAspectRatio,
    /// `href`, a reference, as SVG 2 writes it.
    Href,
    /// `xlink:href`, a reference, as SVG 1.1 writes it.
    XlinkHref,
    /// `fill`, the paint used to fill a shape.
    Fill,
    /// `fill-opacity`, the opacity of the fill.
    FillOpacity,
    /// `fill-rule`, how self-intersections are filled.
    FillRule,
    /// `stroke`, the paint used to outline a shape.
    Stroke,
    /// `stroke-width`, the outline's width.
    StrokeWidth,
    /// `stroke-opacity`, the opacity of the stroke.
    StrokeOpacity,
    /// `stroke-linecap`, the shape of open subpath ends.
    StrokeLinecap,
    /// `stroke-linejoin`, the shape of corners.
    StrokeLinejoin,
    /// `stroke-dasharray`, the dash pattern.
    StrokeDasharray,
    /// `stroke-dashoffset`, the dash pattern's phase.
    StrokeDashoffset,
    /// `stroke-miterlimit`, when a miter join becomes a bevel.
    StrokeMiterlimit,
    /// `opacity`, the group opacity.
    Opacity,
    /// `display`, whether the element is rendered at all.
    Display,
    /// `visibility`, whether the element is visible.
    Visibility,
    /// `color`, the current color.
    Color,
    /// `gradientUnits`, the coordinate system of a gradient.
    GradientUnits,
    /// `gradientTransform`, a gradient's transform list.
    GradientTransform,
    /// `spreadMethod`, what happens outside a gradient's range.
    SpreadMethod,
    /// `offset`, where a gradient stop sits.
    Offset,
    /// `stop-color`, a gradient stop's color.
    StopColor,
    /// `stop-opacity`, a gradient stop's opacity.
    StopOpacity,
    /// Any attribute outside the typed set, with its name.
    Other(String),
}

impl Attribute {
    /// Maps a name in an optional namespace to an attribute.
    ///
    /// The `xlink` and XML namespaces are recognized; every other namespace
    /// yields `None`. The parser preserves those attributes as [`Attribute::Other`]
    /// with a qualified name and records their bindings in [`SvgNode::namespaces`].
    pub fn from_name(name: &str, namespace: Option<&str>) -> Option<Self> {
        match namespace {
            Some(XLINK_NAMESPACE) => match name {
                "href" => Some(Self::XlinkHref),
                other => Some(Self::Other(format!("xlink:{other}"))),
            },
            Some(XML_NAMESPACE) => match name {
                "space" => Some(Self::XmlSpace),
                "lang" => Some(Self::XmlLang),
                other => Some(Self::Other(format!("xml:{other}"))),
            },
            Some(_) => None,
            None => match name {
                "id" => Some(Self::Id),
                "class" => Some(Self::Class),
                "style" => Some(Self::Style),
                "transform" => Some(Self::Transform),
                "x" => Some(Self::X),
                "y" => Some(Self::Y),
                "dx" => Some(Self::Dx),
                "dy" => Some(Self::Dy),
                "width" => Some(Self::Width),
                "height" => Some(Self::Height),
                "rx" => Some(Self::Rx),
                "ry" => Some(Self::Ry),
                "cx" => Some(Self::Cx),
                "cy" => Some(Self::Cy),
                "r" => Some(Self::R),
                "x1" => Some(Self::X1),
                "y1" => Some(Self::Y1),
                "x2" => Some(Self::X2),
                "y2" => Some(Self::Y2),
                "d" => Some(Self::D),
                "points" => Some(Self::Points),
                "viewBox" => Some(Self::ViewBox),
                "preserveAspectRatio" => Some(Self::PreserveAspectRatio),
                "href" => Some(Self::Href),
                "fill" => Some(Self::Fill),
                "fill-opacity" => Some(Self::FillOpacity),
                "fill-rule" => Some(Self::FillRule),
                "stroke" => Some(Self::Stroke),
                "stroke-width" => Some(Self::StrokeWidth),
                "stroke-opacity" => Some(Self::StrokeOpacity),
                "stroke-linecap" => Some(Self::StrokeLinecap),
                "stroke-linejoin" => Some(Self::StrokeLinejoin),
                "stroke-dasharray" => Some(Self::StrokeDasharray),
                "stroke-dashoffset" => Some(Self::StrokeDashoffset),
                "stroke-miterlimit" => Some(Self::StrokeMiterlimit),
                "opacity" => Some(Self::Opacity),
                "display" => Some(Self::Display),
                "visibility" => Some(Self::Visibility),
                "color" => Some(Self::Color),
                "gradientUnits" => Some(Self::GradientUnits),
                "gradientTransform" => Some(Self::GradientTransform),
                "spreadMethod" => Some(Self::SpreadMethod),
                "offset" => Some(Self::Offset),
                "stop-color" => Some(Self::StopColor),
                "stop-opacity" => Some(Self::StopOpacity),
                other => Some(Self::Other(other.to_string())),
            },
        }
    }

    /// The attribute's name as it is written in XML.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Id => "id",
            Self::Class => "class",
            Self::Style => "style",
            Self::Transform => "transform",
            Self::XmlSpace => "xml:space",
            Self::XmlLang => "xml:lang",
            Self::X => "x",
            Self::Y => "y",
            Self::Dx => "dx",
            Self::Dy => "dy",
            Self::Width => "width",
            Self::Height => "height",
            Self::Rx => "rx",
            Self::Ry => "ry",
            Self::Cx => "cx",
            Self::Cy => "cy",
            Self::R => "r",
            Self::X1 => "x1",
            Self::Y1 => "y1",
            Self::X2 => "x2",
            Self::Y2 => "y2",
            Self::D => "d",
            Self::Points => "points",
            Self::ViewBox => "viewBox",
            Self::PreserveAspectRatio => "preserveAspectRatio",
            Self::Href => "href",
            Self::XlinkHref => "xlink:href",
            Self::Fill => "fill",
            Self::FillOpacity => "fill-opacity",
            Self::FillRule => "fill-rule",
            Self::Stroke => "stroke",
            Self::StrokeWidth => "stroke-width",
            Self::StrokeOpacity => "stroke-opacity",
            Self::StrokeLinecap => "stroke-linecap",
            Self::StrokeLinejoin => "stroke-linejoin",
            Self::StrokeDasharray => "stroke-dasharray",
            Self::StrokeDashoffset => "stroke-dashoffset",
            Self::StrokeMiterlimit => "stroke-miterlimit",
            Self::Opacity => "opacity",
            Self::Display => "display",
            Self::Visibility => "visibility",
            Self::Color => "color",
            Self::GradientUnits => "gradientUnits",
            Self::GradientTransform => "gradientTransform",
            Self::SpreadMethod => "spreadMethod",
            Self::Offset => "offset",
            Self::StopColor => "stop-color",
            Self::StopOpacity => "stop-opacity",
            Self::Other(name) => name,
        }
    }

    /// Returns `true` for the attributes the parser types, that is, the ones
    /// that carry geometry.
    pub fn is_geometry(&self) -> bool {
        matches!(
            self,
            Self::D
                | Self::Points
                | Self::ViewBox
                | Self::Transform
                | Self::X
                | Self::Y
                | Self::Dx
                | Self::Dy
                | Self::Width
                | Self::Height
                | Self::Cx
                | Self::Cy
                | Self::R
                | Self::Rx
                | Self::Ry
                | Self::X1
                | Self::Y1
                | Self::X2
                | Self::Y2
        )
    }
}

impl fmt::Display for Attribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The rectangle of user space a viewport maps, as `viewBox` describes it.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ViewBox {
    /// Smallest x coordinate of the rectangle.
    pub min_x: f64,
    /// Smallest y coordinate of the rectangle.
    pub min_y: f64,
    /// Width of the rectangle.
    pub width: f64,
    /// Height of the rectangle.
    pub height: f64,
}

impl fmt::Display for ViewBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {} {} {}",
            number::format_number(self.min_x),
            number::format_number(self.min_y),
            number::format_number(self.width),
            number::format_number(self.height)
        )
    }
}

/// An attribute value.
///
/// Geometry-bearing attributes are parsed into typed values when the document
/// is read, and every other attribute keeps its text. A value that is present
/// but empty is [`AttributeValue::Empty`], which for a typed attribute means the
/// same as an absent attribute.
#[derive(Debug, Clone, PartialEq)]
pub enum AttributeValue {
    /// The attribute is present with an empty value.
    Empty,
    /// Raw text, for attributes the model does not interpret.
    Text(String),
    /// A length with an optional unit.
    Length(Length),
    /// Path data, resolved to absolute coordinates.
    Path(Vec<PathCommand>),
    /// The coordinate list of a `polyline` or `polygon`.
    Points(Vec<crate::geom::Point>),
    /// A `viewBox` rectangle.
    ViewBox(ViewBox),
    /// A transform list.
    TransformList(Vec<TransformOp>),
}

impl AttributeValue {
    /// Parses an attribute value, typing the geometry-bearing attributes.
    ///
    /// Path data, transform lists, `points`, `viewBox`, and length-valued
    /// attributes are validated here, so a document that parsed successfully
    /// carries well-formed geometry throughout.
    pub fn parse(attribute: &Attribute, text: &str) -> Result<Self, SvgError> {
        match attribute {
            Attribute::D => {
                let commands = parse_path_data(text).map_err(SvgError::Path)?;
                Ok(Self::Path(commands))
            }
            Attribute::Points => Self::parse_points(attribute.clone(), text),
            Attribute::ViewBox => Self::parse_view_box(attribute.clone(), text),
            Attribute::Transform => {
                let ops = parse_transform_list(text).map_err(SvgError::Transform)?;
                Ok(Self::TransformList(ops))
            }
            Attribute::X
            | Attribute::Y
            | Attribute::Dx
            | Attribute::Dy
            | Attribute::Width
            | Attribute::Height
            | Attribute::Rx
            | Attribute::Ry
            | Attribute::Cx
            | Attribute::Cy
            | Attribute::R
            | Attribute::X1
            | Attribute::Y1
            | Attribute::X2
            | Attribute::Y2 => Self::parse_length(attribute.clone(), text),
            _ => Ok(Self::text(text)),
        }
    }

    /// Builds an uninterpreted value from text.
    pub fn text(text: &str) -> Self {
        if text.is_empty() {
            Self::Empty
        } else {
            Self::Text(text.to_string())
        }
    }

    /// Returns `true` when the value carries no information.
    pub fn is_empty(&self) -> bool {
        match self {
            Self::Empty => true,
            Self::Text(text) => text.is_empty(),
            Self::Path(commands) => commands.is_empty(),
            Self::Points(points) => points.is_empty(),
            Self::TransformList(ops) => ops.is_empty(),
            Self::Length(_) | Self::ViewBox(_) => false,
        }
    }

    /// Parses a length-valued attribute.
    fn parse_length(attribute: Attribute, text: &str) -> Result<Self, SvgError> {
        if text.bytes().all(number::is_whitespace) {
            return Ok(Self::Empty);
        }
        let bytes = text.as_bytes();
        match number::length(bytes, 0) {
            Ok((length, position)) => {
                let trailing = bytes[position..]
                    .iter()
                    .take_while(|byte| number::is_whitespace(**byte))
                    .count();
                if position + trailing == bytes.len() {
                    Ok(Self::Length(length))
                } else {
                    Err(SvgError::Numeric {
                        attribute,
                        value: text.to_string(),
                        offset: position + trailing,
                    })
                }
            }
            Err((_, offset)) => Err(SvgError::Numeric {
                attribute,
                value: text.to_string(),
                offset,
            }),
        }
    }

    /// Parses a `points` attribute, which must hold coordinate pairs.
    fn parse_points(attribute: Attribute, text: &str) -> Result<Self, SvgError> {
        let bytes = text.as_bytes();
        let mut position = number::skip_whitespace(bytes, 0);
        let mut points = Vec::new();
        while position < bytes.len() {
            let x = match number::number(bytes, position) {
                Ok((value, after)) => {
                    position = number::skip_separator(bytes, after);
                    value
                }
                Err((_, offset)) => {
                    return Err(SvgError::Numeric {
                        attribute,
                        value: text.to_string(),
                        offset,
                    })
                }
            };
            position = number::skip_separator(bytes, position);
            let y = match number::number(bytes, position) {
                Ok((value, after)) => {
                    position = after;
                    value
                }
                Err((_, offset)) => {
                    return Err(SvgError::Numeric {
                        attribute,
                        value: text.to_string(),
                        offset,
                    })
                }
            };
            points.push(crate::geom::Point::new(x, y));
            position = number::skip_separator(bytes, position);
        }
        Ok(Self::Points(points))
    }

    /// Parses a `viewBox` attribute: four numbers, of which the last two must
    /// not be negative.
    fn parse_view_box(attribute: Attribute, text: &str) -> Result<Self, SvgError> {
        if text.bytes().all(number::is_whitespace) {
            return Ok(Self::Empty);
        }
        let bytes = text.as_bytes();
        let mut position = number::skip_whitespace(bytes, 0);
        let mut values = [0.0_f64; 4];
        for value in &mut values {
            match number::number(bytes, position) {
                Ok((scanned, after)) => {
                    *value = scanned;
                    position = number::skip_separator(bytes, after);
                }
                Err((_, offset)) => {
                    return Err(SvgError::Numeric {
                        attribute,
                        value: text.to_string(),
                        offset,
                    })
                }
            }
        }
        if position < bytes.len() {
            return Err(SvgError::Numeric {
                attribute,
                value: text.to_string(),
                offset: position,
            });
        }
        if values[2] < 0.0 || values[3] < 0.0 {
            return Err(SvgError::Numeric {
                attribute,
                value: text.to_string(),
                offset: 0,
            });
        }
        Ok(Self::ViewBox(ViewBox {
            min_x: values[0],
            min_y: values[1],
            width: values[2],
            height: values[3],
        }))
    }
}

impl fmt::Display for AttributeValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => Ok(()),
            Self::Text(text) => f.write_str(text),
            Self::Length(length) => write!(f, "{length}"),
            Self::Path(commands) => f.write_str(&crate::path::format_path_commands(commands)),
            Self::Points(points) => {
                let mut first = true;
                for point in points {
                    if !first {
                        f.write_str(" ")?;
                    }
                    first = false;
                    write!(
                        f,
                        "{},{}",
                        number::format_number(point.x),
                        number::format_number(point.y)
                    )?;
                }
                Ok(())
            }
            Self::ViewBox(view_box) => write!(f, "{view_box}"),
            Self::TransformList(ops) => f.write_str(&crate::transform::format_transform_ops(ops)),
        }
    }
}

/// One element of an SVG document.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgNode {
    /// The element's name.
    pub name: SvgElementName,
    /// The element's attributes, in source order.
    pub attributes: Vec<(Attribute, AttributeValue)>,
    /// Prefix/URI bindings needed by this node's unknown namespaced attributes,
    /// in first-use order. Inherited bindings are copied onto the node that uses
    /// them; unused declarations and the implicit XML binding are not retained.
    /// The `xlink` prefix is reserved for the canonical XLink namespace.
    pub namespaces: Vec<(String, String)>,
    /// The element's child elements, in source order.
    pub children: Vec<SvgNode>,
    /// The element's own text, with leading and trailing whitespace removed.
    ///
    /// XML whitespace-only text between elements is discarded, so indentation
    /// never reaches the model.
    pub text: Option<String>,
}

impl SvgNode {
    /// Builds an element without attributes, children, or text.
    pub fn new(name: SvgElementName) -> Self {
        Self {
            name,
            attributes: Vec::new(),
            namespaces: Vec::new(),
            children: Vec::new(),
            text: None,
        }
    }

    /// Builds an element with one attribute.
    pub fn with_attribute(
        name: SvgElementName,
        attribute: Attribute,
        value: AttributeValue,
    ) -> Self {
        let mut node = Self::new(name);
        node.set_attribute(attribute, value);
        node
    }

    /// Sets an attribute, replacing any earlier value of the same name and
    /// keeping its position.
    pub fn set_attribute(&mut self, attribute: Attribute, value: AttributeValue) {
        match self
            .attributes
            .iter_mut()
            .find(|(existing, _)| *existing == attribute)
        {
            Some((_, existing)) => *existing = value,
            None => self.attributes.push((attribute, value)),
        }
    }

    /// Appends a child element.
    pub fn push_child(&mut self, child: SvgNode) {
        self.children.push(child);
    }

    /// Looks an attribute up.
    pub fn attribute(&self, attribute: Attribute) -> Option<&AttributeValue> {
        self.attributes
            .iter()
            .find(|(existing, _)| *existing == attribute)
            .map(|(_, value)| value)
    }

    /// Looks an attribute up and returns its value formatted as text.
    pub fn attribute_text(&self, attribute: Attribute) -> Option<String> {
        self.attribute(attribute)
            .map(std::string::ToString::to_string)
    }

    /// The element's `id`, if it has one.
    pub fn id(&self) -> Option<&str> {
        match self.attribute(Attribute::Id) {
            Some(AttributeValue::Text(id)) => Some(id.as_str()),
            _ => None,
        }
    }

    /// Iterates over the element and every descendant, in document order.
    pub fn descendants(&self) -> Descendants<'_> {
        Descendants { stack: vec![self] }
    }

    /// Finds the first element in the subtree carrying the given `id`.
    pub fn find_by_id(&self, id: &str) -> Option<&SvgNode> {
        self.descendants().find(|node| node.id() == Some(id))
    }

    /// Iterates over the child elements with the given name.
    pub fn children_named<'a>(
        &'a self,
        name: &'a SvgElementName,
    ) -> impl Iterator<Item = &'a SvgNode> {
        self.children
            .iter()
            .filter(move |child| child.name == *name)
    }
}

/// Iterator over a node and its descendants, in document order.
pub struct Descendants<'a> {
    stack: Vec<&'a SvgNode>,
}

impl<'a> Iterator for Descendants<'a> {
    type Item = &'a SvgNode;

    fn next(&mut self) -> Option<Self::Item> {
        let node = self.stack.pop()?;
        for child in node.children.iter().rev() {
            self.stack.push(child);
        }
        Some(node)
    }
}

/// An SVG document.
#[derive(Debug, Clone, PartialEq)]
pub struct SvgDocument {
    /// The document's root element, an `svg` element for anything that parsed
    /// from text.
    pub root: SvgNode,
}

impl SvgDocument {
    /// Builds a document around a root element.
    pub const fn new(root: SvgNode) -> Self {
        Self { root }
    }

    /// Parses SVG text.
    ///
    /// This is the same as [`crate::parse::parse`]; it is repeated here so that
    /// the type a caller already holds offers the whole lifecycle.
    pub fn parse(text: &str) -> Result<Self, SvgError> {
        crate::parse::parse(text)
    }

    /// Serializes the document to canonical SVG text.
    ///
    /// This is [`fmt::Display`], so `document.to_string()` gives the same bytes.
    pub fn to_svg_string(&self) -> String {
        self.to_string()
    }
}
