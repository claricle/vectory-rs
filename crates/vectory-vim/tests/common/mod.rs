//! Shared helpers for the `vectory-vim` integration tests.

#![allow(dead_code)]

use vectory_vim::{Drawing, Loss};

/// The fixtures, embedded from the `vectory-svg` crate so that both crates test
/// against exactly the same documents.
pub const FIXTURES: &[(&str, &str)] = &[
    (
        "primitives",
        include_str!("../../../vectory-svg/tests/fixtures/primitives.svg"),
    ),
    (
        "path-commands",
        include_str!("../../../vectory-svg/tests/fixtures/path-commands.svg"),
    ),
    (
        "nested-transforms",
        include_str!("../../../vectory-svg/tests/fixtures/nested-transforms.svg"),
    ),
    (
        "gradients-defs-use",
        include_str!("../../../vectory-svg/tests/fixtures/gradients-defs-use.svg"),
    ),
    (
        "presentation",
        include_str!("../../../vectory-svg/tests/fixtures/presentation.svg"),
    ),
    (
        "viewbox-percent",
        include_str!("../../../vectory-svg/tests/fixtures/viewbox-percent.svg"),
    ),
    (
        "unsupported",
        include_str!("../../../vectory-svg/tests/fixtures/unsupported.svg"),
    ),
    (
        "empty-path",
        include_str!("../../../vectory-svg/tests/fixtures/empty-path.svg"),
    ),
    (
        "malformed-path",
        include_str!("../../../vectory-svg/tests/fixtures/malformed-path.svg"),
    ),
    (
        "malformed-transform",
        include_str!("../../../vectory-svg/tests/fixtures/malformed-transform.svg"),
    ),
    (
        "malformed-xml",
        include_str!("../../../vectory-svg/tests/fixtures/malformed-xml.svg"),
    ),
    (
        "minimal",
        include_str!("../../../vectory-svg/tests/fixtures/minimal.svg"),
    ),
];

/// The fixtures a drawing can be built from.
pub const CONVERTIBLE: &[&str] = &[
    "primitives",
    "path-commands",
    "nested-transforms",
    "gradients-defs-use",
    "presentation",
    "viewbox-percent",
    "unsupported",
    "empty-path",
];

/// Looks a fixture up by name.
pub fn fixture(name: &str) -> &'static str {
    FIXTURES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, text)| *text)
        .unwrap_or_else(|| panic!("unknown fixture `{name}`"))
}

/// Parses and converts a fixture.
pub fn convert(name: &str) -> (Drawing, Vec<Loss>) {
    let document = vectory_svg::SvgDocument::parse(fixture(name)).expect("fixture should parse");
    vectory_vim::from_svg(&document).unwrap_or_else(|error| panic!("`{name}`: {error}"))
}
