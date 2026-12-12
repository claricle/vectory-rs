//! What the Vector Image Model can carry.
//!
//! The tables here are the single authority on coverage: [`element_support`]
//! and [`attribute_support`] say whether the model represents an element or an
//! attribute fully, partly, or not at all. The SVG transformer consults them
//! instead of holding its own list, so a change here is a change everywhere.
//!
//! `Support::None` is what makes an entry appear in the loss ledger, and
//! `Support::Partial` is what makes an entry appear when the part the model
//! keeps is not the whole meaning.

use std::collections::BTreeSet;

/// How much of something the model represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Support {
    /// The model represents all of it.
    Full,
    /// The model keeps part of it; the rest is reported as a loss.
    Partial,
    /// The model keeps none of it, and reports it as a loss.
    None,
}

impl Support {
    /// Returns `true` when the model keeps nothing.
    pub fn is_none(self) -> bool {
        self == Self::None
    }
}

/// The kinds of geometry the model holds.
pub const GEOMETRY_KINDS: &[&str] = &[
    "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "group",
];

/// The style properties the model holds.
pub const STYLE_PROPERTIES: &[&str] = &[
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "opacity",
];

/// The names of every element the model has an opinion about.
pub fn known_elements() -> BTreeSet<&'static str> {
    [
        "svg",
        "g",
        "path",
        "rect",
        "circle",
        "ellipse",
        "line",
        "polyline",
        "polygon",
        "defs",
        "use",
        "symbol",
        "style",
        "title",
        "desc",
        "text",
        "tspan",
        "foreignObject",
        "linearGradient",
        "radialGradient",
        "pattern",
        "marker",
        "clipPath",
        "mask",
        "filter",
        "image",
        "a",
        "switch",
        "animate",
        "animateTransform",
        "set",
    ]
    .into_iter()
    .collect()
}

/// How much of an element the model represents.
///
/// Elements outside [`known_elements`] are reported as [`Support::None`] too:
/// the model cannot represent vocabulary it has never heard of.
pub fn element_support(name: &str) -> Support {
    match name {
        "g" | "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => {
            Support::Full
        }
        "svg" | "title" | "desc" => Support::Full,
        // Resolved by inlining the referenced element; the reference itself does
        // not survive.
        "use" | "symbol" | "defs" => Support::Partial,
        _ => Support::None,
    }
}

/// How much of an attribute the model represents on a given element.
///
/// An attribute the model does not read is a loss even when the element is
/// fully supported, because its value disappears from the drawing.
pub fn attribute_support(element: &str, attribute: &str) -> Support {
    if element_support(element).is_none() {
        return Support::None;
    }
    let renders = matches!(
        element,
        "svg"
            | "g"
            | "path"
            | "rect"
            | "circle"
            | "ellipse"
            | "line"
            | "polyline"
            | "polygon"
            | "use"
    );
    match attribute {
        "transform" if renders => Support::Full,
        "viewBox" | "width" | "height" if element == "svg" => Support::Full,
        "d" if element == "path" => Support::Full,
        "points" if matches!(element, "polyline" | "polygon") => Support::Full,
        "x" | "y" | "width" | "height" if element == "rect" => Support::Full,
        "x" | "y" if element == "use" => Support::Full,
        "cx" | "cy" if matches!(element, "circle" | "ellipse") => Support::Full,
        "r" if element == "circle" => Support::Full,
        "rx" | "ry" if matches!(element, "ellipse" | "rect") => Support::Full,
        "x1" | "y1" | "x2" | "y2" if element == "line" => Support::Full,
        "href" | "xlink:href" if element == "use" => Support::Full,
        "fill" | "fill-opacity" | "fill-rule" | "stroke" | "stroke-width" | "stroke-opacity"
        | "stroke-linecap" | "stroke-linejoin" | "opacity"
            if renders =>
        {
            Support::Full
        }
        _ => Support::None,
    }
}
