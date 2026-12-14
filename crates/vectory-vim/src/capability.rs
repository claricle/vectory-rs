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

use std::collections::{BTreeMap, BTreeSet};

use crate::ledger::{CapabilityEffect, CapabilityEntry};
use crate::receipts::Json;

/// How much of something the model represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Support {
    /// The model has a typed form and interprets it.
    Full,
    /// The model keeps it as raw content, or keeps only part of it.
    Partial,
    /// The model keeps none of it, and reports it as a loss.
    None,
}

impl Support {
    /// Returns `true` when the model keeps nothing.
    pub fn is_none(self) -> bool {
        self == Self::None
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Partial => "partial",
            Self::None => "none",
        }
    }
}

/// A feature that can be compared across models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Capability {
    /// Opacity and paint alpha.
    Transparency,
    /// Linear gradient shading.
    LinearShading,
    /// Radial gradient shading.
    RadialShading,
    /// Mesh gradient shading.
    MeshShading,
    /// Clip paths applied to drawing content.
    Clipping,
    /// Text runs and their layout.
    TextSemantics,
    /// Colors in the sRGB color space.
    Srgb,
    /// Colors specified in other color spaces.
    NonSrgb,
}

impl Capability {
    /// Features in declaration and diff output order.
    pub const ALL: [Self; 8] = [
        Self::Transparency,
        Self::LinearShading,
        Self::RadialShading,
        Self::MeshShading,
        Self::Clipping,
        Self::TextSemantics,
        Self::Srgb,
        Self::NonSrgb,
    ];

    /// The feature's JSON identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Transparency => "transparency",
            Self::LinearShading => "shadings.linear",
            Self::RadialShading => "shadings.radial",
            Self::MeshShading => "shadings.mesh",
            Self::Clipping => "clipping",
            Self::TextSemantics => "text_semantics",
            Self::Srgb => "color_spaces.srgb",
            Self::NonSrgb => "color_spaces.non_srgb",
        }
    }
}

/// The support a model declares for each capability.
#[derive(Debug, Clone)]
pub struct Capabilities {
    levels: BTreeMap<Capability, Support>,
}

impl Capabilities {
    /// Declares support levels. Features omitted from the declaration have no support.
    /// If a feature is listed more than once, the last level wins.
    pub fn new(levels: impl IntoIterator<Item = (Capability, Support)>) -> Self {
        Self {
            levels: levels.into_iter().collect(),
        }
    }

    /// The capabilities of the current VIM drawing model.
    pub fn vim() -> Self {
        use Capability::*;

        Self::new(Capability::ALL.map(|feature| {
            let level = match feature {
                Transparency | Srgb => Support::Full,
                // Paint::Uri keeps the reference regardless of shading type.
                LinearShading | RadialShading | MeshShading => Support::Partial,
                Clipping | TextSemantics | NonSrgb => Support::None,
            };
            (feature, level)
        }))
    }

    /// The capabilities of the current SVG document model.
    pub fn svg() -> Self {
        use Capability::*;

        Self::new(Capability::ALL.map(|feature| {
            let level = match feature {
                // Opacity and paint values are kept as text.
                Transparency | Srgb | NonSrgb => Support::Partial,
                // These elements are kept in the tree without interpretation.
                LinearShading | RadialShading | MeshShading | Clipping | TextSemantics => {
                    Support::Partial
                }
            };
            (feature, level)
        }))
    }

    /// Returns the model's level of support for a feature.
    pub fn support(&self, feature: Capability) -> Support {
        self.levels.get(&feature).copied().unwrap_or(Support::None)
    }

    /// Compares this source declaration to a target, with one entry per feature.
    ///
    /// Equal levels and improvements are kept. A decrease from full to partial
    /// is approximated, and a decrease to no support is dropped.
    pub fn diff(&self, target: &Self) -> Vec<CapabilityEntry> {
        Capability::ALL
            .into_iter()
            .map(|feature| {
                let effect = match (self.support(feature), target.support(feature)) {
                    (Support::Full, Support::Partial) => CapabilityEffect::Approximated,
                    (Support::Full | Support::Partial, Support::None) => CapabilityEffect::Dropped,
                    _ => CapabilityEffect::Kept,
                };
                CapabilityEntry { feature, effect }
            })
            .collect()
    }

    /// Serializes the declaration as a JSON object from feature IDs to support levels.
    pub fn to_json(&self) -> Json {
        Json::object(
            Capability::ALL
                .into_iter()
                .map(|feature| {
                    (
                        feature.as_str(),
                        Json::String(self.support(feature).as_str().into()),
                    )
                })
                .collect(),
        )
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
