//! Shared helpers for the `vectory-svg` integration tests.

#![allow(dead_code)]

/// The fixtures, embedded so that the tests do not depend on the working
/// directory they run from.
pub const FIXTURES: &[(&str, &str)] = &[
    ("primitives", include_str!("../fixtures/primitives.svg")),
    (
        "path-commands",
        include_str!("../fixtures/path-commands.svg"),
    ),
    (
        "nested-transforms",
        include_str!("../fixtures/nested-transforms.svg"),
    ),
    (
        "gradients-defs-use",
        include_str!("../fixtures/gradients-defs-use.svg"),
    ),
    ("presentation", include_str!("../fixtures/presentation.svg")),
    (
        "viewbox-percent",
        include_str!("../fixtures/viewbox-percent.svg"),
    ),
    ("unsupported", include_str!("../fixtures/unsupported.svg")),
    ("empty-path", include_str!("../fixtures/empty-path.svg")),
    (
        "malformed-path",
        include_str!("../fixtures/malformed-path.svg"),
    ),
    (
        "malformed-transform",
        include_str!("../fixtures/malformed-transform.svg"),
    ),
    (
        "malformed-xml",
        include_str!("../fixtures/malformed-xml.svg"),
    ),
    ("minimal", include_str!("../fixtures/minimal.svg")),
];

/// The fixtures that parse successfully.
pub const VALID: &[&str] = &[
    "primitives",
    "path-commands",
    "nested-transforms",
    "gradients-defs-use",
    "presentation",
    "viewbox-percent",
    "unsupported",
    "empty-path",
    "minimal",
];

/// The fixtures that fail to parse, with the reason.
pub const INVALID: &[&str] = &["malformed-path", "malformed-transform", "malformed-xml"];

/// Looks a fixture up by name.
pub fn fixture(name: &str) -> &'static str {
    FIXTURES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, text)| *text)
        .unwrap_or_else(|| panic!("unknown fixture `{name}`"))
}
