//! Ledgers for capability comparisons and document conversion losses.
//!
//! Every conversion from SVG reports what it could not carry, so that a caller
//! never has to guess whether a drawing is the whole document. A ledger entry
//! names the element or attribute it is about and says what became of it.
//!
//! The ledger is exhaustive for the elements and attributes the converter walks:
//! an element the model does not support produces one entry, and an attribute
//! the model does not read produces one entry each, per element. Content the
//! converter never reaches — the children of an unsupported element — is
//! covered by the entry for the element itself.

use std::fmt;

use crate::capability::Capability;
use crate::receipts::Json;

/// The effect of converting a feature from the source model to the target model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapabilityEffect {
    /// The target supports the feature at least as well as the source.
    Kept,
    /// The source fully supports the feature, and the target supports it partly.
    Approximated,
    /// The source supports the feature, and the target does not.
    Dropped,
}

impl CapabilityEffect {
    /// The effect's JSON identifier.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Kept => "kept",
            Self::Approximated => "approximated",
            Self::Dropped => "dropped",
        }
    }
}

/// One model-level capability comparison, independent of a particular document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CapabilityEntry {
    /// The feature compared.
    pub feature: Capability,
    /// What happens to the feature going from source to target.
    pub effect: CapabilityEffect,
}

impl CapabilityEntry {
    /// Serializes this entry as a JSON object with `feature` and `effect` keys.
    pub fn to_json(self) -> Json {
        Json::object(vec![
            ("feature", Json::String(self.feature.as_str().into())),
            ("effect", Json::String(self.effect.as_str().into())),
        ])
    }

    /// Serializes a capability ledger as an ordered JSON array.
    pub fn ledger_json(entries: &[Self]) -> Json {
        Json::array(entries.iter().map(|entry| entry.to_json()).collect())
    }
}

/// Why something is missing from a drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LossKind {
    /// An element the model cannot represent, such as `text`, `foreignObject`,
    /// an animation element, or a paint server definition.
    UnsupportedElement,
    /// An attribute the model does not read, such as `id`, `class`, `style`,
    /// `stroke-dasharray`, or an event handler.
    UnsupportedAttribute,
    /// An attribute the model reads but whose value it could not interpret.
    UnsupportedStyleValue,
    /// A paint reference to a paint server the model keeps only as a
    /// reference, so the definition is gone from the drawing.
    UnsupportedPaintDefinition,
    /// A `use` reference that could not be resolved, because the target is
    /// missing, is used circularly, or sits too deep in a chain.
    UnresolvedReference,
    /// An element that cannot be drawn, because a required geometry attribute is
    /// missing or unusable.
    UnrenderableElement,
    /// A length in a unit that has no fixed size in user units, such as `em`,
    /// which fell back to a default.
    UnresolvableUnit,
}

impl fmt::Display for LossKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedElement => f.write_str("unsupported element"),
            Self::UnsupportedAttribute => f.write_str("unsupported attribute"),
            Self::UnsupportedStyleValue => f.write_str("uninterpretable style value"),
            Self::UnsupportedPaintDefinition => f.write_str("paint server not modeled"),
            Self::UnresolvedReference => f.write_str("unresolved reference"),
            Self::UnrenderableElement => f.write_str("unrenderable element"),
            Self::UnresolvableUnit => f.write_str("unit without a fixed size"),
        }
    }
}

/// One thing a conversion dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    /// Why it was dropped.
    pub kind: LossKind,
    /// What was dropped: an element name, or an attribute name qualified with
    /// its element as `rect@rx`.
    pub subject: String,
    /// What became of it, in one sentence.
    pub detail: String,
}

impl fmt::Display for Loss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} `{}`: {}", self.kind, self.subject, self.detail)
    }
}

/// The collected losses of one conversion.
///
/// The transformer builds a ledger while it walks a document and hands back its
/// entries as a plain vector, which is the form [`crate::from_svg`] returns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ledger {
    losses: Vec<Loss>,
}

impl Ledger {
    /// An empty ledger.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a loss.
    pub fn push(&mut self, kind: LossKind, subject: impl Into<String>, detail: impl Into<String>) {
        self.losses.push(Loss {
            kind,
            subject: subject.into(),
            detail: detail.into(),
        });
    }

    /// Merges another ledger into this one, keeping order.
    pub fn extend(&mut self, other: Ledger) {
        self.losses.extend(other.losses);
    }

    /// The entries, in the order the converter met them.
    pub fn losses(&self) -> &[Loss] {
        &self.losses
    }

    /// How many entries the ledger holds.
    pub fn len(&self) -> usize {
        self.losses.len()
    }

    /// Returns `true` when nothing was dropped.
    pub fn is_empty(&self) -> bool {
        self.losses.is_empty()
    }

    /// The entries whose kind is `kind`.
    pub fn of_kind(&self, kind: LossKind) -> Vec<&Loss> {
        self.losses
            .iter()
            .filter(|loss| loss.kind == kind)
            .collect()
    }

    /// Returns `true` when at least one entry has the given kind.
    pub fn has_kind(&self, kind: LossKind) -> bool {
        self.losses.iter().any(|loss| loss.kind == kind)
    }

    /// Returns `true` when at least one entry has the given kind and subject.
    pub fn has(&self, kind: LossKind, subject: &str) -> bool {
        self.losses
            .iter()
            .any(|loss| loss.kind == kind && loss.subject == subject)
    }

    /// Hands back the entries, consuming the ledger.
    pub fn into_losses(self) -> Vec<Loss> {
        self.losses
    }
}

impl From<Vec<Loss>> for Ledger {
    fn from(losses: Vec<Loss>) -> Self {
        Self { losses }
    }
}

impl From<Ledger> for Vec<Loss> {
    fn from(ledger: Ledger) -> Self {
        ledger.losses
    }
}
